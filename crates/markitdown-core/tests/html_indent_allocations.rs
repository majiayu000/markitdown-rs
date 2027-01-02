use markitdown_core::{Options, StreamInfo, convert};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

struct Probe;
thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}
fn count() {
    let _ = COUNT.try_with(|n| {
        if let Some(old) = n.get() {
            n.set(Some(old + 1));
        }
    });
}
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOC: Probe = Probe;

#[test]
fn multiline_definition_indents_without_line_allocations() {
    let n = 4096;
    let html = format!(
        "<dl><dt>Term</dt><dd>{}</dd></dl>",
        vec!["café ☕"; n].join("<br>")
    );
    let expected = format!("Term\n:   {}", vec!["café ☕"; n].join("\n    "));
    COUNT.set(Some(0));
    let actual = convert(
        html.as_bytes(),
        &StreamInfo::from_path("note.html"),
        &Options::default(),
    )
    .unwrap();
    let count = COUNT.replace(None).unwrap();
    assert_eq!(actual, expected);
    println!("multiline definition allocated/reallocated {count} times");
    assert!(count < 39000, "{count}");
}
