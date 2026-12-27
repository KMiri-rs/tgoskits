//! Compile-time constructor registration and execution for `no_std` binaries.

#![no_std]
#![doc = include_str!("../README.md")]

pub use ax_ctor_bare_macros::register_ctor;

/// Placeholder for the `.init_array` section, so that
/// the `__init_array_start` and `__init_array_end` symbols can be generated.
#[unsafe(link_section = ".init_array")]
#[used]
static _SECTION_PLACE_HOLDER: [u8; 0] = [];

unsafe extern "C" {
    fn __init_array_start();
    fn __init_array_end();
}

/// Invoke all constructor functions registered by the `register_ctor` attribute.
///
/// # Notes
/// Caller should ensure that the `.init_array` section will not be disturbed by other sections.
pub fn call_ctors() {
    // register_ctor emits extern "C" function pointers into .init_array.
    type Constructor = extern "C" fn();
    for slot in (__init_array_start as *const () as usize..__init_array_end as *const () as usize)
        .step_by(core::mem::size_of::<Constructor>())
    {
        // SAFETY: the linker preserves the alignment and ABI of each entry.
        let ctor = unsafe { (slot as *const Constructor).read() };
        ctor();
    }
}
