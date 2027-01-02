use markitdown_core::{Options, StreamInfo, convert, convert_with};

#[test]
fn short_japanese_roster_is_not_ascii() {
    let data = b"\x1b$BL>A0\x1b(B,\x1b$BG/Np\x1b(B\n\x1b$BEDCf\x1b(B,30\n\x1b$B:4F#\x1b(B,25";
    let opts = Options::default();
    for (path, name, expected) in [
        (
            "names.txt",
            "PlainTextConverter",
            "名前,年齢\n田中,30\n佐藤,25",
        ),
        (
            "names.csv",
            "CsvConverter",
            "| 名前 | 年齢 |\n| --- | --- |\n| 田中 | 30 |\n| 佐藤 | 25 |",
        ),
    ] {
        let info = StreamInfo::from_path(path);
        assert_eq!(convert(data, &info, &opts).unwrap(), expected);
        assert_eq!(
            convert_with(name, data, &info, &opts).unwrap().markdown,
            expected
        );
    }
}

#[test]
fn jis_trail_bytes_are_not_csv_delimiters() {
    // が and あ end in bytes that look like a comma and a double quote.
    for field in ["\x1b$B$,$\"\x1b(B", "\"\x1b$B$,$\"\x1b(B\""] {
        let input = format!("id,name,note\r\n1,{field},\"x,y\"\r\n");
        let info = StreamInfo::from_path("names.csv");
        assert_eq!(
            convert(input.as_bytes(), &info, &Options::default()).unwrap(),
            "| id | name | note |\n| --- | --- | --- |\n| 1 | があ | x,y |"
        );
    }
}

#[test]
fn require_complete_jis_runs_and_an_undeclared_charset() {
    let opts = Options::default();
    let mut info = StreamInfo::from_path("sample.txt");
    let jis = "\x1b$BEDCf\x1b(B";
    for input in [
        "\x1b[32mOK\x1b[0m",
        "\x1b(BOK",
        "\x1b$B!",
        "\x1b$BEDCf",
        "\x1b$BEDC\x1b(B",
        "\x1b$B!!\x1b(B",
        "\x1b$BEDCf\x1b(B\x1b$BED",
        "\x1b[32m\x1b$BEDCf\x1b(B",
        "\x1b$BEDCf\x1b(Bé",
    ] {
        assert_eq!(convert(input.as_bytes(), &info, &opts).unwrap(), input);
    }
    let late = format!("{}{jis}", "a".repeat(65535));
    assert_eq!(convert(late.as_bytes(), &info, &opts).unwrap(), late);
    for charset in ["ascii", "utf-8", "cp1252"] {
        info.charset = Some(charset.to_string());
        assert_eq!(convert(jis.as_bytes(), &info, &opts).unwrap(), jis);
    }
}

#[test]
fn text_fallback_for_other_formats_keeps_literal_escapes() {
    let input = "<tag>\x1b$BEDCf\x1b(B</tag>";
    for path in ["data.xml", "notes.md", "source.py"] {
        let info = StreamInfo::from_path(path);
        assert_eq!(
            convert(input.as_bytes(), &info, &Options::default()).unwrap(),
            input
        );
    }
}
