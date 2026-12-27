#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

# Only expose board features forwarding a test ID, never internal Cargo flags.
cases=(cpu-capacity memtest task-affinity task-executor task-kernel-timer task-preempt-guard task-sleep)
if [[ ${1:-} == list ]]; then
    printf '%s\n' "${cases[@]}"
    exit 0
fi
if [[ ! ${1:-} =~ ^[a-z0-9-]+(,[a-z0-9-]+)*$ ]]; then
    echo "Usage: $0 list | CASE[,CASE...]" >&2
    exit 2
fi
IFS=, read -ra selected <<< "$1"
declare -A seen=()
for id in "${selected[@]}"; do
    if [[ " ${cases[*]} " != *" $id "* || -n ${seen[$id]:-} ]]; then
        echo "Unsupported or duplicate ArceOS test: $id (use TEST=list)" >&2
        exit 2
    fi
    seen[$id]=1
done

case ${ARCEOS_MODE:-run} in
    check) exec ./run.sh check --features "$1" ;;
    run) ;;
    stacked) export MIRIFLAGS= ;;
    tree) export MIRIFLAGS=-Zmiri-tree-borrows ;;
    *) echo "TEST supports ARCEOS_MODE=run, check, stacked or tree" >&2; exit 2 ;;
esac

log=$(mktemp)
trap 'rm -f -- "$log"' EXIT
timeout "${BOOT_TIMEOUT:-30m}" ./run.sh --features "$1" 2>&1 | tee "$log"
# The runner checks each result. Also check that the selected features actually
# reached the guest and the application returned through normal shutdown.
for id in "${selected[@]}"; do
    grep -Eq "^ARCEOS_TEST_END feature=$id .* status=pass " "$log" || {
        echo "Missing passing result for $id" >&2
        exit 1
    }
done
grep -Fq "ArceOS test suite run begin: ${#selected[@]} tests" "$log"
grep -Fq 'ArceOS test suite run OK!' "$log"
grep -Fq 'ArceOS KMiri: application passed' "$log"
