use markitdown_core::{Options, StreamInfo, convert_document};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local! {
    static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;
impl Counting {
    fn count() {
        ALLOCATIONS.with(|n| {
            if let Some(v) = n.get() {
                n.set(Some(v + 1));
            }
        });
    }
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::count();
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn info(extension: &str) -> StreamInfo {
    StreamInfo {
        url: Some("https://example.invalid/news/index.xml".into()),
        ..StreamInfo::from_path(&format!("feed.{extension}"))
    }
}

#[test]
fn feed_field_ancestors_and_first_matching_field_keep_exact_links() {
    let rss = r#"<rss xmlns:c="http://purl.org/rss/1.0/modules/content/" xml:base="../"><channel xml:base="channel/"><title>News</title><item xml:base="item/"><title>First</title><description xml:base="details/"><![CDATA[<p><a href="page">Details</a></p>]]></description><description xml:base="ignored/"><![CDATA[<a href="not-used">Ignore</a>]]></description><c:encoded xml:base="https://second.invalid/root/"><![CDATA[<p><img src="picture.png" alt="Image"></p>]]></c:encoded></item><item><title>Second</title><description><![CDATA[<a href="next">Next</a>]]></description></item></channel></rss>"#;
    let atom = r#"<a:feed xmlns:a="http://www.w3.org/2005/Atom" xmlns:other="urn:other" xml:base="../"><a:title>News</a:title><a:entry xml:base="item/"><a:title>First</a:title><other:summary xml:base="ignored/">Ignored</other:summary><a:summary type="html" xml:base="details/"><![CDATA[<a href="page">Details</a>]]></a:summary><a:summary type="html" xml:base="ignored/">Ignore</a:summary><a:content type="html" xml:base="https://second.invalid/root/"><![CDATA[<img src="picture.png" alt="Image">]]></a:content></a:entry><a:entry><a:title>Second</a:title><a:content type="html"><![CDATA[<a href="next">Next</a>]]></a:content></a:entry></a:feed>"#;
    for (source, ext, expected) in [
        (
            rss,
            "rss",
            "# News\n\n## First\n[Details](https://example.invalid/channel/item/details/page)\n\n![Image](https://second.invalid/root/picture.png)\n## Second\n[Next](https://example.invalid/channel/next)",
        ),
        (
            atom,
            "atom",
            "# News\n\n## First\n[Details](https://example.invalid/item/details/page)\n\n![Image](https://second.invalid/root/picture.png)\n## Second\n[Next](https://example.invalid/next)",
        ),
    ] {
        let actual = convert_document(source.as_bytes(), &info(ext), &Options::default()).unwrap();
        assert_eq!(actual.title.as_deref(), Some("News"));
        assert_eq!(actual.markdown, expected, "{ext}");
    }
}

fn check_inherited_allocations(ext: &str, rss: bool) {
    let make = |attribute: &str, rss: bool| {
        if rss {
            format!(
                "<rss {attribute}='https://example.invalid/news/index.xml'><channel>{}</channel></rss>",
                r#"<item><description><![CDATA[<a href="page">Link</a>]]></description></item>"#
                    .repeat(512)
            )
        } else {
            format!("<feed {attribute}='https://example.invalid/news/index.xml'>{}</feed>", r#"<entry><content type="html"><![CDATA[<a href="page">Link</a>]]></content></entry>"#.repeat(512))
        }
    };
    let base = make("xml:base", rss);
    let unused = make("unusedxx", rss);
    let info = info(ext);
    let convert = |s: &str| {
        ALLOCATIONS.with(|n| n.set(Some(0)));
        let document = convert_document(s.as_bytes(), &info, &Options::default()).unwrap();
        let count = ALLOCATIONS.with(|n| n.replace(None).unwrap());
        (document, count)
    };
    let _ = convert(&unused);
    let (wanted, ignored_count) = convert(&unused);
    let (actual, inherited_count) = convert(&base);
    assert_eq!(actual, wanted, "{ext}");
    assert_eq!(
        actual
            .markdown
            .matches("[Link](https://example.invalid/news/page)")
            .count(),
        512
    );
    eprintln!("{ext}: inherited {inherited_count}, ignored attribute {ignored_count}");
    // An inherited base adds only a constant amount of work relative to
    // an unrelated attribute of equal length, not one URL allocation per field.
    assert!(
        inherited_count <= ignored_count + 64,
        "{ext}: inherited base allocates per field: {inherited_count} vs {ignored_count}"
    );
}

#[test]
fn rss_inherited_base_does_not_allocate_again_for_every_field() {
    check_inherited_allocations("rss", true);
}

#[test]
fn atom_inherited_base_does_not_allocate_again_for_every_field() {
    check_inherited_allocations("atom", false);
}
