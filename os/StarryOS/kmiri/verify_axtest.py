"""Require both allocation audit cases to pass in a single kernel boot."""
import re
import sys
from pathlib import Path

log = Path(sys.argv[1]).read_text(errors="replace")
module = "axtest_kernel::alloc_audit_axtest"
names = {
    "nested_scope_keeps_the_outer_count",
    "deallocations_are_counted_separately_from_allocations",
}
if re.search(r"Undefined Behavior|^error[:\[]|ARCEOS_PANIC_EMERGENCY|^not ok", log, re.M):
    sys.exit("Unexpected kernel or interpreter failure")

events = [
    "global allocator initialized",
    "host root selected: Memory",
    "Primary CPU 0 init OK",
    "AXTEST_BEGIN total=2",
    "KTAP version 1",
    "1..2",
]
cases = re.findall(r"^AXTEST_CASE .*", log, re.M)
if sorted(cases) != sorted(f"AXTEST_CASE status=pass module={module} name={n}" for n in names):
    sys.exit(f"Unexpected allocation audit results: {cases}")
for number, case in enumerate(cases, 1):
    name = case.split("name=")[1]
    events.extend([f"ok {number} {module}::{name}", case])
events.extend(["AXTEST_SUMMARY pass=2 fail=0 skip=0 total=2", "AXTEST_SUITE_OK"])
for event in events:
    _, found, log = log.partition(event)
    if not found:
        sys.exit(f"Missing or out-of-order kernel event: {event}")
print("PASS axtest-alloc (2 kernel tests)")
