#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
root="$(cd ../../.. && pwd)"
target=riscv64imac-unknown-none-elf
# libclang expects the ISA extensions separately from the RISC-V triple.
export BINDGEN_EXTRA_CLANG_ARGS_riscv64imac_unknown_none_elf="--target=riscv64-unknown-none-elf -march=rv64imac -mabi=lp64"
export AX_TARGET="$target" AX_MODE=debug SMP=1
export CARGO_TARGET_DIR="$root/target/kmiri-arceos"
if [[ ${1:-} == check ]]; then
    export CARGO_TARGET_RISCV64IMAC_UNKNOWN_NONE_ELF_RUSTFLAGS="--cfg miri"
    shift
    exec cargo check --locked --target "$target" "$@"
fi
if [[ -z ${KMIRI_BIN_DIR:-} ]]; then
    (
        cd "$root/../kmiri"
        export CARGO_TARGET_DIR="$root/target/kmiri-tools" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
        cargo build --locked --release --bin miri
        cargo build --locked --release --manifest-path cargo-miri/Cargo.toml
    )
    KMIRI_BIN_DIR="$root/target/kmiri-tools/release"
fi
export PATH="$KMIRI_BIN_DIR:$PATH" MIRI="$KMIRI_BIN_DIR/miri"
export MIRIFLAGS="-Zkmiri-toml=$PWD/kmiri.toml -Zmiri-permissive-provenance -Zmiri-seed=0 ${MIRIFLAGS:-}"
exec cargo miri run --locked --target "$target" "$@"
