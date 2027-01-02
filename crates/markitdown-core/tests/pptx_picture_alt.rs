use markitdown_core::{Options, StreamInfo, convert};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn picture_label(label: &str, keep_data_uris: bool) -> String {
    let label = label
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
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

#[test]
fn image_alt_is_literal_after_existing_whitespace_and_bracket_normalization() {
    for keep_data_uris in [false, true] {
        let control = picture_label("Output directory C:", keep_data_uris);
        for (label, escaped) in [
            (r"`C:\path`", r"\`C:\\path\`"),
            (
                r"*path* _folder_ ~~new~~",
                r"\*path\* \_folder\_ \~\~new\~\~",
            ),
            ("literal &amp; &#65; <tag>", r"literal \&amp; \&#65; \<tag>"),
            (
                r" [`C:\path`] *A*&amp;\ [end] ",
                r"\`C:\\path\` \*A\*\&amp;\\ end",
            ),
            ("Fish & Chips", "Fish & Chips"),
            ("A [logo] with   spaces", "A logo with spaces"),
        ] {
            let expected = control.replace("![Output directory C:]", &format!("![{escaped}]"));
            assert_eq!(picture_label(label, keep_data_uris), expected, "{label:?}");
        }
        let long = r"`C:\path` *word* &amp; [label] ".repeat(100);
        let escaped = r"\`C:\\path\` \*word\* \&amp; label ".repeat(100);
        let expected = control.replace(
            "![Output directory C:]",
            &format!("![{}]", escaped.trim_end()),
        );
        assert_eq!(picture_label(&long, keep_data_uris), expected);
    }
}

#[test]
fn inert_alt_punctuation_keeps_existing_raw_markdown() {
    for keep in [false, true] {
        let control = picture_label("Output directory C:", keep);
        for (label, expected_label) in [
            ("texture_grid_R2", "texture_grid_R2"),
            ("R&D plan", "R&D plan"),
            ("damage_report_2026.png", "damage_report_2026.png"),
            ("Δ < 2; ~1ms", "Δ < 2; ~1ms"),
            ("2 * 2", "2 * 2"),
            ("2 * 2 * 2", "2 * 2 * 2"),
            ("a__b__c", "a__b__c"),
            (
                r"C:\damage_report_2026.png & R&D",
                r"C:\\damage_report_2026.png & R&D",
            ),
            ("A `single tick", "A `single tick"),
            ("*", "*"),
        ] {
            assert_eq!(
                picture_label(label, keep),
                control.replace("![Output directory C:]", &format!("![{expected_label}]")),
                "{label:?}"
            );
        }
    }
}

#[test]
fn link_like_alt_text_does_not_consume_existing_markdown_escapes() {
    for keep in [false, true] {
        let control = picture_label("Output directory C:", keep);
        for (label, expected_label) in [
            ("<https://example.invalid>", r"\<https\://example.invalid>"),
            (
                "<HTTP://example.invalid/a?q=b&c=d>",
                r"\<HTTP\://example.invalid/a?q=b&c=d>",
            ),
            (
                "<https://example.invalid/_dir_*name*>",
                r"\<https\://example.invalid/\_dir\_\*name\*>",
            ),
            (
                "See *https://example.invalid* now.",
                r"See \*https\://example.invalid\* now.",
            ),
            (
                "label ~https://example.invalid~ text",
                r"label \~https\://example.invalid\~ text",
            ),
            ("*www.example.invalid*", r"\*www\.example.invalid\*"),
            ("<www.example.invalid>", r"\<www\.example.invalid>"),
            (
                "https://example.invalid/?x=&amp;",
                r"https\://example.invalid/?x=\&amp;",
            ),
            (
                "<http://www.example.invalid>",
                r"\<http\://www\.example.invalid>",
            ),
            (
                "Docs https://example.invalid/wiki",
                "Docs https://example.invalid/wiki",
            ),
            (
                "See www.example.invalid/v1?q=abc",
                "See www.example.invalid/v1?q=abc",
            ),
            (
                "https://example.invalid/one?q=two&x=three",
                "https://example.invalid/one?q=two&x=three",
            ),
            ("a@example.invalid", "a@example.invalid"),
            ("<person@example.invalid>", r"\<person@example.invalid>"),
            (
                "<mailto:person@example.invalid>",
                r"\<mailto:person@example.invalid>",
            ),
            (
                "word _person@example.invalid_ path",
                r"word \_person@example.invalid\_ path",
            ),
            ("R&D plan", "R&D plan"),
        ] {
            let expected =
                control.replace("![Output directory C:]", &format!("![{expected_label}]"));
            assert_eq!(picture_label(label, keep), expected, "{label:?}");
        }
    }
}
