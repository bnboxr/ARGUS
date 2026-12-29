// Test-only loader for ARGUS freestanding (raw) images that touch a device or
// a memory window. NOT part of the toolchain: the compiler itself never uses
// gcc, libc or a linker, and this harness is only how the execution proofs are
// run.
//
//   gcc -O2 -o device-harness device-harness.c
//   ./device-harness ready|timeout|reread image.raw [dev_addr]
//   ./device-harness window image.raw LEN [base_delta]
//
// Device modes: maps the device page (at 268435456 = 0x1000_0000 by default, or
// at the address given as the third argument), PROT_READ|PROT_WRITE and never
// executable, and arms it PROT_NONE. Every access to the page faults; the
// SIGSEGV handler answers the access (status reads see the scripted value) and
// sets TF, so the SIGTRAP handler re-arms the page right after that one
// instruction. That way every read and every write is counted exactly, and a
// STATUS value can change between two reads of the same driver run.
//
// Window mode (stage C, MEMORY-C-ATTACKS.md): the page is filled with 0xA5 and
// armed PROT_NONE, the window's base is passed in rdi and its length in rsi
// (base = dev_addr + base_delta, so an unaligned handle can be handed over),
// and the handler journals every access (offset, size, direction) and fails if
// any byte it touches lies at or beyond LEN. After the run the harness also
// checks that no byte outside [base_delta, base_delta + LEN) changed, so an
// access that starts inside the window and runs past its end is caught too.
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
#define WIN_FILL 0xA5

static unsigned char *dev;
static size_t pg;
static volatile long reads, writes;
static int mode; // 0 ready, 1 timeout, 2 reread
static int win_mode; // 1 = window mode (rdi base, rsi len)

// --- window mode state ------------------------------------------------------

static uintptr_t win_base;
static uint64_t win_len;
static long journal_n;
static struct {
  uint64_t off;
  unsigned size;
  int write;
} journal[64];
static char journal_text[1024];

// The callee-saved registers the image must hand back unchanged. volatile keeps
// it: only the trampoline below writes it, so the C side must not fold it away.
static volatile unsigned long win_clobbered;

extern long argus_call_win(void *entry, unsigned long base, unsigned long len);
__asm__(
  ".text\n"
  ".globl argus_call_win\n"
  ".type argus_call_win, @function\n"
  "argus_call_win:\n"
  "  push %rbp\n"
  "  push %rbx\n"
  "  push %r12\n"
  "  push %r13\n"
  "  push %r14\n"
  "  push %r15\n"
  "  push %rdi\n"   // entry
  "  push %rsi\n"   // base
  "  push %rdx\n"   // len
  // 9 pushes: rsp is 16-byte aligned here, as the ABI requires at a call.
  "  movabs $0x1111111111111111, %rbx\n"
  "  movabs $0x1212121212121212, %r12\n"
  "  movabs $0x1313131313131313, %r13\n"
  "  movabs $0x1414141414141414, %r14\n"
  "  movabs $0x1515151515151515, %r15\n"
  "  movabs $0x1616161616161616, %rbp\n"
  "  mov 8(%rsp), %rdi\n"   // base -> rdi (stage C loader contract)
  "  mov 0(%rsp), %rsi\n"   // len  -> rsi
  "  call *16(%rsp)\n"      // entry(base, len)
  "  mov %rax, %r10\n"      // keep the image's result
  "  xor %eax, %eax\n"      // build the clobber mask in rax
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
  "  mov %rax, win_clobbered(%rip)\n"
  "  mov %r10, %rax\n"     // the image's result is the return value
  "  add $24, %rsp\n"      // drop the three saved arguments
  "  pop %r15\n"
  "  pop %r14\n"
  "  pop %r13\n"
  "  pop %r12\n"
  "  pop %rbx\n"
  "  pop %rbp\n"
  "  ret\n"
  ".size argus_call_win, .-argus_call_win\n"
);

static void fail(const char *msg) {
  ssize_t r = write(2, msg, strlen(msg));
  (void)r;
  _exit(4);
}

