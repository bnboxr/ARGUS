// Test-only loader for ARGUS freestanding (raw) images. NOT part of the
// toolchain: the compiler itself never uses gcc, libc or a linker.
//
//   gcc -O2 -o raw-harness raw-harness.c
//   ./raw-harness image.raw
//
// It refuses images that contain an ELF header (the image must be flat, entry
// at offset 0) or the x86-64 `syscall` opcode 0f 05 anywhere, maps the bytes
// read+exec, calls entry, and prints the value returned in rax.
//
//   ./raw-harness image.raw [handle]
//
// The optional handle is passed to the image in rdi — the entry convention of
// stage B: the loader hands the device handle over in the first argument
// register. Without it rdi is 0. When a handle is given, one page is mapped at
// exactly that address, byte 0 reads 1 (device ready) and the byte written at
// offset 4 is reported back as data4.
//
// The call goes through `argus_call`, which fills rbx and r12-r15 (and rbp)
// with sentinel values before the call and compares them afterwards: the
// loader's callee-saved registers must survive an ARGUS call. The result is
// printed as callee_saved=ok or callee_saved=clobbered, and a clobber is a
// harness failure (exit 4).

#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

// long argus_call(void *entry, void *handle, unsigned long *clobbered)
//
// Calls entry(handle) with the handle in rdi and sentinel values in the
// callee-saved registers. `clobbered` receives a bitmask of the registers the
// image failed to restore: bit 0 rbx, 1 r12, 2 r13, 3 r14, 4 r15, 5 rbp.
// Returns the value the image left in rax.
extern long argus_call(void *entry, void *handle, unsigned long *clobbered);
__asm__(
  ".text\n"
  ".globl argus_call\n"
  ".type argus_call, @function\n"
  "argus_call:\n"
  "  push %rbp\n"
  "  push %rbx\n"
  "  push %r12\n"
  "  push %r13\n"
  "  push %r14\n"
  "  push %r15\n"
  "  push %rdi\n"   // entry
  "  push %rsi\n"   // handle
  "  push %rdx\n"   // clobbered
  // rsp is 16-byte aligned here, as the ABI requires at a call.
  "  movabs $0x1111111111111111, %rbx\n"
  "  movabs $0x1212121212121212, %r12\n"
  "  movabs $0x1313131313131313, %r13\n"
  "  movabs $0x1414141414141414, %r14\n"
  "  movabs $0x1515151515151515, %r15\n"
  "  movabs $0x1616161616161616, %rbp\n"
  "  mov 8(%rsp), %rdi\n"  // handle -> rdi (stage B entry convention)
  "  call *16(%rsp)\n"     // entry(handle)
  "  mov %rax, %r10\n"     // keep the image's result
  "  xor %eax, %eax\n"     // build the clobber mask in rax
  "  movabs $0x1111111111111111, %rcx\n"
  "  cmp %rcx, %rbx\n"
  "  je 1f\n"
  "  or $1, %rax\n"
  "1:\n"
  "  movabs $0x1212121212121212, %rcx\n"
  "  cmp %rcx, %r12\n"
  "  je 2f\n"
  "  or $2, %rax\n"
  "2:\n"
  "  movabs $0x1313131313131313, %rcx\n"
  "  cmp %rcx, %r13\n"
  "  je 3f\n"
  "  or $4, %rax\n"
  "3:\n"
  "  movabs $0x1414141414141414, %rcx\n"
  "  cmp %rcx, %r14\n"
  "  je 4f\n"
  "  or $8, %rax\n"
  "4:\n"
  "  movabs $0x1515151515151515, %rcx\n"
  "  cmp %rcx, %r15\n"
  "  je 5f\n"
  "  or $16, %rax\n"
  "5:\n"
  "  movabs $0x1616161616161616, %rcx\n"
  "  cmp %rcx, %rbp\n"
  "  je 6f\n"
  "  or $32, %rax\n"
  "6:\n"
  "  mov (%rsp), %rdx\n"   // clobbered pointer
  "  mov %rax, (%rdx)\n"
  "  mov %r10, %rax\n"     // the image's result is the return value
  "  pop %rdx\n"
  "  pop %rsi\n"
  "  pop %rdi\n"
  "  pop %r15\n"
  "  pop %r14\n"
  "  pop %r13\n"
  "  pop %r12\n"
  "  pop %rbx\n"
  "  pop %rbp\n"
  "  ret\n"
  ".size argus_call, .-argus_call\n"
);

