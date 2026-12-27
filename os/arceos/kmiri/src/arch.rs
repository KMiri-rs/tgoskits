use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

use ax_plat::{impl_plat_interface, mem::*, power::PowerIf};

unsafe extern "Rust" {
    fn kern_miri_power_off(code: u32) -> !;
    fn kern_miri_register_irq_entry(entry: fn(u32, u32));
    fn kern_miri_timer_set(deadline: u64);
    fn kern_miri_time_now() -> u64;
}

static TX: AtomicPtr<u8> = AtomicPtr::new(core::ptr::null_mut());
static TICKS: AtomicUsize = AtomicUsize::new(0);
pub static PASSED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
struct Board;
struct Output;

// Identity mapping of the fixed [[pool]] in kmiri.toml.
static REGIONS: [PhysMemRegion; 1] = [PhysMemRegion::new_ram(0x2000000, 0x2000000, "KMiri")];

pub unsafe fn boot(record: *const u8) {
    let words = record.cast::<usize>();
    // SAFETY: boot information v1 holds a permanent console pointer at word 12.
    unsafe {
        assert_eq!(words.read(), 1);
        ax_hal::platform::install_boot_record(record);
        TX.store(words.add(12).cast::<*mut u8>().read(), Ordering::Release);
        assert_eq!(*words.add(2), 1);
        assert_eq!(*words.add(7), 0, "no MMIO devices on this board");
        let region = ax_percpu::PerCpuRegion::new(
            core::ptr::NonNull::new(0x5000000 as *mut u8).unwrap(),
            0x100000,
            core::num::NonZeroU32::new(1).unwrap(),
        );
        let layout = ax_percpu::initialize_layout(region).unwrap();
        let area = layout
            .area(ax_percpu::CpuIndex::try_from(0).unwrap())
            .unwrap();
        cpu_local::install_cpu_area(area.cpu_area().unwrap()).unwrap();
        kern_miri_register_irq_entry(interrupt);
    }
}

pub fn shutdown(code: u32) -> ! {
    unsafe { kern_miri_power_off(code) }
}

#[impl_plat_interface]
impl PowerIf for Board {
    #[cfg(feature = "smp")]
    fn cpu_boot(_cpu: usize) {
        unreachable!("single CPU")
    }
    fn system_off() -> ! {
        // Both the runtime panic path and normal termination power off.
        shutdown(u32::from(!PASSED.load(Ordering::Acquire)))
    }
    fn system_reset() -> ! {
        unimplemented!("board reset")
    }
    fn cpu_num() -> usize {
        1
    }
}
#[impl_plat_interface]
impl MemIf for Board {
    fn phys_memory_regions() -> &'static [PhysMemRegion] {
        &REGIONS
    }
    fn phys_to_virt(addr: PhysAddr) -> VirtAddr {
        addr.as_usize().into()
    }
    fn virt_to_phys(addr: VirtAddr) -> PhysAddr {
        addr.as_usize().into()
    }
    fn cpu_shared_memory_model() -> CpuSharedMemoryModel {
        CpuSharedMemoryModel::Coherent
    }
    fn stage_one_tlb_domain() -> StageOneTlbDomain {
        StageOneTlbDomain::Unavailable
    }
    fn prepare_iomap(
        _addr: PhysAddr,
        _size: usize,
        _attrs: IomapAttrs,
    ) -> Result<IomapDecision, IomapError> {
        Err(IomapError::Unsupported)
    }
    fn virtual_address_space() -> Result<VirtualAddressSpaceLayout, VirtualAddressSpaceError> {
        VirtualAddressSpaceLayout::try_new(
            VirtAddrRange::try_from(0..0x40_0000_0000).unwrap(),
            VirtAddrRange::try_from(0xffff_ffc0_0000_0000..0xffff_ffc0_4000_0000).unwrap(),
        )
    }
    fn user_aspace_needs_kernel_mappings() -> bool {
        false
    }
    fn dcache_range(_op: DCacheOp, _addr: VirtAddr, _size: usize) {
        unimplemented!("no DMA")
    }
}

use ax_plat::{
    irq::*,
    time::{self, SchedulerClockStability, TimeIf},
};

#[impl_plat_interface]
impl TimeIf for Board {
    fn current_ticks() -> u64 {
        unsafe { kern_miri_time_now() }
    }
    fn ticks_to_nanos(ticks: u64) -> u64 {
        ticks
    }
    fn nanos_to_ticks(nanos: u64) -> u64 {
        nanos
    }
    fn scheduler_clock_raw_nanos() -> u64 {
        Self::current_ticks()
    }
    fn scheduler_clock_stability() -> SchedulerClockStability {
        SchedulerClockStability::Stable
    }
    fn epochoffset_nanos() -> u64 {
        0
    }
    fn irq_num() -> IrqId {
        IrqId::new(CPU_LOCAL_IRQ_DOMAIN, HwIrq(0))
    }
    fn set_oneshot_timer(deadline_ns: u64) {
        let next = deadline_ns.max(Self::current_ticks().saturating_add(1));
        unsafe { kern_miri_timer_set(next) }
    }
    fn oneshot_timer_requires_irq_quiesce() -> bool {
        true
    }
    fn resume_oneshot_timer(deadline_ns: u64) {
        Self::set_oneshot_timer(deadline_ns)
    }
    fn cancel_oneshot_timer() {
        unsafe { kern_miri_timer_set(u64::MAX) }
    }
}

