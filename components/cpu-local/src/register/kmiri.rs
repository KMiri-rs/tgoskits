//! Each CPU owns a permanent area and one current task binding.
use core::sync::atomic::AtomicUsize;

use super::*;
static AREA: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static CURRENT: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
pub(super) const CURRENT_MODEL: ArchitectureCurrentModel = ArchitectureCurrentModel {
    linux_current: CurrentContextSource::ArchitectureRegister,
    unikernel_tls: CurrentContextSource::RuntimeAnchor,
};
pub(super) struct Backend;
impl ArchitectureRegisterBackend for Backend {}
pub(super) fn validate_environment() -> Result<(), CpuLocalError> {
    Ok(())
}
pub(super) unsafe fn install_cpu_base(base: usize, boot: usize) {
    CURRENT[hart()].store(boot, Ordering::Release);
    AREA[hart()].store(base, Ordering::Release);
}
pub(super) unsafe fn read_cpu_base() -> Result<usize, CpuLocalError> {
    Ok(AREA[hart()].load(Ordering::Acquire))
}
pub(super) unsafe fn read_current_context(_base: usize) -> usize {
    CURRENT[hart()].load(Ordering::Acquire)
}
pub(super) unsafe fn write_current_context(value: usize) {
    CURRENT[hart()].store(value, Ordering::Release)
}

fn hart() -> usize {
    unsafe extern "Rust" {
        fn kern_miri_current_cpu() -> usize;
    }
    unsafe { kern_miri_current_cpu() }
}
