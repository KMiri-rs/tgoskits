#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
root="$(cd ../../.. && pwd)"
export PATH="$root/target/riscv64-linux-musl-cross/bin:$PATH"
export AX_TARGET=riscv64gc-unknown-none-elf AX_MODE=debug SMP=1
export BINDGEN_EXTRA_CLANG_ARGS_riscv64gc_unknown_none_elf="--target=riscv64-unknown-none-elf -march=rv64gc -mabi=lp64d"
export CARGO_TARGET_DIR="$root/target/kmiri-starry"
args=(--locked --target "$AX_TARGET" -p starryos --bin starryos)
test_name="${1:-pid1-fault}"
case "$test_name" in
    check)
        export CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUSTFLAGS="--cfg miri"
        exec cargo check "${args[@]}" ;;
    pid1-fault|pid1-exit-thread) ;;
    *) echo "Usage: $0 [check|pid1-fault|pid1-exit-thread]" >&2; exit 2 ;;
esac

suite="$root/test-suit/starryos/qemu/standard/$test_name"
mkdir -p "$CARGO_TARGET_DIR"
work=$(mktemp -d "$CARGO_TARGET_DIR/$test_name.XXXXXX")
trap 'rm -rf "$work"' EXIT
cp "$suite/kmiri.steps.toml" "$work/init.steps.toml"
cp kmiri.toml "$work/"

riscv64-linux-musl-gcc -Os -static -s -Wall -Wextra -Werror "$suite/init/src/main.c" -o "$work/init"
(cd "$work"; printf 'init\n' | cpio --quiet -o -H newc >initrd.cpio)

if [[ -z ${KMIRI_BIN_DIR:-} ]]; then
    (
        cd "$root/../kmiri"
        export CARGO_TARGET_DIR="$root/target/kmiri-tools"
        cargo build --locked --release --bin miri
        cargo build --locked --release --manifest-path cargo-miri/Cargo.toml
    )
    KMIRI_BIN_DIR="$root/target/kmiri-tools/release"
fi
export PATH="$KMIRI_BIN_DIR:$PATH" MIRI="$KMIRI_BIN_DIR/miri"
export MIRIFLAGS="-Zkmiri-toml=$work/kmiri.toml -Zmiri-permissive-provenance -Zmiri-seed=0 ${MIRIFLAGS:-}"
# KMiri also writes debugger output in its current directory. Keep each
# kernel's console and debugger files private until the interpreter exits.
board=$PWD
cd "$work"
log="$work/console.log"
# A fatal PID 1 signal reaches the panic power-off path (status 1).
status=0
timeout "${KMIRI_TIMEOUT:-600}" cargo miri run --manifest-path "$root/os/StarryOS/starryos/Cargo.toml" "${args[@]}" 2>&1 | tee "$log" || status=$?
cp "$log" "$CARGO_TARGET_DIR/$test_name.log"
if [[ -e miri_diagnostics.txt ]]; then
    cp miri_diagnostics.txt "$CARGO_TARGET_DIR/$test_name.diagnostics.txt"
fi
[[ $status == 1 ]] || { echo "Unexpected KMiri exit status $status" >&2; exit 1; }
python3 "$board/verify.py" "$suite/qemu-riscv64.toml" "$log"
