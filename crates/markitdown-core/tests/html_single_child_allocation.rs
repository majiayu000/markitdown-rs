use markitdown_core::{Options, StreamInfo, convert};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

struct Probe;
thread_local! {
    static TRAFFIC: Cell<Option<usize>> = const { Cell::new(None) };
}
fn count(bytes: usize) {
    let _ = TRAFFIC.try_with(|n| {
        if let Some(old) = n.get() {
            n.set(Some(old + bytes));
        }
    });
}
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOC: Probe = Probe;

#[test]
fn single_child_wrappers_do_not_reallocate_the_full_text_at_each_level() {
    let payload = "café ☕ ".repeat(8192).trim_end().to_owned();
    let wrap = |depth: usize| {
        format!(
            "{}{}{}",
            "<span>".repeat(depth),
            payload,
            "</span>".repeat(depth)
        )
    };
    let run = |html: String| {
        let info = StreamInfo::from_path("note.html");
        let opts = Options::default();
        TRAFFIC.set(Some(0));
        let result = convert(html.as_bytes(), &info, &opts);
        let bytes = TRAFFIC.replace(None).unwrap();
        assert_eq!(result.unwrap(), payload);
        bytes
    };
    let shallow = run(wrap(1));
    let deep = run(wrap(16));
    assert!(
        deep < shallow + payload.len() * 4,
        "shallow={shallow}, deep={deep}"
    );
}
