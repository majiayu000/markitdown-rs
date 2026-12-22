//! A feed's HTML payload must not decide the format of the entire stream.
use markitdown_core::{Options, StreamInfo, convert_document, stream_info_guesses};

fn check_feed(source: &str, extension: &str) {
    let bytes = source.as_bytes();
    let opts = Options::default();
    let hint = StreamInfo::from_path(&format!("news.{extension}"));
    let expected = convert_document(bytes, &hint, &opts).unwrap();
    assert_eq!(expected.title.as_deref(), Some("Studio"));
    assert_eq!(expected.markdown, "# Studio\n\n## One\nStart\n\nHello");
    let actual = convert_document(bytes, &StreamInfo::default(), &opts).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn rss_item_header_does_not_turn_a_stream_into_an_html_page() {
    let rss = r#"<rss version="2.0"><channel><title>Studio</title><item><title>One</title><description><![CDATA[<header>Start</header><p>Hello</p>]]></description></item></channel></rss>"#;
    check_feed(rss, "rss");
    check_feed(
        &format!("<?xml version=\"1.0\"?>\n<!-- news -->\n{rss}"),
        "rss",
    );
}

#[test]
fn atom_content_body_does_not_hide_the_entry_or_feed_title() {
    let atom = r#"<feed><title>Studio</title><entry><title>One</title><content type="html"><![CDATA[<body>Start<p>Hello</p></body>]]></content></entry></feed>"#;
    check_feed(atom, "atom");
    let prefixed = atom
        .replace(
            "<feed>",
            r#"<a:feed xmlns:a="http://www.w3.org/2005/Atom">"#,
        )
        .replace("</feed>", "</a:feed>")
        .replace("<title>", "<a:title>")
        .replace("</title>", "</a:title>")
        .replace("<entry>", "<a:entry>")
        .replace("</entry>", "</a:entry>")
        .replace("<content ", "<a:content ")
        .replace("</content>", "</a:content>");
    check_feed(&prefixed, "atom");
    // A stream can be larger than the text sniffing sample.
    check_feed(
        &atom.replace("</feed>", &format!("{}</feed>", " ".repeat(70_000))),
        "atom",
    );
}

#[test]
fn html_pages_and_similar_names_keep_the_html_converter() {
    for page in [
        "<!doctype html><html><body><header>News</header></body></html>",
        "<?xml version=\"1.0\"?><html><head><title>Page</title></head><body>News</body></html>",
        "<feed><header>News</header><aside><entry>Example</entry></aside></feed>",
        "<rss><body>News</body></rss>",
        "<feed xmlns='urn:sample'><entry><header>News</header></entry></feed>",
        "<feedback><header>News</header></feedback>",
        "<section><header>News</header><feed>Examples</feed></section>",
    ] {
        let guesses = stream_info_guesses(page.as_bytes(), &StreamInfo::default());
        assert_eq!(guesses[0].mimetype.as_deref(), Some("text/html"), "{page}");
    }
}
