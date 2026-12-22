//! Synthetic feed parity with the pinned markitdown 0.1.9 / minidom reader.
use markitdown_core::{Options, StreamInfo, convert_document, converter_accepts};

fn utf16(xml: &str, le: bool, bom: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    if bom {
        bytes.extend(if le { [0xff, 0xfe] } else { [0xfe, 0xff] });
    }
    for code in xml.encode_utf16() {
        bytes.extend(if le {
            code.to_le_bytes()
        } else {
            code.to_be_bytes()
        });
    }
    bytes
}

const RSS: &str = "<rss version='2.0'><channel><title>每日 🫖</title><item>\
                   <title>Crème</title><description>Vélo</description></item></channel></rss>";
const ATOM: &str = "<feed xmlns='http://www.w3.org/2005/Atom'><title>每日 🫖</title>\
                    <entry><title>Crème</title><summary>Vélo</summary></entry></feed>";

#[test]
fn utf16_feeds_preserve_title_and_markdown() {
    for (filename, feed) in [
        ("notes.rss", RSS),
        ("notes.atom", ATOM),
        ("notes.xml", ATOM),
    ] {
        let info = StreamInfo::from_path(filename);
        for le in [true, false] {
            let endian = if le { "UTF-16LE" } else { "UTF-16BE" };
            for bom in [true, false] {
                for enc in [None, Some("UTF-16"), Some(endian)] {
                    let content = match enc {
                        None => feed.to_owned(),
                        Some(e) => format!("<?xml version='1.0' encoding='{e}'?>{feed}"),
                    };
                    let bytes = utf16(&content, le, bom);
                    assert!(converter_accepts("RssConverter", &bytes, &info).unwrap());
                    let doc = convert_document(&bytes, &info, &Options::default()).unwrap();
                    assert_eq!(
                        doc.title.as_deref(),
                        Some("每日 🫖"),
                        "{filename} {endian} {enc:?} bom={bom}"
                    );
                    assert_eq!(doc.markdown, "# 每日 🫖\n\n## Crème\nVélo");
                }
            }
        }
    }
}

#[test]
fn utf16_non_feed_and_mismatched_declaration_are_not_claimed_as_feeds() {
    let info = StreamInfo::from_path("notes.xml");
    for le in [true, false] {
        let wrong = if le { "UTF-16BE" } else { "UTF-16LE" };
        for content in [
            "<notes><title>Not an RSS feed</title></notes>".to_string(),
            format!("<?xml version='1.0' encoding='UTF-8'?>{RSS}"),
            format!("<?xml version='1.0' encoding='{wrong}'?>{ATOM}"),
        ] {
            assert!(!converter_accepts("RssConverter", &utf16(&content, le, true), &info).unwrap());
        }
    }
    assert!(converter_accepts("RssConverter", RSS.as_bytes(), &info).unwrap());
}
