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
// register. Without it rdi is 0.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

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

  // The handle is passed in rdi (the first integer argument register).
  long (*entry)(void *) = (long (*)(void *))mem;
  long result = entry((void *)(unsigned long)handle);

  printf("image_bytes=%ld result=%ld handle=%llx\n", n, result, handle);
  return 0;
}
