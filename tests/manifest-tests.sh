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

# resign_slot <out> <slot> <kernel> — sign a kernel for a named slot.
resign_slot() {
    local out="$1" slot="$2" kernel="$3"
    "$SIGN" sign --kernel "$kernel" --config "$CONFIG" --initrd "$INITRD" \
        --slot "$slot" --security-version 2 --slot-generation 1 --manifest-version 1 \
        --min-loader-version 3 --issued-counter 1 \
        --key "$KEY" --out "$out" >/dev/null 2>&1
}

# resign_kernel <out> <kernel> — same, but signing a kernel that is not the one
# in dist/. Used by the "dies before M1" cases, whose patched kernel has to pass
# the loader's kernel_digest check for the handoff to happen at all.
resign_kernel() { resign_slot "$1" A "$2"; }

# dead_kernel <out> — the real kernel with cli; hlt; jmp -4 at its entry point.
# The first instruction the kernel executes stops the CPU, so it dies before M1
# having written nothing. Re-sign it with resign_kernel/resign_slot and the
# loader's digest check passes: this is "died before M1", not "refused".
dead_kernel() {
    python3 - "$KERNEL" "$1" <<'PY'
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
}

# ab_meta <image> <args...> — write \ARGUS\AB.META into an image with
# tests/ab-meta.py, a second implementation of the format taken from the spec.
ab_meta() {
    local img="$1"; shift
    python3 "$ROOT/tests/ab-meta.py" write "$WORK/ab.meta.tmp" "$@" || return 1
    put_file "$img" "$WORK/ab.meta.tmp" ::/ARGUS/AB.META
}

# bootmenu_log <image> — skip the menu, so a boot reaches the loader in ~3 s
# instead of ~24 s. Nothing about the confirmation channel depends on the menu.
bootmenu_log() {
    printf 'log\n' > "$WORK/bootmenu.cfg"
    put_file "$1" "$WORK/bootmenu.cfg" ::/ARGUS/BOOTMENU.CFG
}

