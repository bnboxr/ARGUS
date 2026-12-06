#!/usr/bin/env bash
#
# The security chain of Phase I slice 2a, attacked one case at a time.
#
# Every case copies the good image, changes exactly one thing, boots it with the
# real run.sh, and asserts three things:
#   * run.sh exits non-zero            (a refused boot is never "success")
#   * the serial log names the code    (E_MANIFEST_ABSENT, E_SIG_INVALID, ...)
#   * the kernel never printed its banner (the refusal happened before handoff)
#
# The last one is the point: a loader that refuses *after* handing control to the
# kernel has already lost.

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
. "$ROOT/tests/lib.sh"

SIGN="${CARGO_TARGET_DIR:-$ROOT/target}/release/sign-manifest"
[ -x "$SIGN" ] || { printf 'FAIL: %s not built; run ./build.sh first\n' "$SIGN"; exit 1; }

KERNEL="$ROOT/dist/esp/ARGUS/SLOT/A/KERNEL.ELF"
CONFIG="$ROOT/dist/esp/ARGUS/BOOT.CFG"
INITRD="$ROOT/dist/esp/INITRD.BIN"
KEY="$ROOT/keys/test/manifest-key.pem"
OTHER_KEY="$ROOT/keys/test/other-key.pem"

WORK="$WORK_ROOT/manifest"
rm -rf "$WORK"
mkdir -p "$WORK"

# case <name> <expected-code>
# Runs in a directory prepared by the caller: $WORK/<name>/dist/argus-disk.img
case_run() {
    local name="$1" code="$2" dir="$WORK/$1"
    local status
    status="$(boot "$dir" "$name")"
    printf '\n\033[1m-- %s\033[0m\n' "$name"
    expect_nonzero "$status" "$name"
    expect_contains "$dir/$name.log" "code=$code" "$name"
    expect_absent "$dir/$name.log" "[ARGUS-KERNEL] stage=entry event=banner" "$name (kernel never ran)"
    show_evidence "$dir/$name.log" "stage=(manifest|floor|kernel-digest|config|initrd-digest|handoff).*(REFUSED|enforcing|enforced)" "$name"
    drop_image "$dir"
}

# fresh <name> -> prepares a scratch image, echoes the dir
fresh() {
    local dir="$WORK/$1"
    new_image "$dir" >/dev/null
    printf '%s\n' "$dir"
}

img() { printf '%s/dist/argus-disk.img\n' "$1"; }

# resign <out> [extra sign args...] — sign the real kernel/config with the test key
resign() {
    local out="$1"; shift
    "$SIGN" sign --kernel "$KERNEL" --config "$CONFIG" --initrd "$INITRD" \
        --slot A --security-version 2 --slot-generation 1 --manifest-version 1 \
        --min-loader-version 3 --issued-counter 1 \
        --key "$KEY" --out "$out" "$@" >/dev/null 2>&1
}

# resign_kernel <out> <kernel> — same, but signing a kernel that is not the one
# in dist/. Used by the "dies before M1" case, whose patched kernel has to pass
# the loader's kernel_digest check for the handoff to happen at all.
resign_kernel() {
    local out="$1" kernel="$2"
    "$SIGN" sign --kernel "$kernel" --config "$CONFIG" --initrd "$INITRD" \
        --slot A --security-version 2 --slot-generation 1 --manifest-version 1 \
        --min-loader-version 3 --issued-counter 1 \
        --key "$KEY" --out "$out" >/dev/null 2>&1
}

printf '\033[1m[manifest-tests] %s\033[0m\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"

# --- 1. manifest absent -----------------------------------------------------
d="$(fresh absent)"
mdel -i "$(img "$d")@@1M" ::/ARGUS/SLOT/A/ARGUS.MF
case_run absent E_MANIFEST_ABSENT

