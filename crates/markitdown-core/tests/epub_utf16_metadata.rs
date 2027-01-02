use markitdown_core::{Options, StreamInfo, convert_document};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn xml(input: &str, encoding: Option<bool>, declaration: Option<&str>) -> Vec<u8> {
    let input = if let Some(label) = declaration {
        &format!(r#"<?xml version="1.0" encoding="{label}"?>{input}"#)
    } else {
        input
    };
    match encoding {
        None => input.as_bytes().to_vec(),
        Some(little) => {
            let mut bytes = if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            for unit in input.encode_utf16() {
                bytes.extend(if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
            bytes
        }
    }
}
fn book(container_encoding: Option<bool>, package_encoding: Option<bool>) -> Vec<u8> {
    let declaration = |encoding: Option<bool>| {
        if encoding.is_some() {
            Some("UTF-16")
        } else {
            Some("UTF-8")
        }
    };
    book_with_declarations(
        container_encoding,
        declaration(container_encoding),
        package_encoding,
        declaration(package_encoding),
    )
}
fn book_with_declarations(
    container_encoding: Option<bool>,
    container_decl: Option<&str>,
    package_encoding: Option<bool>,
    package_decl: Option<&str>,
) -> Vec<u8> {
    let container = xml(
        r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        container_encoding,
        container_decl,
    );
    let package = xml(
        r#"<package xmlns="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/" version="3.0" unique-identifier="id"><metadata><dc:title>Synthetic Book Café</dc:title><dc:identifier id="id">urn:uuid:2d24f716-717a-411b-acf4-ff4385db63bc</dc:identifier><dc:language>en</dc:language><meta property="dcterms:modified">2026-12-28T00:00:00Z</meta></metadata><manifest><item id="chapter" href="chapter.xhtml" media-type="application/xhtml+xml" properties="nav"/></manifest><spine><itemref idref="chapter"/></spine></package>"#,
        package_encoding,
        package_decl,
    );
    let chapter = br##"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Chapter</title></head><body><nav epub:type="toc"><ol><li><a href="#start">Contents</a></li></ol></nav><p id="start">Ordinary chapter.</p></body></html>"##;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        ("META-INF/container.xml", container.as_slice()),
        ("OEBPS/book.opf", package.as_slice()),
        ("OEBPS/chapter.xhtml", chapter.as_slice()),
    ] {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[test]
fn valid_utf16_container_and_package_match_utf8_control() {
    let info = StreamInfo::from_path("synthetic.epub");
    let options = Options::default();
    let baseline = convert_document(&book(None, None), &info, &options).unwrap();
    assert_eq!(baseline.title.as_deref(), Some("Synthetic Book Café"));
    assert!(baseline.markdown.contains("Ordinary chapter."));
    let mut failures = 0;
    for container in [None, Some(true), Some(false)] {
        for package in [None, Some(true), Some(false)] {
            match convert_document(&book(container, package), &info, &options) {
                Ok(doc) if doc.title == baseline.title && doc.markdown == baseline.markdown => {
                    eprintln!("container={container:?} package={package:?}: exact pass")
                }
                Ok(doc) => {
                    failures += 1;
                    eprintln!(
                        "container={container:?} package={package:?}: unexpected output {:?}",
                        doc.markdown
                    );
                }
                Err(error) => {
                    failures += 1;
                    eprintln!("container={container:?} package={package:?}: error {error}");
                }
            }
        }
    }
    assert_eq!(
        failures, 0,
        "valid XML encoding combinations should match UTF8"
    );
}

#[test]
fn bom_and_encoding_declaration_must_agree_in_both_metadata_parts() {
    let info = StreamInfo::from_path("synthetic.epub");
    let options = Options::default();
    let baseline = convert_document(&book(None, None), &info, &options).unwrap();
    let mut failures = 0;
    for container in [true, false] {
        for little in [true, false] {
            let correct = if little { "UTF-16LE" } else { "UTF-16BE" };
            let incorrect = if little { "UTF-16BE" } else { "UTF-16LE" };
            for (declaration, valid) in [
                (None, true),
                (Some("UTF-16"), true),
                (Some("uTf-16"), true),
                (Some(correct), true),
                (Some(incorrect), false),
                (Some("UTF-8"), false),
                (Some("ISO-8859-1"), false),
            ] {
                let bytes = if container {
                    book_with_declarations(Some(little), declaration, None, Some("UTF-8"))
                } else {
                    book_with_declarations(None, Some("UTF-8"), Some(little), declaration)
                };
                let result = convert_document(&bytes, &info, &options);
                let ok = if valid {
                    result.is_ok_and(|doc| {
                        doc.title == baseline.title && doc.markdown == baseline.markdown
                    })
                } else {
                    result.is_err()
                };
                if !ok {
                    failures += 1;
                    eprintln!(
                        "container={container}, little={little}, declaration={declaration:?}, valid={valid}"
                    );
                }
            }
        }
    }
    assert_eq!(failures, 0);
}
