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
