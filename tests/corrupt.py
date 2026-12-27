#!/usr/bin/env python3
"""Corrupt a copy of the kernel ELF five ways, one per output file."""
import struct, sys, pathlib

src = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)

def save(name, data):
    (out / name).write_bytes(data)

# 1. bad e_ident magic -> expect E_MAGIC
b = bytearray(src); b[0:4] = b"XXXX"; save("bad-magic.elf", b)

# 2. truncated program header table -> expect E_PHDR_TRUNCATED
#    e_phoff at 0x20, e_phnum at 0x38. Cut the file just after the first phdr.
e_phoff = struct.unpack_from("<Q", src, 0x20)[0]
save("truncated-phdr.elf", src[: e_phoff + 56])

# 3. p_vaddr outside usable RAM -> expect E_VADDR_UNUSABLE
#    First PT_LOAD's p_vaddr (phdr+0x10) and p_paddr (phdr+0x18).
b = bytearray(src)
for i in range(struct.unpack_from("<H", src, 0x38)[0]):
    base = e_phoff + i * 56
    if struct.unpack_from("<I", b, base)[0] == 1:   # PT_LOAD
        struct.pack_into("<Q", b, base + 0x10, 0xFFFF_FFFF_0000_0000)
        struct.pack_into("<Q", b, base + 0x18, 0xFFFF_FFFF_0000_0000)
        break
save("vaddr-unusable.elf", b)

# 4. two PT_LOAD segments with disjoint p_vaddr but the same p_paddr
#    -> expect E_SEGMENTS_OVERLAP. The second PT_LOAD keeps its file contents
#    and its p_paddr is pointed at the first segment's load address, while its
#    p_vaddr moves to 0x2000000 (32 MiB, inside QEMU's 128 MiB of usable RAM).
#    Both addresses pass the usable-memory check; only the overlap on the load
#    address catches it.
b = bytearray(src)
loads = []
for i in range(struct.unpack_from("<H", src, 0x38)[0]):
    base = e_phoff + i * 56
    if struct.unpack_from("<I", b, base)[0] == 1:
        loads.append(base)
assert len(loads) >= 2, "kernel must have at least two PT_LOAD segments"
first_paddr = struct.unpack_from("<Q", src, loads[0] + 0x18)[0]
struct.pack_into("<Q", b, loads[1] + 0x10, 0x2000000)      # p_vaddr, disjoint
struct.pack_into("<Q", b, loads[1] + 0x18, first_paddr)    # p_paddr, overlaps
save("paddr-overlap.elf", b)

# 5. p_memsz above the loader ceiling -> expect E_SEGMENT_TOO_LARGE
#    First PT_LOAD's p_memsz (phdr+0x28) set to 1 GiB. p_filesz stays small,
#    so p_filesz <= p_memsz still holds.
b = bytearray(src)
struct.pack_into("<Q", b, loads[0] + 0x28, 0x4000_0000)
save("memsz-too-large.elf", b)

print("wrote 5 corrupted kernels to", out)
