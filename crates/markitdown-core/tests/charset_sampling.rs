use markitdown_core::{Options, StreamInfo, convert};

#[test]
fn csv_without_hints_keeps_utf8_at_and_after_the_sample_boundary() {
    // A truncated UTF-8 sequence must not make a long CSV look like UTF-16.
    let header = "name,city\nAlice,";
    for pos in [65535, 65536, 65538] {
        let city = "N".repeat(pos - header.len()) + "é";
        let input = format!("{header}{city}\n");
        let output = convert(
            input.as_bytes(),
            &StreamInfo::default(),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(
            output,
            format!("| name | city |\n| --- | --- |\n| Alice | {city} |")
        );
    }
}

#[test]
fn an_ascii_prefix_does_not_relax_explicit_ascii_or_accept_invalid_utf8() {
    let mut input = b"name,city\nAlice,".to_vec();
    input.resize(65536, b'N');
    input.push(0xe9);
    assert!(convert(&input, &StreamInfo::default(), &Options::default()).is_err());
    input.pop();
    input.extend_from_slice("é".as_bytes());
    let ascii = StreamInfo {
        charset: Some("ascii".into()),
        ..StreamInfo::from_path("cities.csv")
    };
    assert!(convert(&input, &ascii, &Options::default()).is_err());
}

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
