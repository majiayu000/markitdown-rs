use markitdown_core::{Options, StreamInfo, convert_with};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;
thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() == 5 {
            COUNT.with(|count| {
                if let Some(n) = count.get() {
                    count.set(Some(n + 1));
                }
            });
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn normalized_utf8_label_needs_no_temporary_copies() {
    let info = StreamInfo {
        charset: Some("utf-8".into()),
        ..StreamInfo::from_path("note.txt")
    };
    let opts = Options::default();
    let input = "ordinary UTF-8 内容".as_bytes();
    COUNT.with(|count| count.set(Some(0)));
    let document = convert_with("PlainTextConverter", input, &info, &opts).unwrap();
    let count = COUNT.with(|count| count.replace(None).unwrap());
    assert_eq!(document.markdown.as_bytes(), input);
    eprintln!("five-byte allocations={count}");
    assert_eq!(count, 0);
}

#[test]
fn labels_keep_case_underscore_whitespace_and_non_ascii_behavior() {
    let opts = Options::default();
    for label in ["UTF-8", "UTF_8", " utf-8 ", "\u{3000}UTF_8\u{3000}"] {
        let info = StreamInfo {
            charset: Some(label.into()),
            ..StreamInfo::from_path("report.txt")
        };
        assert_eq!(
            convert_with("PlainTextConverter", "café".as_bytes(), &info, &opts)
                .unwrap()
                .markdown,
            "café"
        );
    }
    let info = StreamInfo {
        charset: Some("utf-８".into()),
        ..StreamInfo::from_path("report.txt")
    };
    assert!(convert_with("PlainTextConverter", b"abc", &info, &opts).is_err());
}
