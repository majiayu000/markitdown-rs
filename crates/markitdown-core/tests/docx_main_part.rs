use std::io::{Cursor, Write};

use markitdown_core::{Options, StreamInfo, convert_document};
use zip::{ZipWriter, write::SimpleFileOptions};

fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn document(part: &str, target: &str) -> Vec<u8> {
    let types = format!(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{part}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#
    );
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="document" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{target}"/></Relationships>"#
    );
    archive(&[
        ("[Content_Types].xml", &types),
        ("_rels/.rels", &rels),
        (
            part,
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Ordinary test content.</w:t></w:r></w:p></w:body></w:document>"#,
        ),
    ])
}

#[test]
fn extensionless_word_main_part_matches_explicit_docx() {
    for (part, target) in [
        ("word/document.xml", "/word/document.xml"),
        ("word/document2.xml", "/word/document2.xml"),
        ("word/document2.xml", "word/document2.xml"),
    ] {
        let bytes = document(part, target);
        let explicit = convert_document(
            &bytes,
            &StreamInfo::from_path("word.docx"),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(explicit.markdown, "Ordinary test content.");
        let inferred =
            convert_document(&bytes, &StreamInfo::from_path("word"), &Options::default()).unwrap();
        assert_eq!(inferred, explicit, "main part {part} target {target}");
    }
}

#[test]
fn ordinary_zip_remains_zip() {
    let bytes = archive(&[("readme.txt", "A normal zip file, not an Office document.")]);
    let result = convert_document(
        &bytes,
        &StreamInfo::from_path("ordinary-zip"),
        &Options::default(),
    )
    .unwrap();
    assert!(result.markdown.contains("## File: readme.txt"));
    assert!(
        result
            .markdown
            .contains("A normal zip file, not an Office document.")
    );
}
