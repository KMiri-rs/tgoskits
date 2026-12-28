"""Select exact kernel cases before boot and check their KTAP records afterwards."""
import re
import sys
from pathlib import Path


def select(group, case):
    rows = Path(__file__).with_name("axtest-cases.txt").read_text().splitlines()
    selected = []
    for row in rows:
        batch, module, name = row.split()
        matches = group in (batch, "phase1") or (group == "vma" and batch.startswith("vma-"))
        if matches and (not case or name == case):
            selected.append(f"{module} {name}")
    if not selected or len(set(selected)) != len(selected) or (case and len(selected) != 1):
        sys.exit(f"Empty or ambiguous axtest selection: {group} {case}")
    print(*selected, sep="\n")


def verify(label, expected, console):
    log = Path(console).read_text(errors="replace")
    if re.search(r"Undefined Behavior|^error[:\[]|ARCEOS_PANIC_EMERGENCY|^not ok", log, re.M):
        sys.exit("Unexpected kernel or interpreter failure")
    names = Path(expected).read_text().splitlines()
    count = len(names)
    for event in ("global allocator initialized", "host root selected: Memory", "Primary CPU 0 init OK"):
        _, found, log = log.partition(event)
        if not found:
            sys.exit(f"Missing or out-of-order kernel event: {event}")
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
