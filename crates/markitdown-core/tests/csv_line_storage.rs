use markitdown_core::{Options, StreamInfo, convert};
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
fn csv(input: &str) -> String {
    convert(
        input.as_bytes(),
        &StreamInfo::from_path("report.csv"),
        &Options::default(),
    )
    .unwrap()
}
#[test]
fn csv_physical_lines_need_no_separate_pointer_list() {
    let raw = format!("name,note\n北,\"{}final\"\r\n", "note\r\n".repeat(65536));
    let expected = format!(
        "| name | note |\n| --- | --- |\n| 北 | {}final |",
        "note ".repeat(65536)
    );
    assert_eq!(csv(&raw), expected);
    BYTES.with(|slot| slot.set(Some(0)));
    let actual = csv(&raw);
    let bytes = BYTES.with(|slot| slot.replace(None).unwrap());
    assert_eq!(actual, expected);
    eprintln!("requested bytes: {bytes}");
    assert!(bytes < 5_000_000, "{bytes}");
}

#[test]
fn physical_line_boundaries_keep_csv_record_semantics() {
    for sep in ["\r", "\n", "\r\n"] {
        let raw = format!("h1,h2{sep}{sep}a,\"北{sep}南\"{sep}{sep}z,w");
        assert_eq!(
            csv(&raw),
            "| h1 | h2 |\n| --- | --- |\n| a | 北 南 |\n|  |  |\n| z | w |"
        );
    }
}
