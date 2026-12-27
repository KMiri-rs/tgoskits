#![no_std]
#![no_main]

extern crate alloc;
use core::sync::atomic::{AtomicBool, Ordering};

use ax_log::info;

mod arch;

static PASSED: AtomicBool = AtomicBool::new(false);
static CONSTRUCTED: AtomicBool = AtomicBool::new(false);
#[ax_ctor_bare::register_ctor]
fn kmiri_constructor() {
    assert!(!CONSTRUCTED.swap(true, Ordering::AcqRel));
}

#[unsafe(no_mangle)]
fn miri_start(argc: isize, argv: *const *const u8) -> isize {
    // SAFETY: KMiri provides permanent boot information after argv.
    unsafe { arch::boot(*argv.add(argc as usize + 1)) };
    arch::enter_runtime()
}

#[unsafe(no_mangle)]
extern "C" fn main() {
    assert!(CONSTRUCTED.load(Ordering::Acquire));
    assert!(ax_hal::percpu::this_cpu_is_bsp());
    info!("ArceOS KMiri: application entered");
    #[cfg(feature = "suite")]
    arceos_test_suit::run();
    #[cfg(not(feature = "suite"))]
    smoke_test();

    info!("ArceOS KMiri: application passed");
    PASSED.store(true, Ordering::Release);
}

#[cfg(not(feature = "suite"))]
fn smoke_test() {
    check_heap();
    let worker = ax_runtime::task::thread::ThreadBuilder::new("kmiri-worker".into())
        .spawn(|| {
            info!("ArceOS KMiri: worker running");
            let before = ax_hal::time::monotonic_time_nanos();
            let ticks = arch::ticks();
            ax_runtime::task::thread::current::sleep(core::time::Duration::from_millis(2));
            assert!(ax_hal::time::monotonic_time_nanos() - before >= 2_000_000);
            assert!(arch::ticks() > ticks);
            info!("ArceOS KMiri: worker woke");
        })
        .unwrap();
    assert_eq!(worker.join().unwrap(), 0);
}

#[cfg(not(feature = "suite"))]
fn check_heap() {
    let heap = ax_alloc::global_allocator();
    let before = heap.usages().get(ax_alloc::UsageKind::RustHeap);
    let data = alloc::vec![42u8; 128];
    assert_eq!(data[127], 42);
    assert_eq!(
        heap.usages().get(ax_alloc::UsageKind::RustHeap),
        before + 128
    );
    #[cfg(feature = "check-uaf")]
    let stale = data.as_ptr();
    drop(data);
    #[cfg(feature = "check-uaf")]
    unsafe {
        core::ptr::read_volatile(stale);
    }
    assert_eq!(heap.usages().get(ax_alloc::UsageKind::RustHeap), before);
    // Grow another slab allocation into a multi-page allocation.
    let mut pages = alloc::vec![42u8; 128];
    pages.resize(16384, 7);
    assert_eq!(pages[127], 42);
    assert_eq!(pages[16383], 7);
    drop(pages);
    assert_eq!(heap.usages().get(ax_alloc::UsageKind::RustHeap), before);
}
