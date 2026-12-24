//! Pinned markitdown 0.1.9 / CPython's Shift_JIS and CP932 decoders differ
//! for six standard JIS punctuation mappings.
use markitdown_core::{Options, StreamInfo, convert};

#[test]
fn explicit_shift_jis_uses_jis_punctuation_without_changing_cp932() {
    let data = b"\x93\xfa\x96\x7b \x81\x60\x81\x61\x81\x7c\x81\x91\x81\x92\x81\xca \\~";
    let run = |charset: &str| {
        let info = StreamInfo {
            charset: Some(charset.into()),
            ..StreamInfo::from_path("legacy.txt")
        };
        convert(data, &info, &Options::default()).unwrap()
    };
    for charset in ["shift_jis", "shiftjis", "sjis", "s_jis", "csshiftjis"] {
        assert_eq!(run(charset), "日本 〜‖−¢£¬ \\~", "{charset}");
    }
    for charset in ["cp932", "ms932", "mskanji"] {
        assert_eq!(run(charset), "日本 ～∥－￠￡￢ \\~", "{charset}");
    }
}

#[test]
fn punctuation_rewrite_uses_byte_pairs_not_decoded_characters() {
    // Existing WHATWG extension mappings must not change merely because
    // they have the same output character as a standard JIS byte pair.
    let info = |charset: &str| StreamInfo {
        charset: Some(charset.into()),
        ..StreamInfo::from_path("legacy.txt")
    };
    let bytes = b"\xee\xf9\x81\xca\xfa\x54 \x82\x81\x60\x81\x60";
    assert_eq!(
        convert(bytes, &info("shift_jis"), &Options::default()).unwrap(),
        "￢¬￢ ａ`〜"
    );
    assert_eq!(
        convert(bytes, &info("cp932"), &Options::default()).unwrap(),
        "￢￢￢ ａ`～"
    );
}
