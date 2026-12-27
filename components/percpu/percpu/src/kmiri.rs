//! MIR statics have independent addresses. Pack them in registration order,
//! using the same offsets for descriptor validation and for typed accesses.
use crate::descriptor::init_registrations;
pub(crate) fn template_base() -> usize {
    cpu_local::cpu_area_template_base()
}
fn layout(target: Option<usize>) -> usize {
    let mut offset = size_of::<cpu_local::CpuAreaPrefix>();
    for registration in init_registrations().unwrap() {
        let (address, size, align) = registration.layout();
        offset = offset.next_multiple_of(align);
        if target == Some(address) {
            return offset;
        }
        offset = offset.checked_add(size).unwrap();
    }
    assert!(target.is_none(), "unregistered CPU-local symbol");
    offset
}
pub(crate) fn template_size() -> usize {
    layout(None)
}
pub(crate) fn address(symbol: usize) -> usize {
    template_base().checked_add(layout(Some(symbol))).unwrap()
}
