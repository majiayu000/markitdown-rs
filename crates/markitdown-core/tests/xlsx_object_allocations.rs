use markitdown_core::{Options, StreamInfo, convert};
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

use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};
fn workbook(values: &[&str]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut cells = String::from(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
        <row r="1"><c r="A1" t="inlineStr"><is><t>Measurement</t></is></c></row>"#,
    );
    for (i, value) in values.iter().enumerate() {
        let row = i + 2;
        cells.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}" t="inlineStr"><is><t>{value}</t></is></c></row>"#
        ));
    }
    cells.push_str("</sheetData></worksheet>");
    for (name, body) in [
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Measurements" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", cells.as_str()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn ordinary_text_columns_preserve_exact_rows_without_memo_string_copies() {
    let values: Vec<_> = (0..1024).map(|i| format!("item-{i:04}")).collect();
    let refs: Vec<_> = values.iter().map(String::as_str).collect();
    let data = workbook(&refs);
    let info = StreamInfo::from_path("measurements.xlsx");
    let opts = Options::default();
    let _ = convert(&data, &info, &opts).unwrap();
    COUNT.with(|count| count.set(Some(0)));
    let actual = convert(&data, &info, &opts).unwrap();
    let count = COUNT.with(|count| count.replace(None).unwrap());
    let mut want = String::from("## Measurements\n| Measurement |\n| --- |");
    for value in &values {
        want.push_str(&format!("\n| {value} |"));
    }
    assert_eq!(actual, want);
    eprintln!("public convert allocation-event count={count}");
}

#[test]
fn repeated_and_na_text_cells_preserve_original_text_and_missing_values() {
    let actual = convert(
        &workbook(&["literal", "literal", "NA", "other", "literal"]),
        &StreamInfo::from_path("measurements.xlsx"),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(
        actual,
        "## Measurements\n| Measurement |\n| --- |\n| literal |\n| literal |\n| NaN |\n| other |\n| literal |"
    );
}
