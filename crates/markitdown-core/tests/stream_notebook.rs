//! Unhinted streams have no extension to disambiguate embedded rich output.
use markitdown_core::{StreamInfo, convert_document};

const NOTEBOOK: &str = r##"{
 "cells": [
  {"cell_type":"markdown","metadata":{},"source":["# Monthly results\n","Final notes"]},
  {"cell_type":"code","execution_count":1,"metadata":{},"source":["summary()"],
   "outputs":[{"output_type":"display_data","metadata":{},"data":{"text/html":"<html><body>April</body></html>"}}]}
 ],
 "metadata":{},"nbformat":4,"nbformat_minor":4
}"##;

#[test]
fn notebook_source_wins_over_rendered_html() {
    let doc = convert_document(
        NOTEBOOK.as_bytes(),
        &StreamInfo::default(),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(
        doc.markdown,
        "# Monthly results\nFinal notes\n\n```python\nsummary()\n```"
    );
    assert_eq!(doc.title.as_deref(), Some("Monthly results"));
}

#[test]
fn notebook_with_bom_is_still_json() {
    let json = NOTEBOOK.replace("<html><body>April</body></html>", "April");
    let data = format!("\u{feff}{json}");
    let doc =
        convert_document(data.as_bytes(), &StreamInfo::default(), &Default::default()).unwrap();
    assert_eq!(
        doc.markdown,
        "# Monthly results\nFinal notes\n\n```python\nsummary()\n```"
    );
    assert_eq!(doc.title.as_deref(), Some("Monthly results"));
}

#[test]
fn distinguish_json_fields_from_an_html_document() {
    let json = r#"{"month":"April","snippet":"<body>Summary</body>"}"#;
    let fields = r#"{"fields":["nbformat","cells"],"description":"Table fields and columns"}"#;
    for (data, want) in [
        (json, json),
        (fields, fields),
        ("<html><body><h1>April</h1></body></html>", "# April"),
    ] {
        let doc =
            convert_document(data.as_bytes(), &StreamInfo::default(), &Default::default()).unwrap();
        assert_eq!(doc.markdown, want);
        assert_eq!(doc.title, None);
    }
}
