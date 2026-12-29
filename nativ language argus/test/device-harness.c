// Test-only loader for ARGUS freestanding (raw) images that touch a device.
// NOT part of the toolchain: the compiler itself never uses gcc, libc or a
// linker, and this harness is only how the execution proofs are run.
//
//   gcc -O2 -o device-harness device-harness.c
//   ./device-harness ready|timeout|reread image.raw [dev_addr]
//
// It maps the device page (at 268435456 = 0x1000_0000 by default, or at the
// address given as the third argument), PROT_READ|PROT_WRITE and never
// executable, and arms it PROT_NONE. Every access to the page faults; the
// SIGSEGV handler answers the access (status reads see the scripted value) and
// sets TF, so the SIGTRAP handler re-arms the page right after that one
// instruction. That way every read and every write is counted exactly, and a
// STATUS value can change between two reads of the same driver run.
//
// The page address is passed to the image in rdi, the entry convention of
// stage B: the loader hands the device handle over in the first argument
// register. Stage A images ignore rdi and use their source-declared address.
//
// The image itself is mapped read+exec only (never writable) and is checked to
// be flat, to end in `ret`, and to contain no `syscall` opcode 0f 05.

#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <signal.h>
#include <ucontext.h>
#include <sys/mman.h>
#include <unistd.h>

#define DEV_ADDR ((uintptr_t)268435456UL) // 0x1000_0000

static unsigned char *dev;
static size_t pg;
static volatile long reads, writes;
static int mode; // 0 ready, 1 timeout, 2 reread

static void fail(const char *msg) {
  ssize_t r = write(2, msg, strlen(msg));
  (void)r;
  _exit(4);
}

static void on_segv(int sig, siginfo_t *si, void *ctxp) {
  (void)sig;
  ucontext_t *uc = (ucontext_t *)ctxp;
  uintptr_t addr = (uintptr_t)si->si_addr;
  if (addr < (uintptr_t)dev || addr >= (uintptr_t)dev + pg) {
    fail("FAIL: access outside the device page\n");
  }
  size_t off = (size_t)(addr - (uintptr_t)dev);
  long is_write = (uc->uc_mcontext.gregs[REG_ERR] & 2) != 0;

  if (off == 0 && !is_write) {
    reads++;
    unsigned char v = 0;
    if (mode == 0) {
      v = 1;
    } else if (mode == 1) {
      v = 0;
    } else {
      v = (reads == 2) ? 1 : 0;
    }
    if (mprotect(dev, pg, PROT_READ | PROT_WRITE) != 0) fail("FAIL: mprotect rw\n");
    dev[0] = v;
  } else if (off == 4 && is_write) {
    writes++;
    if (mprotect(dev, pg, PROT_READ | PROT_WRITE) != 0) fail("FAIL: mprotect rw\n");
  } else {
    fail("FAIL: unexpected access to the device page (offset or direction)\n");
  }

  // Trap right after this one access, so the page can be re-armed.
  uc->uc_mcontext.gregs[REG_EFL] |= (greg_t)0x100;
}

static void on_trap(int sig, siginfo_t *si, void *ctxp) {
  (void)sig;
  (void)si;
  ucontext_t *uc = (ucontext_t *)ctxp;
  uc->uc_mcontext.gregs[REG_EFL] &= ~(greg_t)0x100;
  if (mprotect(dev, pg, PROT_NONE) != 0) fail("FAIL: mprotect none\n");
}

static int perms_of(void *addr, char out[5]) {
  FILE *f = fopen("/proc/self/maps", "r");
  if (!f) return 0;
  char line[512];
  unsigned long a, b;
  char p[8];
  while (fgets(line, sizeof line, f)) {
    if (sscanf(line, "%lx-%lx %4s", &a, &b, p) == 3) {
      if ((unsigned long)(uintptr_t)addr >= a && (unsigned long)(uintptr_t)addr < b) {
        memcpy(out, p, 5);
        fclose(f);
        return 1;
      }
    }
  }
  fclose(f);
  return 0;
}

