//! The boot CPU owns a permanent area and one current task binding.
use core::sync::atomic::AtomicUsize;

use super::*;
static AREA: AtomicUsize = AtomicUsize::new(0);
static CURRENT: AtomicUsize = AtomicUsize::new(0);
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
    CURRENT.store(boot, Ordering::Release);
    AREA.store(base, Ordering::Release);
}
pub(super) unsafe fn read_cpu_base() -> Result<usize, CpuLocalError> {
    Ok(AREA.load(Ordering::Acquire))
}
pub(super) unsafe fn read_current_context(_base: usize) -> usize {
    CURRENT.load(Ordering::Acquire)
}
pub(super) unsafe fn write_current_context(value: usize) {
    CURRENT.store(value, Ordering::Release)
}
