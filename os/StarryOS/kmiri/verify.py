"""Check the interpreted user transition and the original guest verdict."""
import re
import sys
import tomllib
from pathlib import Path

case = Path(sys.argv[1])
spec = tomllib.loads(case.read_text())
log = Path(sys.argv[2]).read_text(errors="replace")
if spec["cmdline"] != tomllib.loads(Path("kmiri.toml").read_text())["cmdline"]:
    sys.exit("KMiri and guest boot arguments differ")
for pattern in [*spec["fail_regex"], r"Undefined Behavior|^error:|^error\["]:
    if re.search(pattern, log, re.M):
        sys.exit(f"Unexpected diagnostic matching {pattern!r}")

events = [
    "global allocator initialized",
    "host initramfs unpacked",
    "host root selected: Memory",
    "Primary CPU 0 init OK",
    "StarryOS KMiri: init ELF loaded",
    "StarryOS KMiri: activating PID 1",
]
fault = case.parent.name == "pid1-fault"
if fault:
    events += [
        r"\[kmiri user\].*syscall 222\(0x0, 0x1000, 0x0, 0x22,",
        r"\[kmiri user\].*returned (?P<address>[0-9]+)\b",
    ]
events += [
    r"\[kmiri user\].*syscall 172\(",
    r"\[kmiri user\].*returned 1\b",
]
if fault:
    events += [
        r"asks to write 1 bytes at (?P<address>0x[0-9a-f]+)",
        r"synchronous SIGSEGV memory fault at VA:(?P<address>0x[0-9a-f]+) PageFaultFlags\(WRITE \| USER\)",
    ]
else:
    events.append(r"syscall 93\(0x25\)")
events.append("ARCEOS_PANIC_EMERGENCY")
for step in spec["shell_check_steps"]:
    events.append("|".join(step["success_regex"]))
addresses = []
for pattern in events:
    match = re.search(pattern, log)
    if not match:
        sys.exit(f"Missing boot or user event matching {pattern!r}")
    if "address" in match.groupdict():
        addresses.append(int(match["address"], 0))
    log = log[match.end():]
if fault and (len(addresses) != 3 or len(set(addresses)) != 1):
    sys.exit("mmap, user write and fault addresses differ")
print(f"PASS {case.parent.name} (KMiri user steps)")
