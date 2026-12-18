use markitdown_core::{Options, StreamInfo, convert_document};

#[test]
fn title_and_body_use_the_first_descendant_in_document_order() {
    for (html, title, markdown) in [
        (
            "<section><!--note--><div><title>章一</title></div></section>\
             <title>Later</title><body>Shown</body><body>Not shown</body>",
            Some("章一"),
            "Shown",
        ),
        (
            "<title></title><title>Later</title><body></body><body>More</body>",
            None,
            "",
        ),
        ("<title>Notes</title><body><p>Draft", Some("Notes"), "Draft"),
        ("<p>one</p><p>two</p>", None, "one\n\ntwo"),
    ] {
        let doc = convert_document(
            html.as_bytes(),
            &StreamInfo::from_path("guide.html"),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(doc.title.as_deref(), title, "{html}");
        assert_eq!(doc.markdown, markdown, "{html}");
    }
}