# assert_floor <image> <expected> <label> — read \ARGUS\FLOOR back off the image
# and compare the value the file carries, not a log line about it.
assert_floor() {
    local img="$1" want="$2" label="$3" got
    get_file "$img" ::/ARGUS/FLOOR "$WORK/floor.read" >/dev/null 2>&1
    got="$("$SIGN" floor-read --file "$WORK/floor.read" 2>/dev/null | awk -F= '$1=="floor"{print $2}')"
    if [ "$got" = "$want" ]; then
        pass "$label: floor=$got"
    else
        fail "$label: the floor on the medium is \"$got\", expected $want"
    fi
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

# --- 12. the confirmation promotes the candidate, and the floor follows -----
# Three boots of the same image against the same NVRAM: lib.sh gives each case
# one varstore for all of its boots, which is the only way the channel can be
# observed at all. The image carries a *candidate* — slot B is installed and
# CANDIDATE_READY — so the match has a transition to make. Without one this case
# passed on a log bit: it asserted that the match "fed the state machine" while
# nothing in the product build ever promoted anything.
#
#   boot 1  nothing in NVRAM -> event=absent; the loader counts the first
#           attempt (T4/W2) and hands over slot B; the kernel re-hashes its own
#           image, reaches M1 and writes ArgusBootConfirm itself (event=written).
#   boot 2  the loader reads the record back, all eight match tests pass, and the
#           match is consumed: T5+T6 promote slot B (stage=promote event=ok) and
#           the candidate's security_version is journalled in pending_floor.
#           This is the boot that promotes.
#   boot 3  the floor rises from that journal (stage=floor event=raised) and the
#           journal is cleared once the raise is durable. This is the boot that
#           raises it, and the two boots are the proof §8 is written around: a
#           power cut between them loses nothing.
#
# The loader never writes the variable and never deletes it, so every confirm
# line is the kernel's own word. This is spec/boot-confirm-v1.md running.
printf '\n\033[1m-- the confirmation promotes the candidate, the next boot raises the floor\033[0m\n'
d="$WORK/confirm-channel"
new_image "$d" >/dev/null
bootmenu_log "$(img "$d")"
ab_meta "$(img "$d")" --seq 42 --state CANDIDATE_READY --default A --last-good A \
    --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
status1="$(boot "$d" handover)"
status2="$(boot "$d" promote)"
status3="$(boot "$d" floor)"
expect_status "$status1" 0 "boot 1"
expect_status "$status2" 0 "boot 2"
expect_status "$status3" 0 "boot 3"
expect_contains "$d/handover.log" "[ARGUS-AB] stage=meta event=state state=CANDIDATE_READY default=A candidate=B" "boot 1: slot B is the candidate"
expect_contains "$d/handover.log" "[ARGUS-AB] stage=confirm event=absent" "boot 1: NVRAM holds no record yet"
expect_contains "$d/handover.log" "[ARGUS-KERNEL] stage=ready milestone=M1" "boot 1: the kernel reached M1"
expect_contains "$d/handover.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 1: the kernel wrote the record"
expect_contains "$d/handover.log" "[ARGUS-AB] stage=state event=transition from=CANDIDATE_READY to=CANDIDATE_TRYING" "boot 1: the attempt was counted"
expect_absent   "$d/handover.log" "stage=promote event=ok" "boot 1: no confirmation, no promotion"
expect_contains "$d/promote.log" "[ARGUS-AB] stage=confirm event=match" "boot 2: the loader matched the kernel's record"
expect_absent   "$d/promote.log" "[ARGUS-AB] stage=confirm event=absent" "boot 2: the record survived the power-off"
expect_contains "$d/promote.log" "[ARGUS-AB] stage=promote event=ok from=A to=B" "boot 2: the match was consumed — the candidate is the default slot"
expect_contains "$d/promote.log" "pending_floor=2" "boot 2: the candidate's security_version is journalled"
expect_absent   "$d/promote.log" "stage=floor event=raised" "boot 2: the boot that promotes does not raise the floor"
expect_contains "$d/promote.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 2: the kernel wrote the next record"
expect_contains "$d/promote.log" "prev_confirmed=1" "boot 2: the match fed the A/B state machine"
expect_contains "$d/floor.log" "[ARGUS-AB] stage=meta event=state state=STABLE default=B candidate=-" "boot 3: slot B is the stable slot"
expect_contains "$d/floor.log" "[ARGUS-AB] stage=floor event=raised from=1 to=2 trigger=pending_floor" "boot 3: the floor rose from the journal"
expect_contains "$d/floor.log" "[ARGUS-AB] stage=floor event=pending_cleared" "boot 3: the journal is cleared once the raise is durable"
expect_absent   "$d/floor.log" "stage=promote event=ok" "boot 3: there is nothing left to promote"
assert_floor "$(img "$d")" 2 "boot 3 raised the floor on the medium"
show_evidence "$d/promote.log" "stage=confirm event=|stage=promote|stage=state event=transition" "confirmation channel"
# The raw serial logs of the three boots are the evidence the owner asked for;
# keep them where they survive the scratch directory.
mkdir -p "$ROOT/artifacts/phase1"
cp "$d/handover.log" "$ROOT/artifacts/phase1/confirm-promotion-handover.log"
cp "$d/promote.log"  "$ROOT/artifacts/phase1/confirm-promotion-boot1.log"
cp "$d/floor.log"    "$ROOT/artifacts/phase1/confirm-promotion-boot2.log"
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
dead_kernel "$WORK/dead-kernel.elf"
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

# --- 14. a dead kernel before M1 promotes nothing ---------------------------
# The promotion must be the kernel's own word, so a kernel that dies before M1
# can never cause one. Slot B holds the dead kernel, re-signed for slot B so the
# digest check passes and the handoff really happens, and the record says B is
# the candidate: the loader counts the attempt, hands over, and the CPU stops.
# Nothing is written, so the next boot has no record to match. The state must
# stay CANDIDATE_TRYING on the old default, the floor must not move, and no
# promotion may appear on either boot.
printf '\n\033[1m-- a dead kernel before M1 promotes nothing\033[0m\n'
d="$WORK/dead-candidate"
new_image "$d" >/dev/null
bootmenu_log "$(img "$d")"
ab_meta "$(img "$d")" --seq 42 --state CANDIDATE_READY --default A --last-good A \
    --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
dead_kernel "$WORK/dead-candidate.elf"
resign_slot "$WORK/dead-candidate.mf" B "$WORK/dead-candidate.elf"
put_file "$(img "$d")" "$WORK/dead-candidate.elf" ::/ARGUS/SLOT/B/KERNEL.ELF
put_file "$(img "$d")" "$WORK/dead-candidate.mf" ::/ARGUS/SLOT/B/ARGUS.MF
status1="$(boot "$d" deadcand1)"
status2="$(boot "$d" deadcand2)"
expect_nonzero "$status1" "boot 1"
expect_nonzero "$status2" "boot 2"
expect_contains "$d/deadcand1.log" "[ARGUS-LOADER] stage=handoff event=jump" "boot 1: the candidate was handed over"
expect_absent   "$d/deadcand1.log" "[ARGUS-KERNEL] stage=entry event=banner" "boot 1: the kernel died on its first instruction"
expect_absent   "$d/deadcand1.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 1: nothing was written"
expect_contains "$d/deadcand1.log" "[ARGUS-AB] stage=state event=transition from=CANDIDATE_READY to=CANDIDATE_TRYING" "boot 1: the attempt was counted"
expect_absent   "$d/deadcand1.log" "stage=promote" "boot 1: nothing was promoted"
expect_contains "$d/deadcand2.log" "[ARGUS-AB] stage=meta event=state state=CANDIDATE_TRYING default=A candidate=B" "boot 2: the state did not move past CANDIDATE_TRYING"
expect_absent   "$d/deadcand2.log" "[ARGUS-AB] stage=confirm event=match" "boot 2: there is no record to match"
expect_absent   "$d/deadcand2.log" "stage=promote" "boot 2: nothing was promoted"
expect_absent   "$d/deadcand2.log" "stage=floor event=raised" "boot 2: the floor did not rise"
assert_floor "$(img "$d")" 1 "boot 2 left the floor where it was"
show_evidence "$d/deadcand2.log" "stage=(meta|confirm|promote|floor) " "dead kernel with a pending candidate"
mkdir -p "$ROOT/artifacts/phase1"
cp "$d/deadcand1.log" "$ROOT/artifacts/phase1/dead-candidate-boot1.log"
cp "$d/deadcand2.log" "$ROOT/artifacts/phase1/dead-candidate-boot2.log"
drop_image "$d"

# --- 15. a confirmation leaves ROLLBACK (T9) --------------------------------
# A rollback is not a dead end. The rollback boot still hands over the stable
# slot and that kernel still confirms it, and the boot after that must leave
# ROLLBACK rather than staying in it for ever — §5's T9. It is decided in RAM
# (the table gives it no write of its own) and the stable-boot commit W9 is what
# makes it durable, so the second boot must show both the confirm transition and
# the state the commit wrote.
printf '\n\033[1m-- a confirmation ends the rollback (T9) \033[0m\n'
d="$WORK/leave-rollback"
new_image "$d" >/dev/null
bootmenu_log "$(img "$d")"
ab_meta "$(img "$d")" --seq 42 --state ROLLBACK --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
status1="$(boot "$d" rb1)"
status2="$(boot "$d" rb2)"
status3="$(boot "$d" rb3)"
expect_status "$status1" 0 "boot 1"
expect_status "$status2" 0 "boot 2"
expect_status "$status3" 0 "boot 3"
expect_contains "$d/rb1.log" "[ARGUS-AB] stage=meta event=state state=ROLLBACK default=A" "boot 1: the record is in ROLLBACK"
expect_contains "$d/rb1.log" "[ARGUS-KERNEL] stage=confirm event=written" "boot 1: the rollback boot confirmed the stable slot"
expect_contains "$d/rb2.log" "[ARGUS-AB] stage=confirm event=match" "boot 2: the confirmation matched"
expect_contains "$d/rb2.log" "[ARGUS-AB] stage=state event=transition from=ROLLBACK to=STABLE trigger=confirm" "boot 2: T9 leaves the rollback"
expect_contains "$d/rb2.log" "from=ROLLBACK to=STABLE trigger=stable_boot" "boot 2: the stable-boot commit wrote the new state"
expect_contains "$d/rb3.log" "[ARGUS-AB] stage=meta event=state state=STABLE default=A" "boot 3: the record is STABLE"
expect_absent   "$d/rb3.log" "stage=rollback" "boot 3: the rollback is behind us"
show_evidence "$d/rb2.log" "stage=(confirm|state) " "a confirmation ends the rollback"
drop_image "$d"

summary "manifest-tests"
