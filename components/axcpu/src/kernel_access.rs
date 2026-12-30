//! Nofault access to kernel-space byte ranges.

/// Failure returned by a nofault kernel copy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KernelAccessError {
    /// The source or destination range was not accessible without resolving a
    /// page fault.
    Fault,
}

#[cfg(not(all(miri, target_os = "none")))]
unsafe extern "C" {
    fn __axcpu_copy_from_kernel_nofault(dst: *mut u8, src: *const u8, len: usize) -> usize;
}

/// Copies `len` bytes from `src` to `dst` without resolving faults.
///
/// Both the load and the store are registered in the nofault exception table,
/// so an inaccessible address on either side redirects control to a recovery
/// label instead of entering the OS page-fault path or the fatal path beyond
/// it. An address that no translation can name does not fail as a page fault
/// everywhere: AArch64 reports an address size fault and LoongArch a memory
/// access address error, so those architectures consult the same table for the
/// exceptions carrying them as well. The lookup is a scan of a read-only linker
/// section, so the call never sleeps, never allocates and takes no lock.
///
/// A byte range that spans a hole copies the bytes preceding the hole and then
/// reports [`KernelAccessError::Fault`]; the bytes after the hole keep their
/// previous contents.
///
/// # Safety
///
/// `src` and `dst` must each denote `len` bytes the caller is allowed to name.
/// The copy only avoids *faulting* on an inaccessible range; it does not make
/// a stale or wrong address correct data. A caller that resolves a fault must
/// not have left a lock held whose critical section must remain nofault.
pub unsafe fn copy_from_kernel_nofault(
    dst: *mut u8,
    src: *const u8,
    len: usize,
) -> Result<(), KernelAccessError> {
    // SAFETY: the caller guarantees the two ranges; whichever of them is not
    // mapped is recovered through the nofault exception table.
    #[cfg(not(all(miri, target_os = "none")))]
    let remaining = unsafe { __axcpu_copy_from_kernel_nofault(dst, src, len) };
    #[cfg(all(miri, target_os = "none"))]
    let remaining = {
        unsafe extern "Rust" {
            fn kern_miri_copy(
                dst: *mut u8,
                src: *const u8,
                len: usize,
                fault: *mut [usize; 2],
            ) -> usize;
        }
        let mut fault = [0; 2];
        // SAFETY: same caller contract. A non-null fault record requests
        // the fallible copy and leaves fault resolution to the caller.
        len - unsafe { kern_miri_copy(dst, src, len, &mut fault) }
    };
    if remaining == 0 {
        Ok(())
    } else {
        Err(KernelAccessError::Fault)
    }
}
