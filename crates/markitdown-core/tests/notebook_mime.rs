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

#[test]
fn canonical_mime_does_not_discard_marker_only_json() {
    let opts = Options::default();
    let cases = [
        r#"{"description":"nbformat_minor","payload":"keep me"}"#,
        r#"{"nbformat_minor":5,"payload":"keep me"}"#,
        r#"{"description":"nbformat and nbformat_minor","payload":"keep me"}"#,
        r#"{"nbformat":4,"nbformat_minor":5,"payload":"keep me"}"#,
        r#"{"example":{"nbformat":4,"nbformat_minor":5,"cells":[]},"payload":"keep me"}"#,
        r#"{"nbformat":"metadata","nbformat_minor":"revision","cells":[],"payload":"keep me"}"#,
        r#"{"nbformat":4,"nbformat_minor":5,"cells":"keep me"}"#,
        r#"{"nbformat":4,"nbformat_minor":5,"cells":["keep me"]}"#,
        r##"{"nbformat":3,"nbformat_minor":0,"metadata":{},"worksheets":[{"cells":[{"cell_type":"markdown","source":["# Keep me"]}]}]}"##,
        r#"[{"nbformat":4,"nbformat_minor":5,"cells":[]},"keep me"]"#,
    ];
    for input in cases {
        for mime in [
            "application/x-ipynb+json",
            "Application/X-IPYNB+JSON; charset=utf-8",
        ] {
            let info = mime_info(mime);
            assert!(
                !converter_accepts("IpynbConverter", input.as_bytes(), &info).unwrap(),
                "{input}"
            );
            let result = convert_document(input.as_bytes(), &info, &opts).unwrap();
            assert_eq!(result.title, None);
            assert_eq!(result.markdown, input);
            #[cfg(feature = "fetch")]
            {
                use std::fmt::Write;
                let mut uri = format!("data:{};charset=utf-8,", mime.split(';').next().unwrap());
                for byte in input.bytes() {
                    write!(uri, "%{byte:02X}").unwrap();
                }
                let (bytes, info) = markitdown_core::fetch::load_uri(&uri).unwrap();
                assert_eq!(convert_document(&bytes, &info, &opts).unwrap(), result);
            }
        }
        // Generic JSON and explicit notebook-extension dispatch retain the
        // original acceptance behavior; #2804 is an independent issue.
        assert!(
            converter_accepts(
                "IpynbConverter",
                input.as_bytes(),
                &mime_info("application/json")
            )
            .unwrap()
        );
        assert!(
            converter_accepts(
                "IpynbConverter",
                input.as_bytes(),
                &StreamInfo::from_path("note.ipynb")
            )
            .unwrap()
        );
    }
}

#[test]
fn canonical_mime_accepts_empty_notebook_and_utf8_bom() {
    let info = mime_info("application/x-ipynb+json");
    let opts = Options::default();
    let empty = br#"{"nbformat":4,"nbformat_minor":5,"metadata":{},"cells":[]}"#;
    assert!(converter_accepts("IpynbConverter", empty, &info).unwrap());
    assert_eq!(convert_document(empty, &info, &opts).unwrap().markdown, "");
    let bom = format!("\u{feff}{NOTEBOOK}");
    assert!(converter_accepts("IpynbConverter", bom.as_bytes(), &info).unwrap());
    assert_eq!(
        convert_document(bom.as_bytes(), &info, &opts)
            .unwrap()
            .markdown,
        MARKDOWN
    );
}