int main(int argc, char **argv) {
  if (argc != 2 && argc != 3) {
    fprintf(stderr, "usage: raw-harness <image.raw> [handle]\n");
    return 2;
  }
  unsigned long long handle = 0;
  if (argc == 3) {
    char *end = NULL;
    handle = strtoull(argv[2], &end, 0);
    if (end == argv[2] || *end != '\0') {
      fprintf(stderr, "handle '%s' must be a number\n", argv[2]);
      return 2;
    }
  }

  FILE *f = fopen(argv[1], "rb");
  if (!f) {
    perror("open");
    return 2;
  }
  if (fseek(f, 0, SEEK_END) != 0) { perror("seek"); return 2; }
  long n = ftell(f);
  if (n <= 0) { fprintf(stderr, "empty image\n"); return 2; }
  rewind(f);
  unsigned char *img = malloc((size_t)n);
  if (!img) { fprintf(stderr, "out of memory\n"); return 2; }
  if (fread(img, 1, (size_t)n, f) != (size_t)n) { fprintf(stderr, "short read\n"); return 2; }
  fclose(f);

  if (n >= 4 && img[0] == 0x7f && img[1] == 'E' && img[2] == 'L' && img[3] == 'F') {
    fprintf(stderr, "FAIL: image starts with an ELF header; entry must be at offset 0\n");
    return 3;
  }
  for (long i = 0; i + 1 < n; i++) {
    if (img[i] == 0x0f && img[i + 1] == 0x05) {
      fprintf(stderr, "FAIL: syscall opcode 0f 05 found at offset %ld\n", i);
      return 3;
    }
  }
  if (img[n - 1] != 0xc3) {
    fprintf(stderr, "FAIL: image does not end in ret (0xc3), last byte 0x%02x\n", img[n - 1]);
    return 3;
  }

  long pg = sysconf(_SC_PAGESIZE);
  size_t map = (((size_t)n + (size_t)pg - 1) / (size_t)pg) * (size_t)pg;
  void *mem = mmap(NULL, map, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  if (mem == MAP_FAILED) { perror("mmap"); return 2; }
  memcpy(mem, img, (size_t)n);
  if (mprotect(mem, map, PROT_READ | PROT_EXEC) != 0) { perror("mprotect"); return 2; }

  // A handle means a device page: map one at exactly that address so the image
  // can read and write it. Offset 0 reads 1 (ready); offset 4 is a write slot.
  unsigned char *dev = NULL;
  if (handle != 0) {
    void *want = (void *)(unsigned long)handle;
    void *m = mmap(want, (size_t)pg, PROT_READ | PROT_WRITE,
                   MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    if (m == MAP_FAILED) { perror("mmap device page"); return 2; }
    if (m != want) {
      fprintf(stderr, "device page could not be placed at 0x%llx\n", handle);
      return 2;
    }
    dev = (unsigned char *)m;
    dev[0] = 1;
  }

  // The handle is passed in rdi (the first integer argument register); the
  // trampoline also checks that the callee-saved registers come back unchanged.
  unsigned long clobbered = 0;
  long result = argus_call(mem, (void *)(unsigned long)handle, &clobbered);

  printf("image_bytes=%ld result=%ld handle=%llx callee_saved=%s mask=%lx data4=%u\n",
         n, result, handle, clobbered == 0 ? "ok" : "clobbered", clobbered,
         dev ? (unsigned)dev[4] : 0u);
  if (clobbered != 0) {
    fprintf(stderr,
            "FAIL: callee-saved registers changed across the call (mask 0x%lx:"
            " bit0 rbx, bit1 r12, bit2 r13, bit3 r14, bit4 r15, bit5 rbp)\n",
            clobbered);
    return 4;
  }
  return 0;
}
