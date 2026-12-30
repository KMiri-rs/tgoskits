//! Translate KMiri's register-independent user ABI at the SRET boundary.
use page_table_generic::PageTableEntry;

use super::{PageFaultFlags, ReturnReason, UserContext};
use crate::{
    arch::current::paging::{DescriptorFlags as Flags, Pte},
    context::TaskContext,
};

unsafe extern "Rust" {
    fn kern_miri_user_step(ctx: usize, position: *mut [usize; 7], entry: *mut [usize; 8]);
}

// With no native TLB the live Sv39 tree is authoritative. Entry runs with
// IRQs masked on the only hart, while the process owns the installed root.
fn translate(addr: usize, write: bool) -> Option<usize> {
    if addr >= 1 << 38 {
        return None;
    }
    let mut table = crate::asm::read_user_page_table().as_usize();
    for shift in [30, 21, 12] {
        let index = (addr >> shift) & 511;
        // SAFETY: each root/directory points into identity-mapped page storage.
        let pte = unsafe { (table as *const Pte).add(index).read() };
        if !pte.present() {
            return None;
        }
        let flags = pte.flags();
        if flags.intersects(Flags::R | Flags::W | Flags::X) {
            let need = if write { Flags::R | Flags::W } else { Flags::R };
            let mask = (1 << shift) - 1;
            let base = pte.paddr(false).as_usize();
            return (flags.contains(Flags::U | need) && base & mask == 0)
                .then_some(base | (addr & mask));
        }
        table = pte.paddr(true).as_usize();
    }
    None
}

impl UserContext {
    pub(super) fn kmiri_enter(&mut self) -> ReturnReason {
        let r = &mut self.0.regs;
        let mut pos = [self.0.sepc, r.sp, r.tp, r.a0, r.a1, r.a2, r.a3];
        let mut entry = [0; 8];
        loop {
            // SAFETY: both word arrays match the KMiri user ABI and remain
            // live for the call, including any intervening timer event.
            unsafe { kern_miri_user_step(TaskContext::current_id(), &mut pos, &mut entry) };
            self.0.sepc = pos[0];
            self.0.regs.sp = pos[1];
            let [kind, a, b, c, d, e, f, g] = entry;
            match kind {
                0 => {
                    let r = &mut self.0.regs;
                    [r.a7, r.a0, r.a1, r.a2, r.a3, r.a4, r.a5] = [a, b, c, d, e, f, g];
                    return ReturnReason::Syscall;
                }
                2 => {
                    assert_eq!(a, 0, "only the timer is wired");
                    crate::trap::dispatch_irq(
                        0,
                        crate::trap::TrapOrigin::User,
                        Some(self.0.interrupted_context()),
                    );
                    return ReturnReason::Interrupt;
                }
                1 | 3 => {
                    let write = if kind == 1 { b != 0 } else { c != 0 };
                    if kind == 3
                        && let Some(pa) = translate(a, write)
                    {
                        assert_eq!(
                            pa, a,
                            "KMiri direct user accesses require an identity mapping"
                        );
                        assert!(b <= 4096 - (a & 4095));
                        entry[4] = 1;
                        continue;
                    }
                    let access = if write {
                        PageFaultFlags::WRITE
                    } else {
                        PageFaultFlags::READ
                    };
                    return ReturnReason::PageFault(va!(a), PageFaultFlags::USER | access);
                }
                _ => panic!("unsupported KMiri user event {kind}"),
            }
        }
    }
}

use core::sync::atomic::{AtomicU32, Ordering};

use crate::{
    interrupt,
    user_access::{UserAccessError, UserAtomicError, UserAtomicU32Op},
};

// Keep the single hart on the same root through the walk and the access.
// A missing or disallowed mapping is a nofault miss, never a demand fault.
fn with_word(addr: usize, write: bool, access: impl FnOnce(*mut u32) -> u32) -> Option<u32> {
    if !addr.is_multiple_of(4) {
        return None;
    }
    let enabled = interrupt::irqs_enabled();
    interrupt::disable_irqs();
    let result =
        translate(addr, write).map(|pa| access(core::ptr::with_exposed_provenance_mut(pa)));
    if enabled {
        interrupt::enable_irqs();
    }
    result
}

/// Reads a user word without resolving page faults.
///
/// # Safety
/// The current task must own the active user mapping for the access.
pub unsafe fn user_read_u32(address: *const u32) -> Result<u32, UserAccessError> {
    // SAFETY: like LW, this aligned read only requires readable storage.
    // The single hart cannot switch mappings with interrupts masked. A
    // shared zero page may be immutable, so even &AtomicU32 is too strong.
    with_word(address.addr(), false, |ptr| unsafe { ptr.read() }).ok_or(UserAccessError::Fault)
}

