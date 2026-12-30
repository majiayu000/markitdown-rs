use markitdown_core::{Options, StreamInfo, convert};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
struct Probe;
thread_local! { static CALLS: Cell<Option<usize>> = const { Cell::new(None) }; }
fn count() {
    let _ = CALLS.try_with(|c| {
        if let Some(n) = c.get() {
            c.set(Some(n + 1));
        }
    });
}
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Probe = Probe;
fn run(html: &str) -> String {
    convert(
        html.as_bytes(),
        &StreamInfo::from_path("links.html"),
        &Options::default(),
    )
    .unwrap()
}
#[test]
fn many_ordinary_links_do_not_copy_href_and_unescaped_labels() {
    let html = "<p><a href='https://example.invalid/guide'>Read guide</a></p>".repeat(1024);
    let expected = "[Read guide](https://example.invalid/guide)\n\n"
        .repeat(1024)
        .trim_end()
        .to_owned();
    CALLS.set(Some(0));
    let result = run(&html);
    let calls = CALLS.replace(None).unwrap();
    assert_eq!(result, expected);
    eprintln!("allocation requests: {calls}");
    assert!(calls < 41000, "allocations: {calls}");
}
#[test]
fn existing_link_output_is_preserved() {
    let html = "<p><a href='guide.md'>guide.md</a></p><p><a href='https://example.invalid/a_b'>https://example.invalid/a_b</a></p><p><a href='guide.md' title='A guide'>guide.md</a></p><p><a href=''>Read</a></p>";
    assert_eq!(
        run(html),
        "<guide.md>\n\n<https://example.invalid/a_b>\n\n[guide.md](guide.md \"A guide\")\n\nRead"
    );
}
