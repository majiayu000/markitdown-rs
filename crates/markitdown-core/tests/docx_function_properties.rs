use markitdown_core::{Options, StreamInfo, convert};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn equations(arg_pr: &str) -> String {
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body>
        <w:p><w:r><w:t>Before</w:t></w:r><m:oMath><m:r><m:t>y=2</m:t></m:r></m:oMath></w:p>
        <w:p><m:oMath><m:func><m:fName>{arg_pr}<m:r><m:t>si</m:t></m:r><m:r><m:t>n</m:t></m:r></m:fName><m:e><m:r><m:t>x</m:t></m:r></m:e></m:func></m:oMath></w:p>
        <w:p><m:oMath><m:r><m:t>z=3</m:t></m:r></m:oMath><w:r><w:t>After</w:t></w:r></w:p>
        </w:body></w:document>"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        ("word/document.xml", document.as_str()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    convert(
        &bytes,
        &StreamInfo::from_path("equations.docx"),
        &Options::default(),
    )
    .unwrap()
}

#[test]
fn split_function_name_without_properties() {
    assert_eq!(equations(""), "Before$y=2$\n\n$\\sin(x)$\n\n$z=3$After");
}

#[test]
fn function_argument_formatting_preserves_all_equations() {
    assert_eq!(
        equations(r#"<m:argPr><m:argSz m:val="-1"/></m:argPr>"#),
        equations("")
    );
}