# --- 2. bad magic -----------------------------------------------------------
d="$(fresh badmagic)"
cp "$ROOT/dist/esp/ARGUS/SLOT/A/ARGUS.MF" "$WORK/badmagic.mf"
printf 'X' | dd of="$WORK/badmagic.mf" bs=1 seek=0 conv=notrunc status=none
put_file "$(img "$d")" "$WORK/badmagic.mf" ::/ARGUS/SLOT/A/ARGUS.MF
case_run badmagic E_MANIFEST_MAGIC

# --- 3. tampered payload_digest --------------------------------------------
# One bit flipped in the field that covers every other field. The signature is
# untouched and still valid over the *old* payload_digest, which is exactly why
# the loader checks the payload digest before it spends time on RSA.
d="$(fresh payloaddigest)"
cp "$ROOT/dist/esp/ARGUS/SLOT/A/ARGUS.MF" "$WORK/tampered.mf"
python3 - "$WORK/tampered.mf" <<'PY'
import sys
p = sys.argv[1]
b = bytearray(open(p, 'rb').read())
b[181] ^= 0x01          # first byte of payload_digest
open(p, 'wb').write(b)
PY
put_file "$(img "$d")" "$WORK/tampered.mf" ::/ARGUS/SLOT/A/ARGUS.MF
case_run payloaddigest E_MANIFEST_DIGEST

# --- 4. signature by a different key ---------------------------------------
# The manifest claims the *real* key id but is signed by the other test key, so
# the key-id check passes and the signature check is what has to catch it.
d="$(fresh wrongkey)"
resign "$WORK/wrongkey.mf" --key "$OTHER_KEY" --key-id-from "$KEY"
put_file "$(img "$d")" "$WORK/wrongkey.mf" ::/ARGUS/SLOT/A/ARGUS.MF
case_run wrongkey E_SIG_INVALID

# --- 5. unknown key id ------------------------------------------------------
d="$(fresh unknownkey)"
resign "$WORK/unknownkey.mf" --key "$OTHER_KEY"
put_file "$(img "$d")" "$WORK/unknownkey.mf" ::/ARGUS/SLOT/A/ARGUS.MF
case_run unknownkey E_KEY_UNKNOWN

# --- 6. slot mismatch -------------------------------------------------------
# A manifest signed for slot B is structurally invalid for a slot-A boot,
# however valid its signature is.
d="$(fresh slotmismatch)"
resign "$WORK/slotb.mf" --slot B
put_file "$(img "$d")" "$WORK/slotb.mf" ::/ARGUS/SLOT/A/ARGUS.MF
case_run slotmismatch E_SLOT_MISMATCH

# --- 7. security_version below the floor -----------------------------------
d="$(fresh rollback)"
resign "$WORK/old.mf" --security-version 1
put_file "$(img "$d")" "$WORK/old.mf" ::/ARGUS/SLOT/A/ARGUS.MF
"$SIGN" floor --floor 5 --seq 2 --out "$WORK/floor5.bin" >/dev/null
put_file "$(img "$d")" "$WORK/floor5.bin" ::/ARGUS/FLOOR
case_run rollback E_MANIFEST_ROLLBACK

