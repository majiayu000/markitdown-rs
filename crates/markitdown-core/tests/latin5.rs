use markitdown_core::{Options, StreamInfo, convert};

#[test]
fn latin5_and_windows1254_keep_their_distinct_c1_mappings() {
    let run = |charset: &str| {
        let info = StreamInfo {
            charset: Some(charset.into()),
            ..StreamInfo::from_path("legacy.txt")
        };
        convert(b"Price \x80; Turkish \xd0\xdd.", &info, &Options::default()).unwrap()
    };
    assert_eq!(run("iso-8859-9"), "Price \u{80}; Turkish Ğİ.");
    assert_eq!(run("windows-1254"), "Price €; Turkish Ğİ.");
}
