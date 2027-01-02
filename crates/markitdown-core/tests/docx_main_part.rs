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

#[test]
fn alternate_main_inference_requires_unambiguous_complete_metadata() {
    const REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    const WORD: &str =
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
    const MACRO: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";
    const A: &str = "word/body.xml";
    const B: &str = "word/other.xml";
    let relation =
        |id: &str, target: &str| format!(r#"<Relationship {id} Type="{REL}" Target="{target}"/>"#);
    let part = |name, content| format!(r#"<Override PartName="/{name}" ContentType="{content}"/>"#);
    let good_rel = relation(r#"Id="a""#, A);
    let good_part = part(A, WORD);
    let doc = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Ordinary test content.</w:t></w:r></w:p></w:body></w:document>"#;
    let mut failures = Vec::new();
    for (name, relations, types, valid) in [
        ("single", good_rel.clone(), good_part.clone(), true),
        ("macro", good_rel.clone(), part(A, MACRO), true),
        ("missing-id", relation("", A), good_part.clone(), false),
        (
            "empty-id",
            relation(r#"Id="""#, A),
            good_part.clone(),
            false,
        ),
        (
            "first-untyped",
            format!("{}{good_rel}", relation(r#"Id="b""#, B)),
            good_part.clone(),
            false,
        ),
        (
            "two-typed",
            format!("{good_rel}{}", relation(r#"Id="b""#, B)),
            format!("{good_part}{}", part(B, WORD)),
            false,
        ),
        (
            "duplicate-override",
            good_rel.clone(),
            format!("{good_part}{}", part(A, "application/xml")),
            false,
        ),
        (
            "missing-part",
            relation(r#"Id="a""#, "word/missing.xml"),
            part("word/missing.xml", WORD),
            false,
        ),
        ("no-override", good_rel.clone(), String::new(), false),
        (
            "internal",
            relation(r#"Id="a" TargetMode="Internal""#, A),
            good_part.clone(),
            true,
        ),
        (
            "space-id",
            relation(r#"Id=" ""#, A),
            good_part.clone(),
            false,
        ),
        (
            "embedded-space-id",
            relation(r#"Id="a b""#, A),
            good_part.clone(),
            false,
        ),
        (
            "external-mode",
            relation(r#"Id="a" TargetMode="External""#, A),
            good_part.clone(),
            false,
        ),
        (
            "unknown-mode",
            relation(r#"Id="a" TargetMode="Unexpected""#, A),
            good_part.clone(),
            false,
        ),
        (
            "duplicate-id",
            format!(r#"{good_rel}<Relationship Id="a" Type="unrelated" Target="{B}"/>"#),
            good_part.clone(),
            false,
        ),
        (
            "unrelated-valid",
            format!(r#"{good_rel}<Relationship Id="b" Type="unrelated" Target="{B}"/>"#),
            good_part.clone(),
            true,
        ),
        ("bad-rels-root", good_rel.clone(), good_part.clone(), false),
        ("bad-types-root", good_rel.clone(), good_part.clone(), false),
    ] {
        let rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{relations}</Relationships>"#
        );
        let types = format!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">{types}</Types>"#
        );
        let rels = if name == "bad-rels-root" {
            rels.replace("Relationships", "WrongRoot")
        } else {
            rels
        };
        let types = if name == "bad-types-root" {
            types
                .replace("<Types", "<WrongRoot")
                .replace("</Types>", "</WrongRoot>")
        } else {
            types
        };
        let bytes = archive(&[
            ("_rels/.rels", &rels),
            ("[Content_Types].xml", &types),
            (A, doc),
            (B, doc),
            ("readme.txt", "Ordinary ZIP control"),
        ]);
        let opts = Options::default();
        let result = convert_document(&bytes, &StreamInfo::from_path("word"), &opts);
        let pass = if valid {
            let explicit =
                convert_document(&bytes, &StreamInfo::from_path("word.docx"), &opts).unwrap();
            result.is_ok_and(|inferred| inferred == explicit)
        } else {
            result.is_ok_and(|inferred| inferred.markdown.contains("## File: readme.txt"))
        };
        if !pass {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
