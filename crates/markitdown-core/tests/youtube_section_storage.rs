use markitdown_core::{Options, StreamInfo, TranscriptHook, convert};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::Arc,
};

struct Measure;
thread_local! { static COUNT: Cell<Option<usize>> = const { Cell::new(None) }; }
#[global_allocator]
static ALLOC: Measure = Measure;
fn record(size: usize) {
    if size >= 4096 {
        let _ = COUNT.try_with(|n| {
            if let Some(value) = n.get() {
                n.set(Some(value + 1));
            }
        });
    }
}
unsafe impl GlobalAlloc for Measure {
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

#[test]
fn ordinary_transcript_does_not_copy_formatted_sections() {
    let transcript = "Notes 中文\n".repeat(512);
    let want = format!(
        "# YouTube\n\n## Résumé\n\n### Video Metadata\n- **Views:** 42\n\n### Description\nExample\n\n### Transcript\n{transcript}\n"
    );
    let opts = Options {
        youtube_transcript: Some(TranscriptHook(Arc::new(move |_| Some(transcript.clone())))),
        ..Default::default()
    };
    let info = StreamInfo {
        url: Some("https://youtu.be/example".into()),
        ..StreamInfo::from_path("watch.html")
    };
    let page = "<html><head><title>Résumé</title><meta itemprop='interactionCount' content='42'><meta name='description' content='Example'></head></html>";
    COUNT.set(Some(0));
    let got = convert(page.as_bytes(), &info, &opts).unwrap();
    let count = COUNT.replace(None).unwrap();
    assert_eq!(got, want);
    eprintln!("large allocation requests: {count}");
    assert!(count <= 2);
}
