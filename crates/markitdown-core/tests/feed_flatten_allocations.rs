use markitdown_core::{Options, StreamInfo, convert_document};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
#[global_allocator]
static ALLOC: Counting = Counting;
thread_local! { static CALLS: Cell<Option<usize>> = const { Cell::new(None) }; }
fn add() {
    let _ = CALLS.try_with(|slot| {
        if let Some(n) = slot.get() {
            slot.set(Some(n + 1));
        }
    });
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        add();
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        add();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
fn feed(source: &str, ext: &str) -> markitdown_core::Document {
    convert_document(
        source.as_bytes(),
        &StreamInfo::from_path(ext),
        &Options::default(),
    )
    .unwrap()
}
#[test]
fn many_multiline_feed_titles_keep_flattened_text_without_pointer_lists() {
    let items = "<item><title> 北\n \t\n South </title><pubDate> Mon\n 14 Dec </pubDate></item>"
        .repeat(1024);
    let source =
        format!("<rss version='2.0'><channel><title> News </title>{items}</channel></rss>");
    let expected = format!(
        "# News{}\n",
        "\n\n## 北 South\nPublished on: Mon 14 Dec".repeat(1024)
    );
    let out = feed(&source, "news.rss").markdown;
    assert!(
        out == expected,
        "got {} bytes vs {} expected, tail {:?}",
        out.len(),
        expected.len(),
        &out[out.len() - 30..]
    );
    CALLS.with(|s| s.set(Some(0)));
    let actual = feed(&source, "news.rss");
    let count = CALLS.with(|s| s.replace(None).unwrap());
    assert_eq!(actual.markdown, expected);
    eprintln!("allocation requests: {count}");
    assert!(count < 23500, "{count}");
}
#[test]
fn flattened_titles_preserve_line_separator_and_blank_semantics() {
    let title = " A\n \t\n 北\u{85}South\u{2028}Z\u{2029}last ";
    assert_eq!(
        feed(
            &format!("<rss version='2.0'><channel><title>{title}</title></channel></rss>"),
            "news.rss"
        )
        .title
        .as_deref(),
        Some("A 北 South Z last")
    );
    assert_eq!(feed(&format!("<feed xmlns='http://www.w3.org/2005/Atom'><title>{title}</title><entry><title>One</title></entry></feed>"), "news.atom").title.as_deref(), Some("A 北 South Z last"));
    assert_eq!(
        feed(
            "<rss version='2.0'><channel><title> \n \t </title></channel></rss>",
            "news.rss"
        )
        .title,
        None
    );
}
