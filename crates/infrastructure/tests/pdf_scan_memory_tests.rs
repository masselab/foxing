mod synthetic_pdf;

use infrastructure::extractors::pdf_extractor::{scan_pdf_metadata, PDF_SCAN_BUFFER_BYTES};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use synthetic_pdf::{Part, SyntheticPdf};

struct PeakTrackingAllocator;

static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for PeakTrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            let live = LIVE_BYTES.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK_BYTES.fetch_max(live, Ordering::SeqCst);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::SeqCst);
    }
}

#[global_allocator]
static ALLOCATOR: PeakTrackingAllocator = PeakTrackingAllocator;

const SCANNED_BYTES: u64 = 96 * 1024 * 1024;
const HEAP_CEILING_BYTES: usize = PDF_SCAN_BUFFER_BYTES + 2 * 1024 * 1024;

#[test]
fn scanning_a_large_pdf_keeps_heap_growth_under_a_fixed_ceiling() {
    let mut source = SyntheticPdf::new(vec![
        Part::Bytes(b"%PDF-1.7\n".to_vec()),
        Part::Filler(SCANNED_BYTES),
        Part::Bytes(b"\n9 0 obj\n<< /Title (Tail Title) /Author (Tail Author) /Subject (Tail Subject) >>\nendobj\n%%EOF\n".to_vec()),
    ]);
    let expected_len = source.total_len();

    let baseline = LIVE_BYTES.load(Ordering::SeqCst);
    PEAK_BYTES.store(baseline, Ordering::SeqCst);
    let metadata = scan_pdf_metadata(&mut source).expect("scan synthetic pdf");
    let heap_growth = PEAK_BYTES.load(Ordering::SeqCst) - baseline;

    assert_eq!(metadata.info.title.as_deref(), Some("Tail Title"));
    assert_eq!(metadata.info.author.as_deref(), Some("Tail Author"));
    assert_eq!(metadata.info.description.as_deref(), Some("Tail Subject"));
    assert_eq!(source.bytes_served, expected_len);
    assert!(source.largest_read_request <= PDF_SCAN_BUFFER_BYTES);
    assert!(
        heap_growth <= HEAP_CEILING_BYTES,
        "scan peaked at {heap_growth} heap bytes for a {expected_len}-byte PDF"
    );
}
