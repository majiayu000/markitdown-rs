use markitdown_core::{Options, StreamInfo, convert};

#[test]
fn blockquotes_preserve_line_prefixes_and_spacing() {
    for (html, markdown) in [
        ("<blockquote></blockquote>", ""),
        (
            "<p>Before</p><blockquote>   </blockquote><p>After</p>",
            "Before\n\nAfter",
        ),
        (
            "<blockquote><p>第一段 ☕</p><p><em>café</em> &amp; tea</p></blockquote>",
            "> 第一段 ☕\n>\n> *café* & tea",
        ),
        (
            "<blockquote><p>outer</p><blockquote><p>inner</p></blockquote><p>end</p></blockquote>",
            "> outer\n>\n> > inner\n>\n> end",
        ),
        (
            "<h3>A<blockquote>quoted</blockquote>B</h3>",
            "### A quoted B",
        ),
    ] {
        let result = convert(
            html.as_bytes(),
            &StreamInfo::from_path("note.html"),
            &Options::default(),
        )
        .unwrap();
        assert_eq!(result, markdown, "{html}");
    }
}
