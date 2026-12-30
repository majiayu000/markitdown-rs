use markitdown_core::{Options, StreamInfo, convert_document, converter_accepts};

const NOTEBOOK: &str = r##"{"nbformat":4,"nbformat_minor":5,"metadata":{},"cells":[{"cell_type":"markdown","metadata":{},"source":["# Résumé 中文\n","Notes"]}]}"##;
const MARKDOWN: &str = "# Résumé 中文\nNotes";

fn mime_info(mimetype: &str) -> StreamInfo {
    StreamInfo {
        mimetype: Some(mimetype.into()),
        charset: Some("utf-8".into()),
        ..Default::default()
    }
}

fn check_notebook(mimetype: &str) {
    let opts = Options::default();
    let data = NOTEBOOK.as_bytes();
    let control = convert_document(data, &StreamInfo::from_path("notes.ipynb"), &opts).unwrap();
    assert_eq!(control.title.as_deref(), Some("Résumé 中文"));
    assert_eq!(control.markdown, MARKDOWN);
    assert_eq!(
        convert_document(data, &mime_info(mimetype), &opts).unwrap(),
        control,
        "{mimetype}"
    );
}

#[test]
fn canonical_notebook_mime() {
    check_notebook("application/x-ipynb+json");
}

#[test]
fn parameterized_notebook_mime() {
    check_notebook("application/x-ipynb+json; charset=utf-8");
    check_notebook("Application/X-IPYNB+JSON; charset=utf-8");
}

#[test]
fn generic_json_notebook_control() {
    check_notebook("application/json");
}

#[test]
fn notebook_mime_does_not_accept_unrelated_json_or_suffixes() {
    let data = br#"{"month":"April","notes":["Summary"]}"#;
    for mime in [
        "application/json",
        "application/x-ipynb+json",
        "application/x-ipynb+json; charset=utf-8",
    ] {
        let info = mime_info(mime);
        assert!(!converter_accepts("IpynbConverter", data, &info).unwrap());
        let doc = convert_document(data, &info, &Options::default()).unwrap();
        assert_eq!(doc.title, None);
        assert_eq!(doc.markdown.as_bytes(), data);
    }
    assert!(
        !converter_accepts(
            "IpynbConverter",
            NOTEBOOK.as_bytes(),
            &mime_info("application/x-ipynb+json-other"),
        )
        .unwrap()
    );
}

#[cfg(feature = "fetch")]
#[test]
fn extensionless_notebook_data_uri() {
    use std::fmt::Write as _;
    let mut uri = "data:application/x-ipynb+json;charset=utf-8,".to_string();
    for byte in NOTEBOOK.bytes() {
        write!(uri, "%{byte:02X}").unwrap();
    }
    let (bytes, info) = markitdown_core::fetch::load_uri(&uri).unwrap();
    assert_eq!(bytes, NOTEBOOK.as_bytes());
    assert_eq!(info.extension, None);
    assert_eq!(info.filename, None);
    assert_eq!(info.charset.as_deref(), Some("utf-8"));
    assert_eq!(info.mimetype.as_deref(), Some("application/x-ipynb+json"));
    let opts = Options::default();
    let control = convert_document(&bytes, &StreamInfo::from_path("notes.ipynb"), &opts).unwrap();
    assert_eq!(control.title.as_deref(), Some("Résumé 中文"));
    assert_eq!(control.markdown, MARKDOWN);
    assert_eq!(convert_document(&bytes, &info, &opts).unwrap(), control);
}
