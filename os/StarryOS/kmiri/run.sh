#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
root="$(cd ../../.. && pwd)"
export PATH="$root/target/riscv64-linux-musl-cross/bin:$PATH"
export AX_TARGET=riscv64gc-unknown-none-elf AX_MODE=debug SMP=1
export BINDGEN_EXTRA_CLANG_ARGS_riscv64gc_unknown_none_elf="--target=riscv64-unknown-none-elf -march=rv64gc -mabi=lp64d"
export CARGO_TARGET_DIR="$root/target/kmiri-starry"
args=(--locked --target "$AX_TARGET")
test_name="${1:-pid1-fault}"
case "$test_name" in
    axtest-*|check-axtest)
        [[ $test_name =~ ^[a-z0-9-]+$ ]] || exit 2
        mode=test
        package=kernel
        args+=(-p starry-kernel --test axtest_kernel --features axtest)
        export CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUSTFLAGS="--cfg axtest" ;;
    check|pid1-fault|pid1-exit-thread)
        mode=run
        package=starryos
        args+=(-p starryos --bin starryos) ;;
    *) echo "Usage: $0 [check|check-axtest|axtest-<group>|pid1-fault|pid1-exit-thread]" >&2; exit 2 ;;
esac
if [[ $test_name == check* ]]; then
    export CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUSTFLAGS="--cfg miri ${CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUSTFLAGS:-}"
    exec cargo check "${args[@]}"
fi

log_dir=$CARGO_TARGET_DIR
mkdir -p "$log_dir"
work=$(mktemp -d "$CARGO_TARGET_DIR/$test_name.XXXXXX")
trap 'rm -rf "$work"' EXIT
if [[ $mode == test ]]; then
    export KMIRI_TEST_WORK="$work"
    export CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUNNER="$PWD/test-runner.sh"
    group=${test_name#axtest-}
    # A change in SMP rebuilds ax-hal with the same Cargo filenames.
    # A concurrent single-hart runner must keep its original dependencies.
    case "$group" in
        phase6|smp|smp-*) export SMP=2 CARGO_TARGET_DIR="$log_dir/smp2" ;;
    esac
    # Long tree walks, memory pressure and scheduler tests run under MIR.
    case "$group" in
        phase1|vma|vma-stress|vma-search|index|\
        phase2|cow|cow-*|shared|fd|pipe|pipe-*|\
        phase3|aspace|lifecycle|lifecycle-*|syscall|syscall-*|process|process-*|thread|thread-*|\
        phase4|epoll|futex|futex-*|timer|timer-*|pseudofs|pseudofs-*|\
        phase5|block|drm|drm-*|ebpf|perf|access|swap|advice|mutation|page-cache|hooks)
            : "${KMIRI_TIMEOUT:=14400}" ;;
    esac
    python3 verify_axtest.py select "$group" "${CASE:-}" >"$work/expected"
    extra=""
    if grep -Eq '^axtest_kernel::block_runtime_axtest | writable_remount_preserves_concurrent_file_admission$' "$work/expected"; then
        builder="$PWD/scratch.py"
        extra=" $(cd "$work" && python3 "$builder")"
        [[ "$extra" == *kmiri.scratch* ]] || exit 1
    fi
    printf 'cmdline = "quiet axtest=%s%s"\n' "$group${CASE:+:$CASE}" "$extra" >"$work/kmiri.toml"
    test_name="${test_name}${CASE:+-$CASE}"
    # Deadline tests intentionally let 200 ms elapse before reparking.
    # Advance virtual time faster while keeping all kernel deadlines intact.
    if grep -Eq '_(timed|deadline)_repark_' "$work/expected"; then
        sed 's/^nanos_per_basic_block = .*/nanos_per_basic_block = 32/' kmiri.toml >>"$work/kmiri.toml"
    else
        cat kmiri.toml >>"$work/kmiri.toml"
    fi
    if [[ $SMP == 2 ]]; then
        sed -i -e '/^num_cpus = 1/cnum_cpus = 2\nswitch_rate = 0.01\nseed = 0' "$work/kmiri.toml"
        printf '\n[[kalloc]]\nname = "SecondaryStacks"\nbase_addr = 0x5500000\nsize = 0x500000\nalign = 0x1000\n' >>"$work/kmiri.toml"
    fi
    cat axtest.toml >>"$work/kmiri.toml"
    # The exec failure test loads an ELF before injecting the fd snapshot failure.
    if [[ -f "$work/disk.img" ]]; then
        (cd "$work"; printf 'disk.img\n' | cpio --quiet -o -H newc >initrd.cpio)
    elif grep -q ' kernel_text_patch_leaves_the_text_mapping_unchanged$' "$work/expected"; then
        { printf '#![no_std]\n#[unsafe(no_mangle)]\n'; cat ../kernel/src/mm/text_target.rs; } |
            rustc --edition 2024 --target "$AX_TARGET" --crate-type lib -O --emit=obj -o "$work/target.o" -
        riscv64-linux-musl-objcopy -O binary -j .text.kernel_text_patch_target "$work/target.o" "$work/target.bin"
        test -s "$work/target.bin"
        (cd "$work"; printf 'target.bin\n' | cpio --quiet -o -H newc >initrd.cpio)
    elif grep -q ' exec_snapshot_failure_is_fatal_instead_of_a_recoverable_success$' "$work/expected"; then
        mkdir "$work/sbin"
        riscv64-linux-musl-gcc -Os -static -s -Wall -Wextra -Werror \
            "$root/test-suit/starryos/qemu/standard/pid1-exit-thread/init/src/main.c" -o "$work/sbin/init"
        (cd "$work"; printf 'sbin\nsbin/init\n' | cpio --quiet -o -H newc >initrd.cpio)
    else
        cpio --quiet -o -H newc </dev/null >"$work/initrd.cpio"
    fi
else
    suite="$root/test-suit/starryos/qemu/standard/$test_name"
    cp "$suite/kmiri.steps.toml" "$work/init.steps.toml"
    echo 'cmdline = "quiet rdinit=/init"' >"$work/kmiri.toml"
    cat kmiri.toml pid1.toml >>"$work/kmiri.toml"
    riscv64-linux-musl-gcc -Os -static -s -Wall -Wextra -Werror "$suite/init/src/main.c" -o "$work/init"
    (cd "$work"; printf 'init\n' | cpio --quiet -o -H newc >initrd.cpio)
fi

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
timeout "${KMIRI_TIMEOUT:-600}" cargo miri "$mode" --manifest-path "$root/os/StarryOS/$package/Cargo.toml" "${args[@]}" 2>&1 | tee "$log" || status=$?
cp "$log" "$log_dir/$test_name.log"
if [[ -e miri_diagnostics.txt ]]; then
    cp miri_diagnostics.txt "$log_dir/$test_name.diagnostics.txt"
fi
if [[ $mode == test ]]; then
    [[ $status == 0 ]] || exit "$status"
    python3 "$board/verify_axtest.py" verify "$test_name" "$work/expected" "$log"
    exit 0
fi
[[ $status == 1 ]] || { echo "Unexpected KMiri exit status $status" >&2; exit 1; }
python3 "$board/verify.py" "$suite/qemu-riscv64.toml" "$log"
