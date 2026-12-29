//! One interpreter context per live kernel stack.
use core::sync::atomic::{AtomicUsize, Ordering};

use super::{KernelTlsBase, TaskAnchor};
use crate::TaskLocalState;
static CURRENT: [AtomicUsize; 2] = [const { AtomicUsize::new(usize::MAX) }; 2];
static BOOT: [AtomicUsize; 2] = [const { AtomicUsize::new(usize::MAX) }; 2];

unsafe extern "Rust" {
    fn kern_miri_context_create(f: fn(usize), arg: usize, end: usize, size: usize) -> usize;
    fn kern_miri_context_switch(id: usize);
}

/// Saved task identity; the interpreter retains the execution frames.
#[derive(Debug, Default)]
pub struct TaskContext {
    /// User FP state stored by the runtime across interpreter contexts.
    #[cfg(feature = "fp-simd")]
    pub fp_state: crate::registers::FpState,
    id: usize,
    local: TaskLocalState,
}
impl TaskContext {
    #[cfg(feature = "uspace")]
    pub(crate) fn current_id() -> usize {
        CURRENT[hart()].load(Ordering::Acquire)
    }
    /// No synthetic stack frame is required.
    pub const INITIAL_STACK_SIZE: usize = 0;
    /// Install a resumable bootstrap task. The interpreter entry itself
    /// cannot be the target of a scheduler context switch.
    ///
    /// # Safety
    /// The caller owns the exclusive permanent boot stack, before IRQ enable.
    pub unsafe fn boot(entry: fn(usize), top: usize, size: usize) -> ! {
        let id = unsafe { kern_miri_context_create(entry, hart(), top, size) };
        assert_eq!(BOOT[hart()].swap(id, Ordering::Release), usize::MAX);
        unsafe { Self::resume(id) };
        unreachable!("boot task returned without shutdown")
    }
    /// The initial task already runs on the board-provided stack.
    pub fn new() -> Self {
        Self {
            id: BOOT[hart()].load(Ordering::Acquire),
            ..Self::default()
        }
    }
    /// Bind an unpublished task to its actual stack allocation.
    ///
    /// # Safety
    /// The stack must be exclusive, live until teardown, and large enough
    /// for the entry function and all its callees.
    pub unsafe fn init_stack(
        &mut self,
        entry: unsafe extern "C" fn() -> !,
        top: usize,
        size: usize,
    ) {
        fn start(arg: usize) {
            // SAFETY: the only argument is the exposed KernelEntry below.
            let entry: unsafe extern "C" fn() -> ! =
                unsafe { core::mem::transmute(core::ptr::with_exposed_provenance::<()>(arg)) };
            unsafe { entry() }
        }
        self.local.set_kernel_tls(KernelTlsBase::default());
        self.id = unsafe {
            kern_miri_context_create(start, (entry as *const ()).expose_provenance(), top, size)
        };
    }
    /// Record the pinned runtime header.
    pub fn set_task_anchor(&mut self, header: TaskAnchor) {
        self.local.set_task_anchor(header)
    }
    /// Read the pinned runtime header.
    pub const fn task_anchor(&self) -> Option<TaskAnchor> {
        self.local.task_anchor()
    }
    /// Require both scheduler bindings before publishing the new current task.
    pub fn prepare_switch_to(&mut self, next: &Self) {
        assert!(self.task_anchor().is_some() && next.task_anchor().is_some());
        assert_ne!(self.id, next.id);
    }
    /// Return the saved context without borrowing it across a switch.
    pub fn id(&self) -> usize {
        self.id
    }
    /// Switch after CPU-local publication with IRQs disabled.
    ///
    /// # Safety
    /// The scheduler must own the switch and retain both stacks.
    pub unsafe fn resume(id: usize) {
        CURRENT[hart()].store(id, Ordering::Release);
        unsafe { kern_miri_context_switch(id) }
    }
}

fn hart() -> usize {
    unsafe extern "Rust" {
        fn kern_miri_current_cpu() -> usize;
    }
    unsafe { kern_miri_current_cpu() }
}
