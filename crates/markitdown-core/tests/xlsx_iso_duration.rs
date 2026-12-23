use markitdown_core::{Options, StreamInfo, convert};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
fn strict_ooxml_iso_duration_cells_match_python() {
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
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
          <row r="1"><c r="A1" t="inlineStr"><is><t>Task</t></is></c><c r="B1" t="inlineStr"><is><t>Duration</t></is></c></row>
          <row r="2"><c r="A2" t="inlineStr"><is><t>Build</t></is></c><c r="B2" t="d"><v>PT25H30M</v></c></row>
          <row r="3"><c r="A3" t="inlineStr"><is><t>Test</t></is></c><c r="B3" t="d"><v>PT1M2.3S</v></c></row>
          <row r="4"><c r="A4" t="inlineStr"><is><t>Idle</t></is></c><c r="B4" t="d"><v>PT0S</v></c></row>
          </sheetData></worksheet>"#,
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let got = convert(
        &bytes,
        &StreamInfo::from_path("elapsed.xlsx"),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(
        got,
        "## Elapsed\n| Task | Duration |\n| --- | --- |\n| Build | 1 days 01:30:00 |\n| Test | 0 days 00:01:02.300000 |\n| Idle | 0 days 00:00:00 |"
    );
}
