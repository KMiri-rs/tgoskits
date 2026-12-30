"""Select exact kernel cases before boot and check their KTAP records afterwards."""
import re
import sys
from pathlib import Path


def select(group, case):
    rows = Path(__file__).with_name("axtest-cases.txt").read_text().splitlines()
    selected = []
    for row in rows:
        phase, batch, module, name = row.split()
        matches = group in (batch, phase) or batch.startswith(group + "-")
        if matches and (not case or name == case):
            selected.append(f"{module} {name}")
    if not selected or len(set(selected)) != len(selected) or (case and len(selected) != 1):
        sys.exit(f"Empty or ambiguous axtest selection: {group} {case}")
    print(*selected, sep="\n")


def verify_block(names, log):
    tests = [n.split()[1] for n in names if "::block_runtime_axtest " in n]
    for name in tests:
        # These tests return Ok even if no suitable device was found.
        start = f"# START axtest_kernel::block_runtime_axtest::{name}\n"
        output = log.partition(start)[2].partition("\nok ")[0]
        if name in ("block_runtime_registration_and_read_consistency", "block_runtime_async_double_read"):
            pattern = r"^BLOCK_READ_DEVICE name=kmiri-ram .* blocks=[1-9]\d*$"
        else:
            kind = {
                "block_runtime_single_block_contiguous_read_write": "SINGLE",
                "block_runtime_multi_block_contiguous_read_write": "MULTI",
                "block_runtime_multi_descriptor_contiguous_read_write": "MULTI_DESCRIPTOR",
                "block_runtime_async_mixed_read_write": "MIXED",
            }[name]
            pattern = rf"^BLOCK_{kind}_RW_FUNCTIONAL .* submitted=([1-9]\d*) completed=\1$"
        if not re.search(pattern, output, re.M):
            sys.exit(f"Missing completed block I/O for {name}")


def verify(label, expected, console):
    log = Path(console).read_text(errors="replace")
    if re.search(r"Undefined Behavior|^error[:\[]|ARCEOS_PANIC_EMERGENCY|^not ok|^BLOCK_.*_SKIPPED", log, re.M):
        sys.exit("Unexpected kernel or interpreter failure")
    names = Path(expected).read_text().splitlines()
    count = len(names)
    disk = any(
        "::block_runtime_axtest " in name
        or name.endswith(" writable_remount_preserves_concurrent_file_admission")
        for name in names
    )
    root = "Block" if disk else "Memory"
    dual = label.startswith(("axtest-smp", "axtest-phase6"))
    # CPU log messages can be deferred while the second scheduler comes up.
    # The entry checks the CPU count after the runtime initialization barrier.
    ready = "KMIRI_SMP ready=2" if dual else "Primary CPU 0 init OK"
    for event in ("global allocator initialized", f"host root selected: {root}", ready):
        _, found, log = log.partition(event)
        if not found:
            sys.exit(f"Missing or out-of-order kernel event: {event}")
    if dual and not re.search(r"^KMIRI_IPI cpu0=\d+ cpu1=[1-9]\d*$", log, re.M):
        sys.exit("Missing completed IPI dispatch on CPU 1")
    if any(n.endswith(" kernel_text_patch_leaves_the_text_mapping_unchanged") for n in names):
        if not re.search(r"^KMIRI_TEXT rx_bytes=[1-9]\d* alias_write_restored$", log, re.M):
            sys.exit("Missing kernel text alias round trip")
    verify_block(names, log)
    events = [f"AXTEST_BEGIN total={count}", "KTAP version 1", f"1..{count}"]
    cases = re.findall(r"^AXTEST_CASE .*", log, re.M)
    wanted = [
        f"AXTEST_CASE status=pass module={module} name={name}"
        for module, name in (pair.split() for pair in names)
    ]
    if not count or sorted(cases) != sorted(wanted):
        sys.exit(
            f"Expected {count} unique passes, got {len(cases)} records: "
            f"{set(cases) ^ set(wanted)}"
        )
    for number, case in enumerate(cases, 1):
        path = case.split("module=")[1].replace(" name=", "::")
        events.extend([f"ok {number} {path}", case])
    events.extend([f"AXTEST_SUMMARY pass={count} fail=0 skip=0 total={count}", "AXTEST_SUITE_OK"])
    records = re.findall(r"^(?:AXTEST_|KTAP |1\.\.|ok ).*", log, re.M)
    if records != events:
        sys.exit(f"Unexpected KTAP plan, case order or summary: {records}")
    print(f"PASS {label} ({count} kernel tests)")


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "select":
        select(*sys.argv[2:])
    elif len(sys.argv) == 5 and sys.argv[1] == "verify":
        verify(*sys.argv[2:])
    else:
        sys.exit("Expected select or verify")
