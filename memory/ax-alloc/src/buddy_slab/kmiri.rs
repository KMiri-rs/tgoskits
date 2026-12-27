pub(super) mod memory_hooks {
    use core::{alloc::Layout, ptr::NonNull};
    unsafe extern "Rust" {
        fn kern_miri_object_born(ptr: *mut u8, size: usize, align: usize) -> *mut u8;
        fn kern_miri_object_died(ptr: *mut u8, size: usize, align: usize) -> *mut u8;
    }
    pub(crate) fn object_allocated(ptr: NonNull<u8>, layout: Layout) -> NonNull<u8> {
        // SAFETY: the allocator has just handed this object to its caller.
        NonNull::new(unsafe { kern_miri_object_born(ptr.as_ptr(), layout.size(), layout.align()) })
            .unwrap()
    }
    pub(crate) fn object_freed(ptr: NonNull<u8>, layout: Layout) -> NonNull<u8> {
        // SAFETY: return the backing pointer before the slab touches the block.
        NonNull::new(unsafe { kern_miri_object_died(ptr.as_ptr(), layout.size(), layout.align()) })
            .unwrap()
    }
}
