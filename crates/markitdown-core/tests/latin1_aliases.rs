use markitdown_core::{Options, StreamInfo, convert};

#[test]
fn latin1_aliases_preserve_c1_bytes_in_explicit_text_charsets() {
    let decode = |charset: &str| {
        convert(
            b"Price \x80; caf\xe9.",
            &StreamInfo {
                charset: Some(charset.into()),
                ..StreamInfo::from_path("legacy.txt")
            },
            &Options::default(),
        )
    };
    for alias in [
        " ISO_IR_100 ",
        "iso-8859-1:1987",
        "csISOLatin1",
        "IBM819",
        "iso8859",
        "latin",
    ] {
        assert_eq!(decode(alias).unwrap(), "Price \u{80}; café.", "{alias}");
    }
    assert_eq!(decode("windows-1252").unwrap(), "Price €; café.");
}
