#!/usr/bin/env bash
# Shared helpers for the ARGUS Phase I tests.
#
# Every test works the same way, which is the point: build a disk image that
# differs from the good one in exactly one way, boot it with the real `run.sh`,
# and assert on `run.sh`'s exit status plus named lines in the serial log. The
# verdict logic therefore lives in one place and is exercised by every test.
#
# Sourced, not executed. Expects ROOT to be set.

set -uo pipefail

# Tests must never touch the real dist/: a failing test that leaves a corrupted
# kernel in dist/ would make the next `./run.sh` lie about the build.
# Test scratch space lives outside /home on purpose: each case needs its own
# 16 MiB disk image, and /home is a 300 MB volume on the build machine. Only
# the logs are kept, and they are small.
WORK_ROOT="${ARGUS_TEST_WORK:-/opt/argus-test}"

# Timeout for one test boot. A boot now paints the EMBER menu, which costs ~19 s
# under QEMU's TCG emulation before the handoff (measured 2026-11-28:
# qemu_to_handoff_ms=24291); a refused boot still stops at ~3.4 s. 45 s is
# margin, not patience. A case that only needs the boot can put `log` in
# \ARGUS\BOOTMENU.CFG to skip the screen entirely.
TEST_TIMEOUT="${TEST_TIMEOUT:-45}"

# --- a scratch copy of the boot disk ---------------------------------------
# new_image <dir>  ->  echoes the image path
new_image() {
    local dir="$1"
    mkdir -p "$dir/dist"
    cp "$ROOT/dist/argus-disk.img" "$dir/dist/argus-disk.img"
    # run.sh reports build time from this file; copy it so the log is complete.
    [ -f "$ROOT/dist/build-timing.txt" ] && cp "$ROOT/dist/build-timing.txt" "$dir/dist/"
    # Reset the boot-time state a previous ./run.sh left behind. Every case must
    # start from the image *as built*: \ARGUS\FLOOR at its seeded value and no
    # \ARGUS\AB.META. Without this, a case inherits a floor of 2 from whatever was
    # booted last and refuses for the wrong reason — which is exactly the bug this
    # line fixes, observed once.
    #
    # The retired \ARGUS\CONFIRM marker file is gone from the boot path: the
    # confirmation is the ArgusBootConfirm UEFI variable, which lives in the
    # firmware's NVRAM, not on this disk image.
    MTOOLS_SKIP_CHECK=1 mdel -i "$dir/dist/argus-disk.img@@1M" ::/ARGUS/AB.META 2>/dev/null || true
    cp "$ROOT/dist/esp/ARGUS/FLOOR" "$dir/dist/floor.seed"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$dir/dist/argus-disk.img@@1M" "$dir/dist/floor.seed" ::/ARGUS/FLOOR
    printf '%s\n' "$dir/dist/argus-disk.img"
}

# put_kernel <image> <file> — replace \ARGUSKRN.ELF inside the image.
put_kernel() {
    local img="$1" file="$2"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$img@@1M" "$file" ::/ARGUS/SLOT/A/KERNEL.ELF
}

# remove_kernel <image> — delete \ARGUSKRN.ELF, for the "kernel missing" case.
remove_kernel() {
    local img="$1"
    MTOOLS_SKIP_CHECK=1 mdel -i "$img@@1M" ::/ARGUS/SLOT/A/KERNEL.ELF
}

# put_file <image> <file> <::/dest> — drop a file into the ESP inside the image.
# The @@1M offset is the partition start; mtools reads it as "skip 1 MiB".
put_file() {
    local img="$1" file="$2" dest="$3"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$img@@1M" "$file" "$dest"
}

# get_file <image> <::/src> <out> — read a file back out of the ESP.
get_file() {
    local img="$1" src="$2" out="$3"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$img@@1M" "$src" "$out"
}

# boot <dir> <logname> — boot that image with run.sh; echoes the exit status.
#
# The log goes to <dir>/<logname>.log and the exit status is returned, so the
# caller asserts on both without re-implementing the verdict.
# Each case gets its own NVRAM, kept across the boots of that case and no
# further: the kernel writes ArgusBootConfirm at M1 and the *next* boot's loader
# reads it, so a case that boots twice in the same directory is exercising the
# real channel — and a case must never inherit another case's variable.
boot() {
    local dir="$1" logname="$2" status size attempt
    status="$(boot_once "$dir" "$logname")"
    # A log under 300 bytes means the firmware never reached the loader: OVMF hung
    # in BDS before ARGUS ran, so the attempt says nothing about the image under
    # test. Measured on the team host 2026-12-21: about 4 boots in 10 hang this
    # way, so one retry is not enough; retry until a boot gets past firmware, up
    # to 5 attempts, and judge the last one if every attempt hung.
    attempt=1
    while :; do
        size=0
        [ -f "$dir/$logname.log" ] && size="$(wc -c < "$dir/$logname.log")"
        [ "$size" -ge 300 ] && break
        [ "$attempt" -ge 5 ] && break
        attempt=$((attempt + 1))
        printf '[lib] boot %s: log is %s bytes (firmware never reached the loader) — attempt %d\n' "$logname" "$size" "$attempt" >&2
        status="$(boot_once "$dir" "$logname")"
    done
    printf '%s\n' "$status"
}

# boot_once <dir> <logname> — one boot; echoes the exit status.
boot_once() {
    local dir="$1" logname="$2"
    ARGUS_DIST="$dir/dist" \
    ARGUS_LOG="$dir/$logname.log" \
    ARGUS_VARS="$dir/OVMF_VARS.fd" \
    BOOT_TIMEOUT="$TEST_TIMEOUT" \
    "$ROOT/run.sh" > "$dir/$logname.stdout" 2>&1
    printf '%s\n' "$?"
}

# drop_image <dir> — delete the 16 MiB image once its boot has been recorded.
# The log is the evidence; the image is not worth the disk.
drop_image() {
    rm -f "$1/dist/argus-disk.img"
}

# --- assertions ------------------------------------------------------------
TESTS_FAILED=0

pass() { printf '\033[1;32mPASS\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31mFAIL\033[0m %s\n' "$*"; TESTS_FAILED=1; }

# expect_contains <log> <literal> <label>
expect_contains() {
    if grep -qF "$2" "$1"; then
        pass "$3: found \"$2\""
    else
        fail "$3: \"$2\" missing from $1"
    fi
}

# expect_absent <log> <literal> <label>
expect_absent() {
    if grep -qF "$2" "$1"; then
        fail "$3: \"$2\" should not appear in $1"
    else
        pass "$3: \"$2\" correctly absent"
    fi
}

# expect_status <actual> <expected> <label>
expect_status() {
    if [ "$1" -eq "$2" ]; then
        pass "$3: exit status $1"
    else
        fail "$3: exit status $1, expected $2"
    fi
}

# expect_nonzero <actual> <label>
expect_nonzero() {
    if [ "$1" -ne 0 ]; then
        pass "$2: exit status $1 (non-zero, as required)"
    else
        fail "$2: exit status 0 — a broken boot was reported as success"
    fi
}

# show_evidence <log> <grep-pattern> <label> — print the lines that prove it.
show_evidence() {
    printf '      evidence (%s):\n' "$3"
    grep -E "$2" "$1" | sed 's/^/        /' | head -8
}

summary() {
    printf '\n'
    if [ "$TESTS_FAILED" -ne 0 ]; then
        printf '\033[1;31m%s: FAILED\033[0m\n' "$1"
        return 1
    fi
    printf '\033[1;32m%s: PASSED\033[0m\n' "$1"
    return 0
}
