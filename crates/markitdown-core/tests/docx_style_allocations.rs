use markitdown_core::{Options, StreamInfo, convert};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Probe;
thread_local! {
    static COUNT: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

fn count(size: usize) {
    COUNT.with(|counter| {
        if let Some((calls, bytes)) = counter.get() {
            counter.set(Some((calls + 1, bytes + size)));
        }
    });
}

#[global_allocator]
static ALLOC: Probe = Probe;

unsafe impl GlobalAlloc for Probe {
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

fn docx(body: &str, styles: &str) -> Vec<u8> {
    let document = format!(
        "<w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main'><w:body>{body}</w:body></w:document>"
    );
    let styles = format!(
        "<w:styles xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main'>{styles}</w:styles>"
    );
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("word/document.xml", document.as_str()),
        ("word/styles.xml", styles.as_str()),
    ] {
        z.start_file(name, SimpleFileOptions::default()).unwrap();
        z.write_all(content.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

#[test]
fn ordinary_style_classification_has_bounded_allocation_traffic() {
    const N: usize = 1024;
    let body =
        "<w:p><w:pPr><w:pStyle w:val='Plain'/></w:pPr><w:r><w:t>hello</w:t></w:r></w:p>".repeat(N);
    let styles = "<w:style w:styleId='Plain'><w:name w:val='Normal'/></w:style>";
    let bytes = docx(&body, styles);
    let info = StreamInfo::from_path("note.docx");
    let opts = Options::default();
    COUNT.set(Some((0, 0)));
    let output = convert(&bytes, &info, &opts);
    let (calls, requested) = COUNT.replace(None).unwrap();
    assert_eq!(output.unwrap(), vec!["hello"; N].join("\n\n"));
    println!("paragraphs={N} allocations={calls} requested={requested}");
    // Leave room for converter and XML allocations, but not the dozens of
    // temporary heading/style strings formerly created for each paragraph.
    assert!(calls < 64 * N, "paragraphs={N}, allocations={calls}");
}

#[test]
fn style_id_priority_mixed_case_and_unicode_uppercase_are_preserved() {
    let body = concat!(
        "<w:p><w:pPr><w:pStyle w:val='Heading2'/></w:pPr><w:r><w:t>ID wins</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:pStyle w:val='Named'/></w:pPr><w:r><w:t>Named heading</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:pStyle w:val='Unicode'/></w:pPr><w:r><w:rPr><w:rStyle w:val='UnicodeStrong'/></w:rPr><w:t>Unicode heading</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:pStyle w:val='heading4'/></w:pPr><w:r><w:t>Case sensitive ID</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:pStyle w:val='Heading07'/></w:pPr><w:r><w:t>Near miss</w:t></w:r></w:p>",
    );
    let styles = concat!(
        "<w:style w:styleId='Heading2'><w:name w:val='Heading 6'/></w:style>",
        "<w:style w:styleId='Named'><w:name w:val='hEaDiNg 3'/></w:style>",
        "<w:style w:styleId='Unicode'><w:name w:val='headıng 4'/></w:style>",
        "<w:style w:type='character' w:styleId='UnicodeStrong'><w:name w:val='ſtrong'/></w:style>",
    );
    let output = convert(
        &docx(body, styles),
        &StreamInfo::from_path("control.docx"),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(
        output,
        "## ID wins\n\n### Named heading\n\n#### **Unicode heading**\n\nCase sensitive ID\n\nNear miss"
    );
}
