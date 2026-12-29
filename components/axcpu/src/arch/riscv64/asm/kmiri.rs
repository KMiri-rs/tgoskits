//! Per-hart Sv39 software root. KMiri owns kernel allocations directly,
//! so there is no hardware translation cache or ASID namespace.
use core::sync::atomic::{AtomicUsize, Ordering};

use ax_memory_addr::{PhysAddr, VirtAddr};

#[repr(align(4096))]
struct BootRoot([usize; 512]);
static EMPTY: BootRoot = BootRoot([0; 512]);
static ROOT: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// Only the untagged address space is available.
pub fn address_space_tag_capacity() -> u32 {
    1
}
/// Returns the current hart root, initially an empty Sv39 table.
pub fn read_user_page_table() -> PhysAddr {
    match ROOT[hart()].load(Ordering::Acquire) {
        0 => PhysAddr::from(EMPTY.0.as_ptr().expose_provenance()),
        addr => PhysAddr::from(addr),
    }
}
/// Updates the software page walker.
/// # Safety
/// The caller must keep this root live while installed.
pub unsafe fn write_user_page_table(root: PhysAddr) {
    assert!(root.as_usize().is_multiple_of(4096));
    ROOT[hart()].store(root.as_usize(), Ordering::Release);
}
#[cfg(feature = "uspace")]
/// Installs an untagged process root.
/// # Safety
/// The caller owns the hart and the address space lifetime.
pub unsafe fn install_user_address_space(space: crate::mmu::HardwareAddressSpace) {
    assert_eq!(space.hardware_tag(), 0);
    unsafe { write_user_page_table(space.root()) }
}
/// MIR execution does not cache native instructions.
pub fn flush_icache_all() {}
/// Software translations are never cached.
pub fn flush_tlb(_: Option<VirtAddr>) {}

fn hart() -> usize {
    unsafe extern "Rust" {
        fn kern_miri_current_cpu() -> usize;
    }
    unsafe { kern_miri_current_cpu() }
}