int main(int argc, char **argv) {
  if (argc != 3 && argc != 4) {
    fprintf(stderr, "usage: device-harness <ready|timeout|reread> <image.raw> [dev_addr]\n");
    return 2;
  }
  if (strcmp(argv[1], "ready") == 0) mode = 0;
  else if (strcmp(argv[1], "timeout") == 0) mode = 1;
  else if (strcmp(argv[1], "reread") == 0) mode = 2;
  else {
    fprintf(stderr, "unknown mode '%s'\n", argv[1]);
    return 2;
  }

  uintptr_t dev_addr = DEV_ADDR;
  if (argc == 4) {
    char *end = NULL;
    unsigned long long v = strtoull(argv[3], &end, 0);
    if (end == argv[3] || *end != '\0' || v == 0 || (v & 0xfff) != 0) {
      fprintf(stderr, "device address '%s' must be a page-aligned number\n", argv[3]);
      return 2;
    }
    dev_addr = (uintptr_t)v;
  }

  FILE *f = fopen(argv[2], "rb");
  if (!f) { perror("open"); return 2; }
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

  pg = (size_t)sysconf(_SC_PAGESIZE);

  // The device page: at the address the loader chose, never executable.
  void *d = mmap((void *)dev_addr, pg, PROT_NONE,
                 MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
  if (d != (void *)dev_addr) {
    perror("mmap device page");
    return 2;
  }
  dev = (unsigned char *)d;

  // The code page: read+exec only, never writable.
  size_t map = (((size_t)n + pg - 1) / pg) * pg;
  void *mem = mmap(NULL, map, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  if (mem == MAP_FAILED) { perror("mmap"); return 2; }
  memcpy(mem, img, (size_t)n);
  if (mprotect(mem, map, PROT_READ | PROT_EXEC) != 0) { perror("mprotect code"); return 2; }

  char codePerms[5] = "????";
  if (!perms_of(mem, codePerms)) { fprintf(stderr, "cannot read code page permissions\n"); return 2; }
  if (strchr(codePerms, 'w')) {
    fprintf(stderr, "FAIL: code page is writable (%s)\n", codePerms);
    return 3;
  }
  if (!strchr(codePerms, 'x')) {
    fprintf(stderr, "FAIL: code page is not executable (%s)\n", codePerms);
    return 3;
  }

  struct sigaction sa;
  memset(&sa, 0, sizeof sa);
  sigemptyset(&sa.sa_mask);
  sa.sa_flags = SA_SIGINFO;
  sa.sa_sigaction = on_segv;
  if (sigaction(SIGSEGV, &sa, NULL) != 0) { perror("sigaction SEGV"); return 2; }
  sa.sa_sigaction = on_trap;
  if (sigaction(SIGTRAP, &sa, NULL) != 0) { perror("sigaction TRAP"); return 2; }

  // The handle is passed in rdi (the first integer argument register).
  long (*entry)(void *) = (long (*)(void *))mem;
  long result = entry((void *)dev);

  // The last access re-armed the page PROT_NONE; open it to read the result.
  if (mprotect(dev, pg, PROT_READ | PROT_WRITE) != 0) { perror("mprotect dev"); return 2; }
  char devPerms[5] = "????";
  if (!perms_of(dev, devPerms)) { fprintf(stderr, "cannot read device page permissions\n"); return 2; }
  if (strchr(devPerms, 'x')) {
    fprintf(stderr, "FAIL: device page is executable (%s)\n", devPerms);
    return 3;
  }

  printf("image_bytes=%ld result=%ld reads=%ld writes=%ld status=%u data4=%u data4_7=%u,%u,%u,%u dev_addr=%lx code_perms=%s dev_perms=%s\n",
         n, result, reads, writes, (unsigned)dev[0], (unsigned)dev[4],
         (unsigned)dev[4], (unsigned)dev[5], (unsigned)dev[6], (unsigned)dev[7],
         (unsigned long)dev_addr, codePerms, devPerms);
  return 0;
}
