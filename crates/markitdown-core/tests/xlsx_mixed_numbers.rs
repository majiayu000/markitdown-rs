//! Synthetic measurement columns with pinned MarkItDown/pandas output.
use markitdown_core::{Options, StreamInfo, convert};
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
            r#"<row r="{row}"><c r="A{row}"><v>{value}</v></c></row>"#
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

fn check(values: &[&str], expected: &[&str]) {
    let actual = convert(
        &workbook(values),
        &StreamInfo::from_path("measurements.xlsx"),
        &Options::default(),
    )
    .unwrap();
    let mut want = String::from("## Measurements\n| Measurement |\n| --- |");
    for cell in expected {
        want.push_str(&format!("\n| {cell} |"));
    }
    assert_eq!(actual, want);
}

#[test]
fn large_integral_measurements_do_not_erase_small_nonzero_values() {
    check(
        &["1e-8", "0.1", "1e7", "2e30"],
        &[
            "1.000000e-08",
            "1.000000e-01",
            "1.000000e+07",
            "2.000000e+30",
        ],
    );
    check(
        &["2e30", "1e7", "0.1", "1e-8"],
        &[
            "2.000000e+30",
            "1.000000e+07",
            "1.000000e-01",
            "1.000000e-08",
        ],
    );
    check(
        &["9223372036854775808", "-0.1", "1e-8"],
        &["9.223372e+18", "-1.000000e-01", "1.000000e-08"],
    );
}

#[test]
fn unsigned_integer_and_signed_integer_conflict_controls() {
    check(&["9223372036854775808", "1"], &["9223372036854775808", "1"]);
    check(
        &["9223372036854775808", "1e-8", "-1"],
        &["9223372036854775808", "0.0", "-1"],
    );
    check(
        &["1e-8", "0.1", "1e7"],
        &["1.000000e-08", "1.000000e-01", "1.000000e+07"],
    );
}
