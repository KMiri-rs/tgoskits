// Compiled both into the test and as a RISC-V text image for KMiri.
#[inline(never)]
pub fn kernel_text_patch_target() -> usize {
    core::hint::black_box(0x5a5a)
}
