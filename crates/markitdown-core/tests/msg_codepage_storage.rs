use markitdown_core::{Options, StreamInfo, convert_document};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Cursor, Write};

struct Counting;
thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}
#[global_allocator]
static ALLOC: Counting = Counting;

fn record(size: usize) {
    if size == 2048 {
        COUNT.with(|count| {
            if let Some(n) = count.get() {
                count.set(Some(n + 1));
            }
        });
    }
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn make_message(include_encodings: bool, unique: bool) -> Vec<u8> {
    let mut props = vec![0; 32];
    let mut push = |id: u32, ty: u32, value: u32| {
        props.extend_from_slice(&((id << 16) | ty).to_le_bytes());
        props.extend_from_slice(&0u32.to_le_bytes());
        props.extend_from_slice(&value.to_le_bytes());
        props.extend_from_slice(&0u32.to_le_bytes());
    };
    for i in 0..256 {
        push(if unique { 0x6000 + i } else { 0x6000 }, 3, i);
    }
    if include_encodings {
        push(0x3ffd, 3, 65001);
        push(0x3fde, 3, 1252);
        push(0x3ffd, 3, 1252);
        push(0x3fde, 3, 65001);
        // Non-PT_LONG properties with the same ID must be ignored.
        push(0x3ffd, 0x1f, 65001);
        push(0x3fde, 0x1f, 1252);
    }
    let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    for (name, data) in [
        ("/__properties_version1.0", props.as_slice()),
        ("/__substg1.0_0037001E", b"R\xe9sum\xe9\0".as_slice()),
        ("/__substg1.0_1000001E", "Notes 中文\0".as_bytes()),
    ] {
        compound
            .create_stream(name)
            .unwrap()
            .write_all(data)
            .unwrap();
    }
    compound.into_inner().into_inner()
}

fn convert(bytes: &[u8]) -> markitdown_core::Document {
    convert_document(
        bytes,
        &StreamInfo::from_path("sample.msg"),
        &Options::default(),
    )
    .unwrap()
}

#[test]
fn ignore_unused_long_properties_without_allocating_a_property_table() {
    let distinct = make_message(true, true);
    let repeated = make_message(true, false);
    let _ = convert(&distinct);
    let measure = |bytes: &[u8]| {
        COUNT.with(|c| c.set(Some(0)));
        let doc = convert(bytes);
        let count = COUNT.with(|c| c.replace(None).unwrap());
        (doc, count)
    };
    let (expected, repeated_count) = measure(&repeated);
    let (actual, distinct_count) = measure(&distinct);
    assert_eq!(actual, expected);
    assert_eq!(actual.title.as_deref(), Some("Résumé"));
    assert_eq!(
        actual.markdown,
        "# Email Message\n\n**Subject:** Résumé\n\n## Content\n\nNotes 中文"
    );
    println!("2048-byte allocations: distinct={distinct_count}, repeated={repeated_count}");
    assert_eq!(distinct_count, repeated_count);
    let missing = convert(&make_message(false, true));
    assert!(missing.markdown.contains("Notes 中文"));
}
