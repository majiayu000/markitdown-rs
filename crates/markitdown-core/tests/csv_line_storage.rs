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

#[test]
fn plain_records_do_not_copy_cell_contents() {
    let value = "x".repeat(128);
    let raw = format!(
        "a,b,c,d\n{}",
        format!("{value},{value},{value},{value}\n").repeat(2048)
    );
    let expected = format!(
        "| a | b | c | d |\n| --- | --- | --- | --- |{}",
        format!("\n| {value} | {value} | {value} | {value} |").repeat(2048)
    );
    assert_eq!(csv(&raw), expected);
    BYTES.set(Some(0));
    let actual = csv(&raw);
    let bytes = BYTES.replace(None).unwrap();
    assert_eq!(actual, expected);
    eprintln!("plain records requested bytes: {bytes}");
    // Decoding, row descriptors and the growing Markdown buffer fit within
    // this budget. Repeatedly growing a String per cell does not.
    assert!(bytes < 5 * raw.len(), "{bytes}");
}

#[test]
fn quote_free_lines_inside_a_quoted_field_are_not_records() {
    for sep in ["\n", "\r", "\r\n"] {
        let raw = format!("a,b,c{sep},北,{sep}1,\"x{sep}a,b{sep}{sep}y\",2{sep} ,|,");
        assert_eq!(
            csv(&raw),
            "| a | b | c |\n| --- | --- | --- |\n|  | 北 |  |\n| 1 | x a,b  y | 2 |\n|   | \\| |  |"
        );
    }
}