/** The size of the memory access at `ip`, for the instructions ARGUS emits. */
static size_t access_size(unsigned char *ip) {
  if (ip[0] == 0x0f && ip[1] == 0xb6) return 1; // movzx eax, byte [r]
  if (ip[0] == 0x0f && ip[1] == 0xb7) return 2; // movzx eax, word [r]
  if (ip[0] == 0x66 && ip[1] == 0x89) return 2; // mov [r], ax
  if (ip[0] == 0x48 && ip[1] == 0x8b) return 8; // mov rax, [r]
  if (ip[0] == 0x48 && ip[1] == 0x89) return 8; // mov [r], rax
  if (ip[0] == 0x8b) return 4;                  // mov eax, [r]
  if (ip[0] == 0x89) return 4;                  // mov [r], eax
  if (ip[0] == 0x88) return 1;                  // mov [r], al
  fail("FAIL: unrecognised memory access instruction at the window page\n");
  return 0;
}

static void on_segv(int sig, siginfo_t *si, void *ctxp) {
  (void)sig;
  ucontext_t *uc = (ucontext_t *)ctxp;
  uintptr_t addr = (uintptr_t)si->si_addr;
  if (addr < (uintptr_t)dev || addr >= (uintptr_t)dev + pg) {
    fail("FAIL: access outside the device page\n");
  }

  if (win_mode) {
    // The window oracle: every access is journaled, and no byte it touches may
    // lie at or beyond the length the loader gave.
    if (addr < win_base) fail("FAIL: access before the window base\n");
    uintptr_t off = addr - win_base;
    if ((uint64_t)off >= win_len) fail("FAIL: access at or beyond the window length\n");
    size_t sz = access_size((unsigned char *)uc->uc_mcontext.gregs[REG_RIP]);
    if ((uint64_t)sz > win_len - (uint64_t)off) {
      fail("FAIL: access runs past the window length\n");
    }
    int is_write = (uc->uc_mcontext.gregs[REG_ERR] & 2) != 0;
    if (journal_n < 64) {
      journal[journal_n].off = (uint64_t)off;
      journal[journal_n].size = (unsigned)sz;
      journal[journal_n].write = is_write;
      journal_n++;
    }
    if (is_write) writes++;
    else reads++;
    if (mprotect(dev, pg, PROT_READ | PROT_WRITE) != 0) fail("FAIL: mprotect rw\n");
    uc->uc_mcontext.gregs[REG_EFL] |= (greg_t)0x100;
    return;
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

static void usage(void) {
  fprintf(stderr, "usage: device-harness <ready|timeout|reread> <image.raw> [dev_addr]\n");
  fprintf(stderr, "       device-harness window <image.raw> <len> [base_delta]\n");
}

int main(int argc, char **argv) {
  if (argc < 3) {
    usage();
    return 2;
  }
  const char *image_path = argv[2];
  uintptr_t dev_addr = DEV_ADDR;
  uint64_t wlen = 0;
  uintptr_t wdelta = 0;

  if (strcmp(argv[1], "window") == 0) {
    if (argc != 4 && argc != 5) {
      usage();
      return 2;
    }
    win_mode = 1;
    char *end = NULL;
    unsigned long long v = strtoull(argv[3], &end, 0);
    if (end == argv[3] || *end != '\0') {
      fprintf(stderr, "window length '%s' must be a number\n", argv[3]);
      return 2;
    }
    wlen = (uint64_t)v;
    if (argc == 5) {
      char *e2 = NULL;
      unsigned long long d = strtoull(argv[4], &e2, 0);
      if (e2 == argv[4] || *e2 != '\0' || d >= 4096) {
        fprintf(stderr, "base delta '%s' must be a number below the page size\n", argv[4]);
        return 2;
      }
      wdelta = (uintptr_t)d;
    }
  } else {
    if (strcmp(argv[1], "ready") == 0) mode = 0;
    else if (strcmp(argv[1], "timeout") == 0) mode = 1;
    else if (strcmp(argv[1], "reread") == 0) mode = 2;
    else {
      fprintf(stderr, "unknown mode '%s'\n", argv[1]);
      usage();
      return 2;
    }
    if (argc != 3 && argc != 4) {
      usage();
      return 2;
    }
    if (argc == 4) {
      char *end = NULL;
      unsigned long long v = strtoull(argv[3], &end, 0);
      if (end == argv[3] || *end != '\0' || v == 0 || (v & 0xfff) != 0) {
        fprintf(stderr, "device address '%s' must be a page-aligned number\n", argv[3]);
        return 2;
      }
      dev_addr = (uintptr_t)v;
    }
  }

  FILE *f = fopen(image_path, "rb");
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
  if (win_mode && wdelta + (uintptr_t)1 > pg) {
    fprintf(stderr, "base delta is outside the page\n");
    return 2;
  }

  // The device/window page: at the address the loader chose, never executable.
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

  long result;
  if (win_mode) {
    // Fill the page with the pattern, then arm it: every access faults, so the
    // journal sees each one and the pattern is the witness of what was touched.
    if (mprotect(dev, pg, PROT_READ | PROT_WRITE) != 0) { perror("mprotect fill"); return 2; }
    memset(dev, WIN_FILL, pg);
    if (mprotect(dev, pg, PROT_NONE) != 0) { perror("mprotect arm"); return 2; }
    win_base = dev_addr + wdelta;
    win_len = wlen;
    result = argus_call_win(mem, (unsigned long)win_base, (unsigned long)win_len);
    if (mprotect(dev, pg, PROT_READ | PROT_WRITE) != 0) { perror("mprotect dev"); return 2; }

    // No byte outside [base, base+len) may have changed, and every byte inside
    // that differs from the fill is a byte the program wrote.
    uintptr_t inside_hi = (wlen >= (uint64_t)(pg - wdelta)) ? pg : wdelta + (uintptr_t)wlen;
    long outside = 0;
    long changed = 0;
    for (size_t i = 0; i < pg; i++) {
      if (i >= wdelta && i < inside_hi) {
        if (dev[i] != WIN_FILL) changed++;
      } else if (dev[i] != WIN_FILL) {
        outside++;
      }
    }

    journal_text[0] = '\0';
    size_t jt = 0;
    for (long i = 0; i < journal_n && jt + 40 < sizeof journal_text; i++) {
      jt += (size_t)snprintf(journal_text + jt, sizeof journal_text - jt, "%s%llu:%u:%c",
                             i == 0 ? "" : "|", (unsigned long long)journal[i].off,
                             journal[i].size, journal[i].write ? 'W' : 'R');
    }
    if (journal_n == 0) snprintf(journal_text, sizeof journal_text, "-");

    char bytes_text[64];
    size_t bt = 0;
    for (size_t i = 0; i < 8 && wdelta + i < pg; i++) {
      bt += (size_t)snprintf(bytes_text + bt, sizeof bytes_text - bt, "%s%02x",
                             i == 0 ? "" : ",", (unsigned)dev[wdelta + i]);
    }

    char devPerms[5] = "????";
    if (!perms_of(dev, devPerms)) { fprintf(stderr, "cannot read window page permissions\n"); return 2; }
    if (strchr(devPerms, 'x')) {
      fprintf(stderr, "FAIL: window page is executable (%s)\n", devPerms);
      return 3;
    }

    printf("image_bytes=%ld result=%ld reads=%ld writes=%ld journal=%s changed=%ld outside=%s bytes=%s win_len=%llu base_delta=%lu callee_saved=%s mask=%lx code_perms=%s\n",
           n, result, reads, writes, journal_text, changed, outside == 0 ? "ok" : "touched",
           bytes_text, (unsigned long long)win_len, (unsigned long)wdelta,
           win_clobbered == 0 ? "ok" : "clobbered", win_clobbered, codePerms);
    if (outside != 0) {
      fprintf(stderr, "FAIL: %ld byte(s) outside the window changed\n", outside);
      return 3;
    }
    if (win_clobbered != 0) {
      fprintf(stderr,
              "FAIL: callee-saved registers changed across the call (mask 0x%lx:"
              " bit0 rbx, bit1 r12, bit2 r13, bit3 r14, bit4 r15, bit5 rbp)\n",
              win_clobbered);
      return 4;
    }
    return 0;
  }

  // The handle is passed in rdi (the first integer argument register).
  long (*entry)(void *) = (long (*)(void *))mem;
  result = entry((void *)dev);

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
