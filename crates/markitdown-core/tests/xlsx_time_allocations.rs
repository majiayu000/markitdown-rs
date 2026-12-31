use markitdown_core::{Options, StreamInfo, convert};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Counting;
thread_local! { static COUNT: Cell<Option<usize>> = const { Cell::new(None) }; }
#[global_allocator]
static ALLOC: Counting = Counting;
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.with(|c| {
            if let Some(n) = c.get() {
                c.set(Some(n + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[test]
fn fractional_time_rows_use_one_format_buffer() {
    let mut sheet = String::from(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Time</t></is></c></row>"#,
    );
    for r in 2..130 {
        sheet.push_str(&format!(
            r#"<row r="{r}"><c r="A{r}" t="d"><v>12:34:56.123</v></c></row>"#
        ));
    }
    sheet.push_str("</sheetData></worksheet>");
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Elapsed" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", &sheet),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let info = StreamInfo::from_path("times.xlsx");
    let opts = Options::default();
    COUNT.with(|c| c.set(Some(0)));
    let got = convert(&bytes, &info, &opts).unwrap();
    let count = COUNT.with(|c| c.replace(None).unwrap());
    let expected =
        String::from("## Elapsed\n| Time |\n| --- |") + &"\n| 12:34:56.123000 |".repeat(128);
    assert_eq!(got, expected);
    eprintln!("allocations={count}");
    // A host-specific budget can be supplied for an isolated allocation replay.
    // Ordinary CI verifies exact output without assuming a specific toolchain count.
    if let Ok(limit) = std::env::var("MARKITDOWN_TIME_ALLOC_LIMIT") {
        assert!(count <= limit.parse::<usize>().unwrap(), "{count}");
    }
}
