use markitdown_core::{Options, StreamInfo, convert_document};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Counting;
thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() == 773 {
            COUNT.with(|count| {
                if let Some(n) = count.get() {
                    count.set(Some(n + 1));
                }
            });
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn epub_uses_first_nonempty_metadata_without_copying_later_candidates() {
    let large = "z".repeat(773);
    let mut opf = String::from(
        "<package xmlns:dc='http://purl.org/dc/elements/1.1/'><metadata><dc:title> </dc:title><dc:title>章<i>一</i></dc:title>",
    );
    for _ in 0..64 {
        opf.push_str("<dc:title>");
        opf.push_str(&large);
        opf.push_str("</dc:title>");
    }
    opf.push_str("<dc:creator>A</dc:creator><dc:creator>B</dc:creator></metadata></package>");
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, contents) in [
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            "<container><rootfiles><rootfile full-path='book.opf'/></rootfiles></container>",
        ),
        ("book.opf", opf.as_str()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(contents.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    COUNT.with(|count| count.set(Some(0)));
    let result = convert_document(
        &bytes,
        &StreamInfo::from_path("book.epub"),
        &Options::default(),
    );
    let count = COUNT.with(|count| count.replace(None).unwrap());
    let doc = result.unwrap();
    assert_eq!(doc.title.as_deref(), Some("章一"));
    assert_eq!(doc.markdown, "**Title:** 章一\n**Authors:** A, B");
    // XML still allocates for input text; conversion must avoid extra
    // equally sized copies of unused titles.
    assert!(count <= 210, "{count} allocations of ignored title length");
}
