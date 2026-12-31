use markitdown_core::{Options, StreamInfo, convert};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Count;
thread_local! {
    static SMALL: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Count = Count;
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() == 1 {
            let _ = SMALL.try_with(|cell| {
                if let Some(n) = cell.get() {
                    cell.set(Some(n + 1));
                }
            });
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}

fn document(formula: &str) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let xml = format!(
        "<w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main' xmlns:m='http://schemas.openxmlformats.org/officeDocument/2006/math'><w:body><w:p><m:oMath><m:r><m:t>{formula}</m:t></m:r></m:oMath></w:p></w:body></w:document>"
    );
    zip.start_file("word/document.xml", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn rendered(formula: &str) -> (String, usize) {
    let bytes = document(formula);
    let info = StreamInfo::from_path("formula.docx");
    let opts = Options::default();
    SMALL.set(Some(0));
    let result = convert(&bytes, &info, &opts);
    let count = SMALL.replace(None).unwrap();
    (result.unwrap(), count)
}

#[test]
fn math_run_mapping_keeps_ordinary_symbols_and_escapes() {
    let (md, _) = rendered("a𝛼ℎ≤章");
    assert_eq!(md, "$a\\alpha h\\leq 章$");
}

#[test]
fn long_math_run_avoids_single_byte_allocations_per_symbol() {
    let formula = "x+1".repeat(4096);
    let (md, count) = rendered(&formula);
    assert_eq!(md, format!("${formula}$"));
    eprintln!("one-byte alloc calls: {count}");
    assert!(count < 128, "{count} one-byte allocations");
}