/// Emulates a RISC-V acquire-release word AMO on the translated frame.
///
/// # Safety
/// The current task must own the active user mapping for the access.
pub unsafe fn user_atomic_u32(
    address: *mut u32,
    operation: UserAtomicU32Op,
    argument: u32,
) -> Result<u32, UserAtomicError> {
    // SAFETY: the caller supplies the current user address space.
    unsafe {
        with_word(address.addr(), true, |ptr| {
            let word = AtomicU32::from_ptr(ptr);
            match operation {
                UserAtomicU32Op::Set => word.swap(argument, Ordering::AcqRel),
                UserAtomicU32Op::Add => word.fetch_add(argument, Ordering::AcqRel),
                UserAtomicU32Op::Or => word.fetch_or(argument, Ordering::AcqRel),
                UserAtomicU32Op::AndNot => word.fetch_and(!argument, Ordering::AcqRel),
                UserAtomicU32Op::Xor => word.fetch_xor(argument, Ordering::AcqRel),
            }
        })
    }
    .ok_or(UserAtomicError::Fault)
}

/// Returns the observed word. A failed comparison needs only read permission.
///
/// # Safety
/// The current task must own the active user mapping for the access.
pub unsafe fn user_cmpxchg_u32(
    address: *mut u32,
    expected: u32,
    replacement: u32,
) -> Result<u32, UserAtomicError> {
    // LR precedes the conditional store, even on a read-only mapping.
    // SAFETY: the caller supplies the current user address space.
    let observed = unsafe { user_read_u32(address) }.map_err(|_| UserAtomicError::Fault)?;
    if observed != expected {
        return Ok(observed);
    }
    // SAFETY: recheck the translation and value after the IRQ window.
    unsafe {
        with_word(address.addr(), true, |ptr| {
            AtomicU32::from_ptr(ptr)
                .compare_exchange(expected, replacement, Ordering::AcqRel, Ordering::Acquire)
                .unwrap_or_else(|current| current)
        })
    }
    .ok_or(UserAtomicError::Fault)
}

/// Copies into a kernel buffer, returning the uncopied byte count.
///
/// # Safety
/// The caller must validate the user range and supply a writable kernel
/// buffer of at least `size` bytes disjoint from the source.
pub unsafe fn copy_from_user(dst: *mut u8, src: *const u8, size: usize) -> usize {
    copy_pages(src.addr(), size, false, |offset, pa, len| {
        // SAFETY: the translated page is readable and the caller owns dst.
        unsafe {
            core::ptr::copy_nonoverlapping(
                core::ptr::with_exposed_provenance(pa),
                dst.add(offset),
                len,
            )
        }
    })
}

/// Copies from a kernel buffer, returning the uncopied byte count.
///
/// # Safety
/// The caller must validate the user range and supply a readable kernel
/// buffer of at least `size` bytes disjoint from the destination.
pub unsafe fn copy_to_user(dst: *mut u8, src: *const u8, size: usize) -> usize {
    copy_pages(dst.addr(), size, true, |offset, pa, len| {
        // SAFETY: the translated page is writable and the caller owns src.
        unsafe {
            core::ptr::copy_nonoverlapping(
                src.add(offset),
                core::ptr::with_exposed_provenance_mut(pa),
                len,
            )
        }
    })
}

fn copy_pages(
    start: usize,
    size: usize,
    write: bool,
    mut copy: impl FnMut(usize, usize, usize),
) -> usize {
    let mut offset = 0;
    while offset < size {
        let Some(addr) = start.checked_add(offset) else {
            break;
        };
        let len = (size - offset).min(4096 - (addr & 4095));
        let enabled = interrupt::irqs_enabled();
        interrupt::disable_irqs();
        // No other task on this hart can change the mapping between the
        // walk and the copy. A fault handler may sleep, so walk again after it.
        let handled = if let Some(pa) = translate(addr, write) {
            copy(offset, pa, len);
            offset += len;
            true
        } else {
            let flags = if write {
                PageFaultFlags::WRITE
            } else {
                PageFaultFlags::READ
            };
            crate::trap::call_page_fault_handler_with_parent_irqs(va!(addr), flags, enabled)
        };
        if enabled {
            interrupt::enable_irqs();
        }
        if !handled {
            break;
        }
    }
    size - offset
}
