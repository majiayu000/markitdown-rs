use markitdown_core::{Options, StreamInfo, convert};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn picture_label(label: &str, keep_data_uris: bool) -> String {
    let fixture = include_bytes!("../../../tests/fixtures/pptx/gen-groups-pictures.pptx");
    let mut input = ZipArchive::new(Cursor::new(fixture)).unwrap();
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..input.len() {
        let mut part = input.by_index(i).unwrap();
        let name = part.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        if name == "ppt/slides/slide1.xml" {
            let xml = String::from_utf8(bytes).unwrap();
            let marker = r#"name="Picture 9" descr="   ""#;
            assert_eq!(xml.matches(marker).count(), 1);
            bytes = xml
                .replace(marker, &format!(r#"name="Picture 9" descr="{label}""#))
                .into_bytes();
        }
        output
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        output.write_all(&bytes).unwrap();
    }
    let bytes = output.finish().unwrap().into_inner();
    convert(
        &bytes,
        &StreamInfo::from_path("pictures.pptx"),
        &Options {
            keep_data_uris,
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn ordinary_picture_labels_and_other_images_are_unchanged() {
    let output = picture_label("Output directory C:", false);
    let expected = include_str!("../../../tests/snapshots/pptx/gen-groups-pictures.pptx.md")
        .trim_end()
        .replace("![Picture 9]", "![Output directory C:]");
    assert_eq!(output.trim_end(), expected);
}

#[test]
fn literal_backslashes_survive_picture_alt_markdown() {
    for keep_data_uris in [false, true] {
        let control = picture_label("Output directory C:", keep_data_uris);
        assert!(control.contains(if keep_data_uris {
            "![Output directory C:](data:image/"
        } else {
            "![Output directory C:](Picture9.jpg)"
        }));
        for (label, escaped) in [
            (r"Output directory C:\", r"Output directory C:\\"),
            (r"Output directory C:\\", r"Output directory C:\\\\"),
            (r"Output directory C:\notes", r"Output directory C:\\notes"),
        ] {
            let expected = control.replace("![Output directory C:]", &format!("![{escaped}]"));
            assert_eq!(picture_label(label, keep_data_uris), expected);
        }
    }
}