use ax_plat::{console::*, cpu::CpuTopologyIf, init::InitIf, platform::PlatformInfoIf};
#[impl_plat_interface]
impl InitIf for Board {
    #[cfg(feature = "smp")]
    fn init_early_secondary(_cpu: usize) {
        unreachable!("single CPU")
    }
    #[cfg(feature = "smp")]
    fn init_later_secondary(_cpu: usize) {
        unreachable!("single CPU")
    }
    fn init_early(cpu_id: usize, _arg: usize) {
        // SAFETY: bound CPU, no IRQ or task yet.
        unsafe { time::init_scheduler_clock(cpu_id) }.unwrap();
    }
    fn init_later(cpu_id: usize, _arg: usize) {
        assert_eq!(cpu_id, 0);
        rdrive::init(rdrive::Platform::Static).unwrap()
    }
}
#[impl_plat_interface]
impl PlatformInfoIf for Board {
    fn platform_name() -> &'static str {
        "kmiri"
    }
}
#[impl_plat_interface]
impl CpuTopologyIf for Board {
    fn resolve_cpu_index(id: usize) -> Option<usize> {
        (id == 0).then_some(0)
    }
    fn cpu_capacity(id: usize) -> Option<u16> {
        (id == 0).then_some(1024)
    }
}
#[impl_plat_interface]
impl ConsoleIf for Output {
    fn write_bytes(bytes: &[u8]) {
        let tx = TX.load(Ordering::Acquire);
        for b in bytes {
            unsafe { tx.write_volatile(*b) }
        }
    }
    fn read_bytes(_buf: &mut [u8]) -> usize {
        0
    }
    fn device_id() -> ConsoleDeviceIdResult {
        Err(ConsoleDeviceIdError::NotSpecified)
    }
    fn early_serial_address() -> Option<SerialAddress> {
        None
    }
    fn begin_runtime_handoff() -> ConsoleHandoffResult {
        Err(ConsoleHandoffError::InvalidState)
    }
    fn commit_runtime_handoff() -> ConsoleHandoffResult {
        Err(ConsoleHandoffError::InvalidState)
    }
    fn rollback_runtime_handoff() -> ConsoleHandoffResult {
        Err(ConsoleHandoffError::InvalidState)
    }
    fn fail_runtime_handoff_closed() {
        unreachable!("no serial handoff")
    }
    fn irq_num() -> Option<IrqId> {
        None
    }
    fn set_input_irq_enabled(enabled: bool) {
        assert!(!enabled)
    }
    fn handle_irq() -> ConsoleIrqEvent {
        unreachable!("output only")
    }
}

static ENABLED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
fn interrupt(kind: u32, _line: u32) {
    assert_eq!(kind, 0);
    assert!(ENABLED.load(Ordering::Acquire));
    TICKS.fetch_add(1, Ordering::Relaxed);
    assert!(ax_cpu::trap::dispatch_irq(
        0,
        ax_cpu::trap::TrapOrigin::Kernel,
        None
    ));
}
#[impl_plat_interface]
impl IrqIf for Board {
    #[cfg(feature = "smp")]
    fn init_secondary_boot_irqs(_cpu: usize) -> Result<(), IrqError> {
        Err(IrqError::InvalidCpu)
    }
    fn prepare(vector: TrapVector) {
        assert_eq!(vector.0, 0)
    }
    fn init_boot_irqs(cpu_id: usize) -> Result<(), IrqError> {
        if cpu_id != 0 {
            return Err(IrqError::InvalidCpu);
        }
        time::cancel_oneshot_timer();
        Ok(())
    }
    fn set_enable(irq: IrqId, enabled: bool) -> Result<(), IrqError> {
        if irq == Self::ipi_irq() {
            return Ok(());
        }
        if irq != time::irq_num() {
            return Err(IrqError::InvalidIrq);
        }
        ENABLED.store(enabled, Ordering::Release);
        if !enabled {
            time::cancel_oneshot_timer()
        }
        Ok(())
    }
    fn set_trigger(_irq: IrqId, _trigger: IrqTrigger) -> Result<(), IrqError> {
        Err(IrqError::InvalidIrq)
    }
    fn set_affinity(_irq: IrqId, _affinity: IrqAffinity) -> Result<(), IrqError> {
        Err(IrqError::InvalidIrq)
    }
    fn handle(vector: TrapVector, origin: IrqOrigin) -> Option<IrqId> {
        assert_eq!(vector.0, 0);
        let irq = time::irq_num();
        dispatch_irq(irq, origin);
        Some(irq)
    }
    fn send_ipi(_irq: IrqId, _target: IpiTarget) -> Result<(), IrqError> {
        Err(IrqError::InvalidCpu)
    }
    fn ipi_irq() -> IrqId {
        IrqId::new(CPU_LOCAL_IRQ_DOMAIN, HwIrq(1))
    }
    fn resolve_source(_source: IrqSource) -> Result<IrqId, IrqError> {
        Err(IrqError::InvalidIrq)
    }
    fn resolve_percpu(line: HwIrq) -> Result<IrqId, IrqError> {
        if line.0 == 0 {
            Ok(time::irq_num())
        } else {
            Err(IrqError::InvalidIrq)
        }
    }
}

pub fn enter_runtime() -> ! {
    fn start(cpu: usize) {
        ax_runtime::rust_main(cpu, 0)
    }
    // SAFETY: BootStack is permanently reserved outside the heap and CPU area.
    let (base, size) = ax_hal::platform::boot_stack_bounds(0);
    unsafe { ax_cpu::context::TaskContext::boot(start, base.as_usize() + size, size) }
}
pub fn ticks() -> usize {
    TICKS.load(Ordering::Relaxed)
}
