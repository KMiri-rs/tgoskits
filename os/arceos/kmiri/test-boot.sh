#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

expected=0
args=()
markers=("Primary CPU 0 init OK." "ArceOS KMiri: application entered")
case ${1:-stacked} in
    stacked|tree)
        export MIRIFLAGS=
        if [[ ${1:-} == tree ]]; then
            export MIRIFLAGS=-Zmiri-tree-borrows
        fi
        markers+=("ArceOS KMiri: worker running" "ArceOS KMiri: worker woke"
                  "ArceOS KMiri: application passed")
        ;;
    uaf)
        export MIRIFLAGS=
        expected=1
        args=(--features check-uaf)
        markers+=("error: Undefined Behavior: memory access failed:"
                  "has been freed, so this pointer is dangling"
                  "core::ptr::read_volatile(stale)" "drop(data)")
        ;;
    *) echo "Usage: $0 [stacked|tree|uaf]" >&2; exit 2 ;;
esac

log=$(mktemp)
trap 'rm -f -- "$log"' EXIT
fail() {
    cat "$log" >&2
    echo "$*" >&2
    exit 1
}

status=0
timeout "${BOOT_TIMEOUT:-15m}" ./run.sh "${args[@]}" >"$log" 2>&1 || status=$?
[[ $status == "$expected" ]] || fail "Expected exit $expected, got $status"
if grep -Fq 'panicked at' "$log"; then
    fail "Unexpected panic"
fi
if [[ $expected == 1 ]]; then
    if grep -Fq 'ArceOS KMiri: application passed' "$log"; then
        fail "Application continued past the invalid read"
    fi
elif grep -Fq 'Undefined Behavior' "$log"; then
    fail "Unexpected undefined behavior"
fi

remaining=$(<"$log")
for marker in "${markers[@]}"; do
    [[ $remaining == *"$marker"* ]] || fail "Missing or out of order: $marker"
    remaining=${remaining#*"$marker"}
done
echo "ArceOS KMiri boot (${1:-stacked}) passed"
