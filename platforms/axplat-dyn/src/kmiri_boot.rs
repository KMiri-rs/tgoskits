//! KMiri v1 firmware. The archive belongs to the interpreter.
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use ax_memory_addr::VirtAddr;
pub use somehal::{InitramfsRange, InitramfsReclaim};

// KMiri v1 words 8..11. The command line is a pointer with provenance,
// while initrd is a physical address in firmware-reserved memory.
#[repr(C)]
struct BootPayload {
    cmdline: *const u8,
    cmdline_len: usize,
    initrd: usize,
    initrd_len: usize,
}

static RECORD: AtomicPtr<BootPayload> = AtomicPtr::new(core::ptr::null_mut());
static CLAIMED: AtomicBool = AtomicBool::new(false);

/// # Safety
/// The pointer must designate the permanent KMiri v1 boot record.
pub unsafe fn install_boot_record(record: *const u8) {
    assert!(
        RECORD
            .swap(
                unsafe { record.cast::<usize>().add(8).cast_mut().cast() },
                Ordering::Release
            )
            .is_null()
    );
}

fn record() -> Option<&'static BootPayload> {
    // SAFETY: published once, immutable for the lifetime of this kernel.
    unsafe { RECORD.load(Ordering::Acquire).as_ref() }
}

pub fn boot_stack_bounds(cpu: usize) -> (VirtAddr, usize) {
    assert!(cpu < 2);
    (VirtAddr::from(0x5100000 + cpu * 0x400000), 0x400000)
}

pub fn bootargs() -> Option<&'static str> {
    let payload = record()?;
    if payload.cmdline.is_null() {
        return None;
    }
    // SAFETY: v1 includes the immutable string's exact byte length.
    core::str::from_utf8(unsafe {
        core::slice::from_raw_parts(payload.cmdline, payload.cmdline_len)
    })
    .ok()
}

pub fn initramfs_range() -> Option<InitramfsRange> {
    let payload = record()?;
    let start = payload.initrd;
    if start == 0 {
        return None;
    }
    Some(InitramfsRange {
        start,
        end: start.checked_add(payload.initrd_len)?,
        reclaimable: false,
    })
}

#[derive(Debug)]
pub struct Initramfs(InitramfsRange);
impl Initramfs {
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the board identity-maps the reserved immutable boot blob.
        unsafe { core::slice::from_raw_parts(self.0.start as *const u8, self.0.end - self.0.start) }
    }
    pub fn finish(self) -> Option<InitramfsReclaim> {
        None
    }
}

pub fn take_initramfs_range() -> Option<Initramfs> {
    let range = initramfs_range()?;
    (!CLAIMED.swap(true, Ordering::AcqRel)).then_some(Initramfs(range))
}

pub fn boot_entropy() -> Option<[u8; 32]> {
    None
}
