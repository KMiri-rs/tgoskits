//! Interrupt control on the abstract machine.
unsafe extern "Rust" {
    fn kern_miri_irq_enable();
    fn kern_miri_irq_disable();
    fn kern_miri_irq_is_enabled() -> bool;
    fn kern_miri_wait_for_interrupt(enable: bool);
    fn kern_miri_cpu_stop() -> !;
}
/// Unmask local interrupts.
pub fn enable_irqs() {
    unsafe { kern_miri_irq_enable() }
}
/// Mask local interrupts.
pub fn disable_irqs() {
    unsafe { kern_miri_irq_disable() }
}
/// Return the local interrupt state.
pub fn irqs_enabled() -> bool {
    unsafe { kern_miri_irq_is_enabled() }
}
/// Sleep with interrupts enabled.
pub fn wait_for_irqs() {
    assert!(irqs_enabled());
    unsafe { kern_miri_wait_for_interrupt(false) }
}
/// Atomically enable delivery and wait.
pub fn wait_for_irqs_disabled() {
    assert!(!irqs_enabled());
    unsafe { kern_miri_wait_for_interrupt(true) };
    enable_irqs()
}
/// Stop this CPU permanently.
pub fn halt() {
    unsafe { kern_miri_cpu_stop() }
}
