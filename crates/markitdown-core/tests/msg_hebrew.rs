use markitdown_core::{Options, StreamInfo, convert_document};
use std::io::{Cursor, Write};

fn check(internet: u32, body: &[u8], unicode: Option<&str>, expected: &str) {
    let mut msg = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    let mut props = vec![0; 32];
    for word in [0x3ffd_0003, 0, 1252, 0, 0x3fde_0003, 0, internet, 0] {
        props.extend_from_slice(&word.to_le_bytes());
    }
    let mut write = |name: &str, data: &[u8]| {
        msg.create_stream(name).unwrap().write_all(data).unwrap();
    };
    write("/__properties_version1.0", &props);
    write("/__substg1.0_0037001E", b"R\xe9sum\xe9\0");
    write("/__substg1.0_1000001E", body);
    if let Some(text) = unicode {
        let wide: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        write("/__substg1.0_1000001F", &wide);
    }
    let doc = convert_document(
        &msg.into_inner().into_inner(),
        &StreamInfo::from_path("sample.msg"),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(doc.title.as_deref(), Some("Résumé"));
    assert_eq!(
        doc.markdown,
        format!("# Email Message\n\n**Subject:** Résumé\n\n## Content\n\n{expected}"),
        "Internet code page {internet}"
    );
}

#[test]
fn logical_hebrew_keeps_text_and_digits_in_stored_order() {
    check(38598, b"\xf9\xec\xe5\xed 123\0", None, "שלום 123");
}

const PRICE: &[u8] = b"\xf9\xec\xe5\xed \xa4123\0";

#[test]
fn logical_hebrew_uses_iso_currency_not_windows_shekel() {
    check(38598, PRICE, None, "שלום ¤123");
}

#[test]
fn existing_code_pages_and_unicode_precedence() {
    check(28598, PRICE, None, "שלום ¤123");
    check(1255, PRICE, None, "שלום ₪123");
    check(99999, PRICE, None, "ùìåí ¤123");
    check(38598, PRICE, Some("שלום 🐟"), "שלום 🐟");
}
