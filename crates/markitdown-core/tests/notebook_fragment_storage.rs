use markitdown_core::{Options, StreamInfo, convert_with};
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Measure;
#[global_allocator]
static ALLOC: Measure = Measure;
thread_local! { static BYTES: Cell<Option<usize>> = const { Cell::new(None) }; }
fn add(size: usize) {
    let _ = BYTES.try_with(|slot| {
        if let Some(n) = slot.get() {
            slot.set(Some(n + size));
        }
    });
}
unsafe impl GlobalAlloc for Measure {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        add(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        add(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[test]
fn fragmented_notebook_avoids_double_content_buffer() {
    let lines = 4096;
    let line = "result = 'ordinary sample'\n";
    let raw = serde_json::to_vec(&json!({"nbformat":4,"nbformat_minor":4,
        "cells":[{"cell_type":"code","source":vec![line;lines]}]}))
    .unwrap();
    let expected = format!("```python\n{}\n```", line.repeat(lines));
    BYTES.with(|s| s.set(Some(0)));
    let actual = convert_with(
        "IpynbConverter",
        &raw,
        &StreamInfo::from_path("report.ipynb"),
        &Options::default(),
    )
    .unwrap();
    let bytes = BYTES.with(|s| s.replace(None).unwrap());
    assert_eq!(actual.markdown, expected);
    eprintln!("requested bytes: {bytes}");
    assert!(bytes < 1_250_000, "{bytes}");
}

#[test]
fn skipped_cell_sources_remain_validated() {
    let make = |source| {
        serde_json::to_vec(&json!({"nbformat":4,"nbformat_minor":4,
        "cells":[{"cell_type":"custom","source":source},{"cell_type":"markdown","source":["# Title\n","Text"]}]})).unwrap()
    };
    let cv = |raw: &[u8]| {
        convert_with(
            "IpynbConverter",
            raw,
            &StreamInfo::from_path("report.ipynb"),
            &Options::default(),
        )
    };
    assert_eq!(
        cv(&make(json!(["unused", "fragments"]))).unwrap().markdown,
        "# Title\nText"
    );
    assert!(cv(&make(json!(["unused", 4]))).is_err());
}
