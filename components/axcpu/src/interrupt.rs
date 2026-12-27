//! CPU-local interrupt control.

#[cfg(not(all(miri, target_os = "none", target_arch = "riscv64")))]
pub use crate::arch::current::interrupt::*;
#[cfg(all(miri, target_os = "none", target_arch = "riscv64"))]
mod kmiri;
#[cfg(all(miri, target_os = "none", target_arch = "riscv64"))]
pub use kmiri::*;

#[cfg(all(miri, target_os = "none", target_arch = "riscv64"))]
pub use crate::arch::current::interrupt::{
    CoreInterruptNumber, Interrupt, InterruptNumber, disable_source, enable_source,
};
