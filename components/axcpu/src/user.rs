//! User execution and nofault memory access.

pub use bytemuck::NoUninit;
// The native instruction stream identifies the faulting operand. KMiri's
// kernel and user address ranges overlap, so retain direction at the call.
#[cfg(not(all(miri, target_os = "none", target_arch = "riscv64")))]
pub use user_copy as copy_from_user;
#[cfg(not(all(miri, target_os = "none", target_arch = "riscv64")))]
pub use user_copy as copy_to_user;

#[cfg(all(miri, target_os = "none", target_arch = "riscv64"))]
pub use crate::uspace::kmiri::{copy_from_user, copy_to_user};
pub use crate::{
    arch::current::{
        asm::{user_access_ok_page, user_copy},
        uspace::*,
    },
    user_access::{
        UserAccessError, UserAccessType, UserAtomicError, UserAtomicU32Op, user_atomic_u32,
        user_cmpxchg_u32, user_read_u32,
    },
};
