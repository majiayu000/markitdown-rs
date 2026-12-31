use markitdown_core::{Options, StreamInfo, convert_document};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Counting;
thread_local! {
    static LIVE: Cell<Option<(isize, isize)>> = const { Cell::new(None) };
    static COPIES: Cell<usize> = const { Cell::new(0) };
    static BYTES: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;

fn live(delta: isize) {
    LIVE.with(|live| {
        if let Some((now, peak)) = live.get() {
            let now = now + delta;
            live.set(Some((now, peak.max(now))));
        }
    });
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        live(layout.size() as isize);
        BYTES.with(|bytes| {
            if let Some(n) = bytes.get() {
                bytes.set(Some(n + layout.size()));
                if layout.size() == 32773 {
                    COPIES.with(|c| c.set(c.get() + 1));
                }
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        live(size as isize - layout.size() as isize);
        BYTES.with(|bytes| {
            if let Some(n) = bytes.get() {
                bytes.set(Some(n + size));
            }
        });
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        live(-(layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn book(metadata: &str, spine: &str, chapters: &[(&str, &str)]) -> Vec<u8> {
    let mut opf = format!(
        "<package xmlns:dc='http://purl.org/dc/elements/1.1/'><metadata>{metadata}</metadata><manifest>"
    );
    for (id, _) in chapters {
        opf.push_str(&format!("<item id='{id}' href='{id}.html'/>"));
    }
    opf.push_str("<item id='missing' href='missing.html'/></manifest><spine>");
    opf.push_str(spine);
    opf.push_str("</spine></package>");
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
    for (id, chapter) in chapters {
        zip.start_file(format!("{id}.html"), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(chapter.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn convert(data: &[u8]) -> markitdown_core::Document {
    convert_document(
        data,
        &StreamInfo::from_path("book.epub"),
        &Options::default(),
    )
    .unwrap()
}

#[test]
fn spine_separators_and_empty_metadata_are_exact() {
    let spine =
        "<itemref idref='b'/><itemref idref='missing'/><itemref idref='a'/><itemref idref='b'/>";
    let chapters = [("a", "<p>章一</p>"), ("b", "<p> </p>")];
    let doc = convert(&book("", spine, &chapters));
    assert_eq!(doc.markdown, "\n\n章一\n\n");
    assert_eq!(doc.title, None);
    let doc = convert(&book("<dc:title>Book</dc:title>", spine, &chapters));
    assert_eq!(doc.markdown, "**Title:** Book\n\n章一\n\n");
    assert_eq!(doc.title.as_deref(), Some("Book"));
    let doc = convert(&book("<dc:title>Book</dc:title>", "", &chapters));
    assert_eq!(doc.markdown, "**Title:** Book");
    let doc = convert(&book("", "<itemref idref='missing'/>", &chapters));
    assert!(doc.markdown.is_empty());
}

#[test]
fn spine_output_avoids_copying_all_chapter_buffers_before_join() {
    let body = "x".repeat(32773);
    let html = format!("<p>{body}</p>");
    let spine = "<itemref idref='a'/>".repeat(64);
    let data = book("<dc:title>Book</dc:title>", &spine, &[("a", &html)]);
    let expected = format!("**Title:** Book{}", format!("\n\n{body}").repeat(64));
    let _ = convert(&data);
    LIVE.with(|l| l.set(Some((0, 0))));
    BYTES.with(|n| n.set(Some(0)));
    let actual = convert(&data);
    let (live, peak) = LIVE.with(|l| l.replace(None).unwrap());
    println!("live={live}, peak={peak}");
    let bytes = BYTES.with(|n| n.replace(None).unwrap());
    assert_eq!(actual.markdown, expected);
    println!(
        "allocated bytes={bytes}, exact chapter payload allocations={}",
        COPIES.with(|c| c.replace(0))
    );
    assert!(
        peak < (expected.len() + 1_000_000) as isize,
        "peak live requested bytes {peak} must exclude a second full copy of the book"
    );
}
