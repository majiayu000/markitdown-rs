use markitdown_core::{Options, StreamInfo, convert_document};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;

impl Counting {
    fn allocated() {
        COUNT.with(|count| {
            if let Some(n) = count.get() {
                count.set(Some(n + 1));
            }
        });
    }
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::allocated();
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::allocated();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn feed_scalar_child_lookup_does_not_allocate_for_unused_matches() {
    let make_feed = |extra: &str| {
        let tail = format!("<{extra}>same</{extra}>").repeat(1024);
        format!(
            "<rss version='2.0'><channel><title>Headline</title><description>Summary</description>{tail}<item><title>Entry</title><description>Body</description></item></channel></rss>"
        )
    };
    let duplicate = make_feed("title");
    let ignored = make_feed("label");
    let info = StreamInfo::from_path("feed.rss");
    let opts = Options::default();
    let read = |feed: &str| {
        COUNT.with(|count| count.set(Some(0)));
        let result = convert_document(feed.as_bytes(), &info, &opts);
        let count = COUNT.with(|count| count.replace(None).unwrap());
        (result.unwrap(), count)
    };
    // Warm any shared initialization outside the measured calls.
    let _ = read(&ignored);
    let (expected, ignored_allocations) = read(&ignored);
    let (actual, duplicate_allocations) = read(&duplicate);
    assert_eq!(actual, expected);
    assert!(actual.markdown.contains("Headline"));
    assert!(actual.markdown.contains("Entry"));
    assert!(
        duplicate_allocations <= ignored_allocations,
        "unused matching titles should not allocate a child list: {duplicate_allocations} vs {ignored_allocations}"
    );
}
