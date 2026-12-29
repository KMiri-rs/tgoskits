"""Build a disposable MBR disk in the runner's private directory."""
from pathlib import Path
import struct
import subprocess

sector = 512
# Boot may grow the last partition. Keep all test writes before it.
scratch_start = 8
scratch = 64
start = scratch_start + scratch
blocks = 2048
root = Path("root.ext4")
with root.open("xb") as image:
    image.truncate(blocks * sector)
subprocess.run(
    ["mke2fs", "-q", "-t", "ext4", "-b", "4096",
     "-O", "^has_journal", "-U", "11111111-2222-3333-4444-555555555555", str(root)],
    check=True,
)
with Path("disk.img").open("xb") as disk:
    disk.seek(446)
    disk.write(struct.pack("<B3xB3xII", 0, 0x83, start, blocks))
    disk.seek(510)
    disk.write(bytes.fromhex("55 aa"))
    disk.seek(start * sector)
    disk.write(root.read_bytes())
    disk.truncate((start + blocks) * sector)
print(f"kmiri.scratch root=/dev/blk0p1 rw axtest.block_scratch={scratch_start}:{scratch}")
