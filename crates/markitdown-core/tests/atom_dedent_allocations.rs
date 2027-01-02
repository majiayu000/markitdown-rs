use markitdown_core::{Options, StreamInfo, convert_document};
use sha2::{Digest, Sha256};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local! {
    static LARGE: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;
fn count(size: usize) {
    if size == 8192 * std::mem::size_of::<&str>() {
        LARGE.with(|c| {
            if let Some(n) = c.get() {
                c.set(Some(n + 1));
            }
        });
    }
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn atom_text_dedent_does_not_allocate_two_more_line_lists() {
    let body = format!("First\n{}", "    Line of ordinary text\n".repeat(8192));
    let feed = format!(
        "<feed xmlns='http://www.w3.org/2005/Atom'><title>Headline</title><entry><title>Entry</title><content type='text'>{body}</content></entry></feed>"
    );
    let info = StreamInfo::from_path("feed.atom");
    let opts = Options::default();
    let _ = convert_document(feed.as_bytes(), &info, &opts).unwrap();
    LARGE.with(|c| c.set(Some(0)));
    let doc = convert_document(feed.as_bytes(), &info, &opts).unwrap();
    let large = LARGE.with(|c| c.replace(None).unwrap());
    println!("slice-list-sized allocation requests: {large}");
    println!(
        "output digest: {:x}",
        Sha256::digest(doc.markdown.as_bytes())
    );
    assert!(
        large <= 1,
        "dedent should not retain its two slice lists: {large}"
    );
    assert_eq!(doc.markdown.matches("Line of ordinary text").count(), 8192);
    assert!(!doc.markdown.contains("    Line of ordinary text"));
}
