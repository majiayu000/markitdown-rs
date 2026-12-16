use markitdown_core::{Options, StreamInfo, convert};

#[test]
fn text_conversion_preserves_utf8_split_at_charset_sample_boundary() {
    for ch in ['é', '€', '😀'] {
        for split in 1..ch.len_utf8() {
            let mut input = "a".repeat(65536 - split);
            input.push(ch);
            input.push_str(" after the sample");
            let output = convert(
                input.as_bytes(),
                &StreamInfo::from_path("boundary.txt"),
                &Options::default(),
            )
            .unwrap();
            assert_eq!(output, input, "{ch:?}, split {split}");
        }
    }
}

#[test]
fn text_conversion_preserves_explicit_legacy_charset() {
    let mut data = vec![b'a'; 65535];
    data.extend_from_slice(b"\xe9 after the sample");
    let info = StreamInfo {
        charset: Some("cp1252".into()),
        ..StreamInfo::from_path("legacy.txt")
    };
    let output = convert(&data, &info, &Options::default()).unwrap();
    assert_eq!(output, format!("{}é after the sample", "a".repeat(65535)));
}

#[test]
fn explicit_utf8_sig_only_removes_the_first_signature() {
    for (charset, input, expected) in [
        ("utf-8-sig", "\u{feff}报告", "报告"),
        ("UTF_8_SIG", "报告", "报告"),
        ("utf-8-sig", "\u{feff}\u{feff}报告", "\u{feff}报告"),
        ("utf-8-sig", "A\u{feff}B", "A\u{feff}B"),
        ("utf-8", "\u{feff}报告", "\u{feff}报告"),
    ] {
        let info = StreamInfo {
            charset: Some(charset.into()),
            ..StreamInfo::from_path("report.txt")
        };
        let opts = Options::default();
        assert_eq!(convert(input.as_bytes(), &info, &opts).unwrap(), expected);
        let doc =
            markitdown_core::convert_with("PlainTextConverter", input.as_bytes(), &info, &opts)
                .unwrap();
        assert_eq!(doc.markdown, expected);
    }
}
