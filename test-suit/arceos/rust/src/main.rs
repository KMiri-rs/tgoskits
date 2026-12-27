#[cfg(feature = "ax-std")]
fn main() {
    arceos_test_suit::run();
}

#[cfg(not(feature = "ax-std"))]
fn main() {
    eprintln!(
        "arceos-test-suit requires a test feature; select a test or batch with cargo xtask arceos \
         test qemu"
    );
}
