// ARGUS seed compiler — minimal ELF64 writer (no external linker).
//
// Layout produced:
//   [0x000] ELF64 header      (64 bytes)
//   [0x040] one PT_LOAD phdr  (56 bytes)  R+X, maps the whole file
//   [0x078] machine code
//
// The image is loaded at 0x400000 (the usual non-PIE base for x86-64 Linux)
// and the kernel enters at the first byte of the code with a valid stack.

const EHDR_SIZE = 64;
const PHDR_SIZE = 56;
export const CODE_OFFSET = EHDR_SIZE + PHDR_SIZE; // 120
export const IMAGE_BASE = 0x400000n;

const PT_LOAD = 1;
const PF_X = 1;
const PF_R = 4;
const ET_EXEC = 2;
const EM_X86_64 = 62;
const PAGE = 0x1000n;

export function buildElf64(code: Uint8Array, entryOffset = 0): Uint8Array {
  const total = CODE_OFFSET + code.length;
  const buf = new Uint8Array(total);
  const dv = new DataView(buf.buffer);

  // e_ident
  buf.set([0x7f, 0x45, 0x4c, 0x46], 0); // \x7f E L F
  buf[4] = 2; // ELFCLASS64
  buf[5] = 1; // ELFDATA2LSB
  buf[6] = 1; // EV_CURRENT
  buf[7] = 0; // ELFOSABI_NONE

  dv.setUint16(16, ET_EXEC, true);
  dv.setUint16(18, EM_X86_64, true);
  dv.setUint32(20, 1, true); // e_version
  dv.setBigUint64(24, IMAGE_BASE + BigInt(CODE_OFFSET + entryOffset), true); // e_entry
  dv.setBigUint64(32, BigInt(EHDR_SIZE), true); // e_phoff
  dv.setBigUint64(40, 0n, true); // e_shoff
  dv.setUint32(48, 0, true); // e_flags
  dv.setUint16(52, EHDR_SIZE, true);
  dv.setUint16(54, PHDR_SIZE, true);
  dv.setUint16(56, 1, true); // e_phnum
  dv.setUint16(58, 64, true); // e_shentsize
  dv.setUint16(60, 0, true); // e_shnum
  dv.setUint16(62, 0, true); // e_shstrndx

  // Program header at 64: one read+execute load of the whole file.
  const ph = EHDR_SIZE;
  dv.setUint32(ph + 0, PT_LOAD, true);
  dv.setUint32(ph + 4, PF_R | PF_X, true);
  dv.setBigUint64(ph + 8, 0n, true); // p_offset
  dv.setBigUint64(ph + 16, IMAGE_BASE, true); // p_vaddr
  dv.setBigUint64(ph + 24, IMAGE_BASE, true); // p_paddr
  dv.setBigUint64(ph + 32, BigInt(total), true); // p_filesz
  dv.setBigUint64(ph + 40, BigInt(total), true); // p_memsz
  dv.setBigUint64(ph + 48, PAGE, true); // p_align

  buf.set(code, CODE_OFFSET);
  return buf;
}