# --- 8. kernel_digest mismatch ---------------------------------------------
# The kernel is signed, then one byte in the middle of it is flipped. The
# manifest is untouched, so this is the case the digest exists for.
d="$(fresh kerneldigest)"
cp "$KERNEL" "$WORK/kernel-flipped.elf"
python3 - "$WORK/kernel-flipped.elf" <<'PY'
import sys
p = sys.argv[1]
b = bytearray(open(p, 'rb').read())
b[len(b) // 2] ^= 0x01
open(p, 'wb').write(b)
PY
put_file "$(img "$d")" "$WORK/kernel-flipped.elf" ::/ARGUS/SLOT/A/KERNEL.ELF
case_run kerneldigest E_KERNEL_DIGEST

# --- 9. min_loader_version too high ----------------------------------------
d="$(fresh loaderold)"
resign "$WORK/future.mf" --min-loader-version 99
put_file "$(img "$d")" "$WORK/future.mf" ::/ARGUS/SLOT/A/ARGUS.MF
case_run loaderold E_LOADER_TOO_OLD

# --- 10. config tampered ----------------------------------------------------
# Same length, one value changed: the loader checks config_len first, so an
# appended line would stop at E_CONFIG_LEN and never reach the digest. This case
# is about the digest, so the tamper must keep the length identical.
d="$(fresh configdigest)"
python3 - "$CONFIG" "$WORK/boot-tampered.cfg" <<'PY'
import sys
src, out = sys.argv[1], sys.argv[2]
b = open(src, 'rb').read()
t = b.replace(b"console=serial", b"console=seriax")
assert len(t) == len(b) and t != b, "the config tamper must change bytes, not the length"
open(out, 'wb').write(t)
PY
put_file "$(img "$d")" "$WORK/boot-tampered.cfg" ::/ARGUS/BOOT.CFG
case_run configdigest E_CONFIG_DIGEST

# --- 11. a corrupt floor refuses rather than guessing -----------------------
d="$(fresh floorcorrupt)"
python3 - "$WORK/badfloor.bin" <<'PY'
import sys
# Our magic, bad CRC in both copies: the file exists but its value is unknown.
b = bytearray(4096)
b[0:8] = b"ARGFLR01"
b[2048:2056] = b"ARGFLR01"
open(sys.argv[1], 'wb').write(b)
PY
put_file "$(img "$d")" "$WORK/badfloor.bin" ::/ARGUS/FLOOR
case_run floorcorrupt E_FLOOR_CORRUPT

# --- 12. the kernel-written confirmation channel ---------------------------
# Two boots of the same image against the same NVRAM: lib.sh gives each case one
# varstore for all of its boots, which is the only way the channel can be
# observed at all.
#
#   boot 1  nothing in NVRAM -> event=absent; the kernel re-hashes its own image,
#           reaches M1 and writes ArgusBootConfirm itself (event=written).
#   boot 2  the loader reads the record back before it verifies the slot and all
#           eight match tests pass -> event=match, and the match is what feeds
#           the A/B state machine.
#
# The loader never writes the variable and never deletes it, so both lines are
# the kernel's own word. This is spec/boot-confirm-v1.md running, not a
# simulation of it.
printf '\n\033[1m-- the kernel writes the confirmation, the next boot matches it\033[0m\n'
d="$WORK/confirm-channel"
new_image "$d" >/dev/null
status1="$(boot "$d" first)"
status2="$(boot "$d" second)"
expect_status "$status1" 0 "boot 1"
expect_status "$status2" 0 "boot 2"
expect_contains "$d/first.log" "[ARGUS-AB] stage=confirm event=absent" "boot 1: NVRAM holds no record yet"
expect_contains "$d/first.log" "[ARGUS-KERNEL] stage=ready milestone=M1" "boot 1: the kernel reached M1"
expect_contains "$d/first.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 1: the kernel wrote the record"
expect_contains "$d/second.log" "[ARGUS-AB] stage=confirm event=match" "boot 2: the loader matched the kernel's record"
expect_absent   "$d/second.log" "[ARGUS-AB] stage=confirm event=absent" "boot 2: the record survived the power-off"
expect_contains "$d/second.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 2: the kernel wrote the next record"
expect_contains "$d/second.log" "prev_confirmed=1" "boot 2: the match fed the A/B state machine"
show_evidence "$d/second.log" "stage=confirm event=|stage=state event=transition" "confirmation channel"
drop_image "$d"

# --- 13. a kernel that dies before M1 leaves the floor unchanged ------------
# Only a kernel-written confirmation may move the floor. A kernel that stops
# before M1 writes nothing, and an unconfirmed boot is not evidence against the
# slot: the next boot must find the floor exactly where it was, must not raise
# it, and must not claim a rollback.
#
# The kernel is the real one with four bytes replaced at its entry point
# (cli; hlt; jmp -4), then re-signed with the test key: the loader's digest check
# passes, the handoff really happens, and the CPU stops on the kernel's first
# instruction. That is "died before M1", not "refused by the loader".
printf '\n\033[1m-- a kernel that dies before M1 leaves the floor unchanged\033[0m\n'
d="$WORK/dead-kernel"
new_image "$d" >/dev/null
python3 - "$KERNEL" "$WORK/dead-kernel.elf" <<'PY'
import struct, sys
src, out = sys.argv[1], sys.argv[2]
b = bytearray(open(src, 'rb').read())
assert b[:4] == b'\x7fELF' and b[4] == 2, "the kernel must be ELF64"
e_entry = struct.unpack_from('<Q', b, 24)[0]
e_phoff = struct.unpack_from('<Q', b, 32)[0]
e_phentsize, e_phnum = struct.unpack_from('<HH', b, 54)
at = None
for i in range(e_phnum):
    p = e_phoff + i * e_phentsize
    p_type = struct.unpack_from('<I', b, p)[0]
    p_offset, p_vaddr, _paddr, p_filesz = struct.unpack_from('<QQQQ', b, p + 8)
    if p_type == 1 and p_vaddr <= e_entry < p_vaddr + p_filesz:
        at = p_offset + (e_entry - p_vaddr)
        break
assert at is not None, "the entry point must lie inside a PT_LOAD segment"
# cli; hlt; jmp -4 — the first instruction the kernel executes stops the CPU.
b[at:at + 4] = b'\xfa\xf4\xeb\xfc'
open(out, 'wb').write(b)
PY
resign_kernel "$WORK/dead-kernel.mf" "$WORK/dead-kernel.elf"
put_file "$(img "$d")" "$WORK/dead-kernel.elf" ::/ARGUS/SLOT/A/KERNEL.ELF
put_file "$(img "$d")" "$WORK/dead-kernel.mf" ::/ARGUS/SLOT/A/ARGUS.MF
status1="$(boot "$d" dead1)"
status2="$(boot "$d" dead2)"
expect_nonzero "$status1" "boot 1"
expect_nonzero "$status2" "boot 2"
expect_contains "$d/dead1.log" "[ARGUS-LOADER] stage=handoff event=jump" "boot 1: the loader handed over"
expect_absent   "$d/dead1.log" "[ARGUS-KERNEL] stage=entry event=banner" "boot 1: the kernel died on its first instruction"
expect_absent   "$d/dead1.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 1: nothing was written"
expect_contains "$d/dead1.log" "[ARGUS-LOADER] stage=floor event=stable floor=1" "boot 1: the floor is still 1"
expect_absent   "$d/dead2.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 2: nothing was written"
expect_contains "$d/dead2.log" "[ARGUS-LOADER] stage=floor event=stable floor=1" "boot 2: the floor is still 1"
expect_absent   "$d/dead2.log" "[ARGUS-AB] stage=confirm event=match" "boot 2: there is no record to match"
expect_absent   "$d/dead2.log" "stage=floor event=raised" "boot 2: the floor did not rise"
expect_absent   "$d/dead2.log" "stage=rollback" "boot 2: no rollback was claimed"
expect_absent   "$d/dead2.log" "result=REFUSED" "boot 2: the slot was not refused"
floor1="$(grep -o 'stage=floor event=stable floor=[0-9]*' "$d/dead1.log" | head -1)"
floor2="$(grep -o 'stage=floor event=stable floor=[0-9]*' "$d/dead2.log" | head -1)"
if [ -n "$floor1" ] && [ "$floor1" = "$floor2" ]; then
    pass "both boots enforced the same floor: ${floor1##*=}"
else
    fail "the floor moved across a dead kernel: boot 1 \"$floor1\", boot 2 \"$floor2\""
fi
show_evidence "$d/dead2.log" "stage=(floor|handoff|confirm) " "dead kernel"
# The raw serial logs of both boots are the evidence the owner asked for; keep
# them where they survive the scratch directory.
mkdir -p "$ROOT/artifacts/phase1"
cp "$d/dead1.log" "$ROOT/artifacts/phase1/dead-kernel-boot1.log"
cp "$d/dead2.log" "$ROOT/artifacts/phase1/dead-kernel-boot2.log"
drop_image "$d"

summary "manifest-tests"
