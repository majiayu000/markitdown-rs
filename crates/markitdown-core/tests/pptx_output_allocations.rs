use markitdown_core::{Options, StreamInfo, convert};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Counting;
thread_local! {
    static BYTES: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;
impl Counting {
    fn record(size: usize) {
        BYTES.with(|count| {
            if let Some(n) = count.get() {
                count.set(Some(n + size));
            }
        });
    }
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::record(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn deck(slides: usize) -> (Vec<u8>, String) {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, content: &str| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    };
    add(
        "_rels/.rels",
        &format!(
            "<Relationships xmlns='{PR}'><Relationship Id='rId1' Type='{R}/officeDocument' Target='ppt/presentation.xml'/></Relationships>"
        ),
    );
    let mut pres = format!("<p:presentation xmlns:p='{P}' xmlns:r='{R}'><p:sldIdLst>");
    let mut rels = format!("<Relationships xmlns='{PR}'>");
    let mut expected = Vec::new();
    let text = "章a".repeat(1024);
    for i in 1..=slides {
        pres.push_str(&format!("<p:sldId id='{}' r:id='rId{i}'/>", i + 255));
        rels.push_str(&format!(
            "<Relationship Id='rId{i}' Type='{R}/slide' Target='slides/slide{i}.xml'/>"
        ));
        let body = if i % 8 == 0 { "" } else { text.as_str() };
        add(
            &format!("ppt/slides/slide{i}.xml"),
            &format!(
                "<p:sld xmlns:p='{P}' xmlns:a='{A}'><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{body}　 </a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
            ),
        );
        let mut slide = format!("<!-- Slide number: {i} -->");
        if !body.is_empty() {
            slide.push('\n');
            slide.push_str(body);
        }
        if i % 2 == 1 {
            add(
                &format!("ppt/slides/_rels/slide{i}.xml.rels"),
                &format!(
                    "<Relationships xmlns='{PR}'><Relationship Id='rId1' Type='{R}/notesSlide' Target='../notesSlides/notes{i}.xml'/></Relationships>"
                ),
            );
            add(
                &format!("ppt/notesSlides/notes{i}.xml"),
                &format!(
                    "<p:notes xmlns:p='{P}' xmlns:a='{A}'><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type='body'/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>notes {i}　 </a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"
                ),
            );
            slide.push_str(&format!("\n\n### Notes:\nnotes {i}"));
        }
        expected.push(slide);
    }
    pres.push_str("</p:sldIdLst></p:presentation>");
    rels.push_str("</Relationships>");
    add("ppt/presentation.xml", &pres);
    add("ppt/_rels/presentation.xml.rels", &rels);
    (zip.finish().unwrap().into_inner(), expected.join("\n\n"))
}

#[test]
fn preserves_slide_and_note_whitespace() {
    for n in [0, 1, 2, 8] {
        let (bytes, expected) = deck(n);
        let md = convert(
            &bytes,
            &StreamInfo::from_path("deck.pptx"),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(md, expected, "{n} slides");
    }
}

#[test]
fn large_deck_does_not_reallocate_the_accumulated_output_each_slide() {
    let (bytes, expected) = deck(96);
    let info = StreamInfo::from_path("deck.pptx");
    let opts = Options::default();
    let _ = convert(&bytes, &info, &opts).unwrap();
    BYTES.with(|count| count.set(Some(0)));
    let actual = convert(&bytes, &info, &opts);
    let allocated = BYTES.with(|count| count.replace(None).unwrap());
    assert_eq!(actual.unwrap(), expected);
    eprintln!(
        "requested allocation bytes: {allocated}, markdown bytes: {}",
        expected.len()
    );
    assert!(
        allocated <= expected.len() * 96,
        "{allocated} bytes requested for {} output bytes",
        expected.len()
    );
}
