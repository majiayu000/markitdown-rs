use markitdown_core::{Options, StreamInfo, convert_document};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn book(chapter: &[u8]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let container = br#"<?xml version="1.0" encoding="UTF-8"?><container><rootfiles><rootfile full-path="OEBPS/book.opf"/></rootfiles></container>"#;
    let opf = br#"<package xmlns="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/" version="2.0"><metadata><dc:title>Synthetic Book</dc:title></metadata><manifest><item id="first" href="part.xhtml" media-type="application/xhtml+xml"/><item id="second" href="second.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="first"/><itemref idref="second"/></spine></package>"#;
    let second = br#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Next</title></head><body><p>Next chapter.</p></body></html>"#;
    for (name, content) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        ("META-INF/container.xml", container.as_slice()),
        ("OEBPS/book.opf", opf.as_slice()),
        ("OEBPS/part.xhtml", chapter),
        ("OEBPS/second.xhtml", second.as_slice()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn chapter(label: &str, encoding: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="{encoding}"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Part</title></head><body><p>{label}</p></body></html>"#
    )
}
fn convert(data: &[u8]) -> String {
    let doc = convert_document(
        data,
        &StreamInfo::from_path("synthetic.epub"),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(doc.title.as_deref(), Some("Synthetic Book"));
    doc.markdown
}
#[test]
fn valid_utf16_chapters_match_utf8_control_and_preserve_spine() {
    for label in ["Café.", "你好，世界。", "Hello 🙂", "Résumé &amp; café."] {
        let utf8 = chapter(label, "UTF-8");
        let control = convert(&book(utf8.as_bytes()));
        let expected = format!(
            "**Title:** Synthetic Book\n\n{}\n\nNext chapter.",
            label.replace("&amp;", "&")
        );
        assert_eq!(control, expected);
        for little in [true, false] {
            let utf16 = chapter(label, "UTF-16");
            let mut bytes = if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            for unit in utf16.encode_utf16() {
                bytes.extend(if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
            assert_eq!(
                convert(&book(&bytes)),
                control,
                "label={label}; little={little}"
            );
        }
    }
}
