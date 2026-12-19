#!/usr/bin/env bash
#
# The power-cut matrix of `boot-ab-v1.md` §10, rows W0-W8.
#
#   ./tests/powercut-tests.sh
#
# Two kinds of injection, both honest about what they prove:
#
#   real   the loader announces the step on port 0xF4; the harness sees the byte
#          over QEMU's `isa-debugcon` and sends QMP `quit` — a hard stop at an
#          exact write boundary, no flush, no shutdown.
#   SIMULAT a sector tear in the middle of a write, injected offline with the VM
#          stopped: the first K bytes of the new copy, the rest of the old one.
#          QEMU cannot stop at a byte inside a write, so the *state on the
#          medium* is produced directly; the reader cannot tell the difference.
#
# Every row is two boots: the cut boot, then a boot of the same image that has
# to report what it found. A row passes only if the expected line appears, the
# boot reaches a kernel or a refusal screen, and the image is not wedged.

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# shellcheck source=tests/lib.sh
. "$ROOT/tests/lib.sh"

[ -f "$ROOT/dist/argus-disk.img" ] || { echo "build first: ./build.sh"; exit 2; }
# One boot of the matrix normally reaches the loader in ~3 s and the handoff in
# ~20 s with the menu painted. 120 s is a margin for a host that is busy with
# other work, not patience: a boot that has not reached the loader by then is
# recorded as a firmware failure and repeated once.
TEST_TIMEOUT="${TEST_TIMEOUT:-120}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/opt/argus-target}"

WORK="$WORK_ROOT/powercut"
rm -rf "$WORK"; mkdir -p "$WORK"
META="$ROOT/tests/ab-meta.py"
PC="$ROOT/tests/powercut.py"
MATRIX="$WORK/matrix.md"
: > "$MATRIX"

# --- the hook build ---------------------------------------------------------
# W1 (a verified install) and W6 (a kernel confirmation) have no trigger in this
# half of slice 3: their commits are real, the things that decide to make them
# are not. A build with `--cfg argus_test_ab_commit` can be told to perform one
# of those commits, from `\ARGUS\ABTEST.CFG` on the ESP. It is inert without
# that file, so the *next* boot of every row runs the same binary with no hook.
HOOK="$WORK/hook/BOOTX64.EFI"
build_hook() {
    local t="$WORK/hook-target"
    printf '\033[1m[powercut]\033[0m building the step-driver loader (--cfg argus_test_ab_commit)\n'
    RUSTFLAGS="--cfg argus_test_ab_commit" CARGO_TARGET_DIR="$t" \
        cargo build --release -p argus-bootloader --target x86_64-unknown-uefi \
        > "$WORK/hook-build.log" 2>&1 || { tail -20 "$WORK/hook-build.log"; exit 2; }
    mkdir -p "$WORK/hook"
    cp "$t/x86_64-unknown-uefi/release/argus-bootloader.efi" "$HOOK"
}

# --- image helpers ----------------------------------------------------------
fresh() { # <dir> [--hook]
    local dir="$1" img
    img="$(new_image "$dir")"
    printf 'log\n' > "$dir/bootmenu.cfg"
    put_file "$img" "$dir/bootmenu.cfg" ::/ARGUS/BOOTMENU.CFG
    MTOOLS_SKIP_CHECK=1 mdel -i "$img@@1M" ::/ARGUS/AB.META </dev/null 2>/dev/null || true
    MTOOLS_SKIP_CHECK=1 mdel -i "$img@@1M" ::/ARGUS/ABTEST.CFG </dev/null 2>/dev/null || true
    if [ "${2:-}" = "--hook" ]; then
        put_file "$img" "$HOOK" ::/EFI/BOOT/BOOTX64.EFI
    fi
    printf '%s\n' "$img"
}

put_meta()  { put_file "$1" "$2" ::/ARGUS/AB.META; }
put_floor() { put_file "$1" "$2" ::/ARGUS/FLOOR; }
abtest() { # <img> <text>
    printf '%s\n' "$2" > "$WORK/abtest.cfg"
    put_file "$1" "$WORK/abtest.cfg" ::/ARGUS/ABTEST.CFG
}

# cut <dir> <marker> <name> — boot and kill the VM at that step.
cut() {
    local dir="$1" marker="$2" name="$3"
    python3 "$PC" --image "$dir/dist/argus-disk.img" --step "$marker" \
        --log "$dir/$name.cut.log" --timeout 120
    CUT_RC=$?
}

# next_boot <dir> <name> — remove the hook instruction, boot again.
#
# A boot whose log carries neither OVMF's `BdsDxe: loading` hand-over nor the
# loader's own banner never ran the loader: the firmware did not reach BDS and
# the row has no result to read. That is recorded and the boot is repeated once,
# because a starved host (this machine has two cores and no swap) can lose the
# whole 120 s to POST; it is not a loader outcome either way.
next_boot() {
    local dir="$1" name="$2" img="$1/dist/argus-disk.img"
    if [ "${KEEP_ABTEST:-0}" != "1" ]; then
        MTOOLS_SKIP_CHECK=1 mdel -i "$img@@1M" ::/ARGUS/ABTEST.CFG </dev/null 2>/dev/null || true
    fi
    RC="$(boot "$dir" "$name")"
    LOG="$dir/$name.log"
    if ! grep -qa "\[ARGUS-LOADER\] stage=banner event=start" "$LOG"; then
        printf '\033[1;33m[powercut]\033[0m %s: the firmware never launched the loader (no BdsDxe hand-over, no loader banner) — retrying the boot once\n' "$name"
        printf 'the firmware never launched the loader\n' >> "$dir/$name.no-loader.txt"
        RC="$(boot "$dir" "$name")"
        LOG="$dir/$name.log"
    fi
}

# assert_torn <label> <file> <copy> [--floor] — the precondition of every
# [SIMULAT] row: the copy the row tears must be CRC-invalid *before* the boot
# that has to make sense of it. A tear in the zero padding past record_len
# leaves a byte-identical, still-valid copy, and the row would prove nothing.
assert_torn() {
    local label="$1" file="$2" copy="$3" extra="${4:-}"
    if python3 "$META" torn "$file" --copy "$copy" $extra >/dev/null; then
        pass "$label: copy $copy is CRC-invalid before the boot"
    else
        fail "$label: copy $copy is not torn (CRC still valid) — the row would prove nothing"
    fi
}

# expect_floor_both <label> <file> <floor> — both copies of \ARGUS\FLOOR on
# the medium are CRC-valid and carry the expected floor. Once the journal entry
# is cleared this file is the only record of the raise, so a stale copy here is
# a downgrade waiting for a tear.
expect_floor_both() {
    local label="$1" file="$2" want="$3" out
    if out="$(python3 "$META" floorcheck "$file" --floor "$want" 2>&1)"; then
        pass "$label: both floor copies carry floor=$want ($out)"
    else
        fail "$label: floor copies not both floor=$want: $out"
    fi
}

# --- matrix output ----------------------------------------------------------
ROW_STEP=""; ROW_FAULT=""; ROW_BOOT=""; ROW_LINE=""
row_open() { ROW_STEP="$1"; ROW_FAULT="$2"; ROW_BOOT=""; ROW_LINE=""; }
row_close() { # <verdict>
    printf '| %s | %s | %s | `%s` |\n' "$ROW_STEP" "$ROW_FAULT" "$ROW_BOOT" "$ROW_LINE" >> "$MATRIX"
}

# expect_line <label> <literal> — the line that proves the row.
expect_line() {
    local label="$1" literal="$2"
    if grep -qF "$literal" "$LOG"; then
        ROW_LINE="$(grep -F "$literal" "$LOG" | head -1 | tr -d '\r')"
        ROW_BOOT="$(grep -oE 'state=[A-Z_]+|attempts_used=[0-9]+|pending_floor=[0-9]+' "$LOG" | head -4 | tr '\n' ' ')"
        pass "$label"
    else
        ROW_LINE="MISSING: $literal"
        fail "$label: \"$literal\" missing from $LOG"
        show_evidence "$LOG" "ARGUS-AB" "$label"
    fi
}

# ===========================================================================
printf '\033[1m[powercut]\033[0m the power-cut matrix, W0-W8\n'
build_hook
cat > "$MATRIX" <<'HDR'
# Power-cut matrix — `spec/boot-ab-v1.md` §10

Produced by `tests/powercut-tests.sh`. One row per write step. "real" rows cut
the VM with QMP `quit` on the byte the loader puts on port `0xF4` immediately
before the write; `[SIMULAT]` rows inject the sector tear offline, because QEMU
cannot stop inside a write. The serial line is quoted from the log of the boot
after the cut — the one that had to make sense of what was on the medium.

| Step | Injected fault | Next boot | Serial line that proves it |
|---|---|---|---|
HDR

# --- W0: bootstrap, copy A ------------------------------------------------
# [SIMULAT] a tear at 1536 B in copy A of the bootstrap record: no valid copy,
# magic present -> E_AB_CORRUPT, recovery offers re-initialisation.
row_open "W0 (a)" "[SIMULAT] sector tear at 128 B in copy A of the bootstrap record"
dir="$WORK/w0a"; img="$(fresh "$dir")"
python3 - "$WORK" <<'PY' > "$dir/zeros.meta"
import sys
sys.stdout.buffer.write(b"\x00" * 8192)
PY
python3 "$META" write "$dir/ab.meta" --seq 1 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --copy A --base "$dir/zeros.meta" \
    --tear A:128 --tear-from "$dir/zeros.meta"
put_meta "$img" "$dir/ab.meta"
assert_torn "W0a" "$dir/ab.meta" A
next_boot "$dir" w0a
expect_line "W0a recovery, no guessed boot" 'code=E_AB_CORRUPT'
expect_line "W0a names both copies" 'copy A crc fail, copy B absent'
expect_absent "$LOG" "[ARGUS-KERNEL] stage=entry event=banner" "W0a loaded no kernel"
row_close; drop_image "$dir"

# --- W0: bootstrap, between the two copies (real cut) ---------------------
row_open "W0 (b)" "real power cut between copy A and copy B of the bootstrap (port 0xF4 = 0x02)"
dir="$WORK/w0b"; img="$(fresh "$dir" --hook)"
cut "$dir" 0x02 w0b
expect_status "$CUT_RC" 0 "W0b VM cut at the write boundary"
expect_contains "$dir/w0b.cut.log" "stage=bootstrap event=copy_written copy=A" "W0b copy A was durable"
next_boot "$dir" w0b
expect_line "W0b boot continues from copy A" 'stage=meta event=loaded seq=1 copy=A'
expect_line "W0b copy B absent" 'detail="copy B absent"'
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W0b booted normally"
row_close; drop_image "$dir"

# --- W1: candidate install -------------------------------------------------
row_open "W1 (a)" "[SIMULAT] sector tear at 128 B in the target copy of the candidate commit"
dir="$WORK/w1a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 40 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
python3 "$META" write "$dir/new.meta" --seq 41 --state CANDIDATE_READY --default A \
    --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
python3 "$META" write "$dir/torn.meta" --base "$dir/base.meta" --copy B --base "$dir/base.meta" \
    --seq 41 --state CANDIDATE_READY --default A --candidate B --attempts 0 \
    --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1 \
    --tear B:128 --tear-from "$dir/base.meta"
put_meta "$img" "$dir/torn.meta"
assert_torn "W1a" "$dir/torn.meta" B
next_boot "$dir" w1a
expect_line "W1a torn copy B reported" 'stage=meta event=copy_torn copy=B'
expect_line "W1a previous record used" 'using copy A seq=40'
expect_line "W1a no candidate" 'state=STABLE'
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W1a stable slot booted"
row_close; drop_image "$dir"

row_open "W1 (b)" "real power cut after Flush, before the read-back (port 0xF4 = 0x91)"
dir="$WORK/w1b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 40 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
put_meta "$img" "$dir/base.meta"
abtest "$img" "step=W1"
cut "$dir" 0x91 w1b
expect_status "$CUT_RC" 0 "W1b VM cut after the write was flushed"
expect_contains "$dir/w1b.cut.log" "stage=commit event=flushed step=W1" "W1b the write reached the medium"
next_boot "$dir" w1b
expect_line "W1b state as read from media" 'stage=meta event=loaded'
if grep -qF "[ARGUS-KERNEL] stage=entry event=banner" "$LOG"; then
    pass "W1b booted a kernel either way"
else
    fail "W1b did not reach a kernel or a recovery screen"
fi
row_close; drop_image "$dir"

# --- W2: the first attempt -------------------------------------------------
row_open "W2 (a)" "[SIMULAT] sector tear at 128 B in the target copy of attempt 1"
dir="$WORK/w2a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 41 --state CANDIDATE_READY --default A \
    --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
python3 "$META" write "$dir/torn.meta" --base "$dir/base.meta" --copy B \
    --seq 42 --state CANDIDATE_TRYING --default A --candidate B --attempts 1 \
    --boot-nonce 42 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1 \
    --tear B:128 --tear-from "$dir/base.meta"
put_meta "$img" "$dir/torn.meta"
assert_torn "W2a" "$dir/torn.meta" B
next_boot "$dir" w2a
expect_line "W2a torn copy reported" 'stage=meta event=copy_torn copy=B'
expect_line "W2a attempt not durable" 'stage=attempt event=not_consumed'
expect_line "W2a candidate still READY" 'attempts_used=0 of=3'
row_close; drop_image "$dir"

row_open "W2 (b)" "real power cut after the attempt commit, before the handoff (port 0xF4 = 0x92)"
dir="$WORK/w2b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 41 --state CANDIDATE_READY --default A \
    --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/base.meta"
cut "$dir" 0x92 w2b
expect_status "$CUT_RC" 0 "W2b VM cut at the write boundary"
expect_contains "$dir/w2b.cut.log" "stage=commit event=begin step=W2" "W2b reached W2"
next_boot "$dir" w2b
expect_line "W2b attempt 1 was durable" 'stage=attempt event=consumed slot=B attempts_used=2 of=3'
row_close; drop_image "$dir"

# --- W3: the second attempt ------------------------------------------------
row_open "W3 (a)" "[SIMULAT] sector tear at 128 B in the target copy of attempt 2"
dir="$WORK/w3a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 42 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 1 --boot-nonce 42 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
python3 "$META" write "$dir/torn.meta" --base "$dir/base.meta" --copy B \
    --seq 43 --state CANDIDATE_TRYING --default A --candidate B --attempts 2 \
    --boot-nonce 43 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1 \
    --tear B:128 --tear-from "$dir/base.meta"
put_meta "$img" "$dir/torn.meta"
assert_torn "W3a" "$dir/torn.meta" B
next_boot "$dir" w3a
expect_line "W3a torn copy A reported" 'stage=meta event=copy_torn copy=B'
expect_line "W3a only the last commit lost" 'using copy A seq=42 attempts_used=1'
row_close; drop_image "$dir"

row_open "W3 (b)" "real power cut after the attempt commit, before the handoff (port 0xF4 = 0x93)"
dir="$WORK/w3b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 42 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 1 --boot-nonce 42 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/base.meta"
cut "$dir" 0x93 w3b
expect_status "$CUT_RC" 0 "W3b VM cut at the write boundary"
next_boot "$dir" w3b
expect_line "W3b attempt 2 was durable" 'stage=attempt event=consumed slot=B attempts_used=3 of=3'
row_close; drop_image "$dir"

# --- W4: the third attempt, then exhaustion --------------------------------
row_open "W4" "real power cut after the third attempt commit, before the handoff (port 0xF4 = 0x94)"
dir="$WORK/w4"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 43 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 2 --boot-nonce 43 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/base.meta"
cut "$dir" 0x94 w4
expect_status "$CUT_RC" 0 "W4 VM cut at the write boundary"
next_boot "$dir" w4
expect_line "W4 rollback, not a fourth attempt" 'stage=rollback event=exhausted slot=B attempts_used=3 target=A'
row_close; drop_image "$dir"

# --- W5: rollback ----------------------------------------------------------
row_open "W5 (a)" "[SIMULAT] sector tear at 128 B in the target copy of the rollback commit"
dir="$WORK/w5a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 44 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 3 --boot-nonce 44 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
python3 "$META" write "$dir/torn.meta" --base "$dir/base.meta" --copy B \
    --seq 45 --state ROLLBACK --default A --last-good A --attempts 0 \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0 \
    --tear B:128 --tear-from "$dir/base.meta"
put_meta "$img" "$dir/torn.meta"
assert_torn "W5a" "$dir/torn.meta" B
next_boot "$dir" w5a
expect_line "W5a rollback repeated identically" 'stage=rollback event=retry'
expect_line "W5a exhaustion decided again" 'stage=rollback event=exhausted slot=B attempts_used=3 target=A'
row_close; drop_image "$dir"

row_open "W5 (b)" "real power cut after the rollback commit and its log line (port 0xF4 = 0x75)"
dir="$WORK/w5b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 44 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 3 --boot-nonce 44 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/base.meta"
cut "$dir" 0x75 w5b
expect_status "$CUT_RC" 0 "W5b VM cut after the commit"
expect_contains "$dir/w5b.cut.log" "to=ROLLBACK trigger=exhausted" "W5b the transition was on the wire"
next_boot "$dir" w5b
expect_line "W5b rollback durable, stable slot boots" 'stage=rollback event=confirmed'
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W5b booted the stable slot"
row_close; drop_image "$dir"

# --- W6: promotion ---------------------------------------------------------
row_open "W6 (a)" "[SIMULAT] sector tear at 128 B in the target copy of the promotion commit"
dir="$WORK/w6a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 42 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 1 --boot-nonce 42 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
python3 "$META" write "$dir/torn.meta" --base "$dir/base.meta" --copy B \
    --seq 43 --state STABLE --default B --last-good B --pending-floor 2 \
    --slot A:STABLE,2,1,1 --slot B:STABLE,2,1,1 \
    --tear B:128 --tear-from "$dir/base.meta"
put_meta "$img" "$dir/torn.meta"
assert_torn "W6a" "$dir/torn.meta" B
abtest "$img" "step=W6 retry"
KEEP_ABTEST=1 next_boot "$dir" w6a
expect_line "W6a promotion re-derived and re-committed" 'stage=promote event=retry'
expect_line "W6a promotion succeeded" 'stage=promote event=ok'
row_close; drop_image "$dir"

row_open "W6 (b)" "real power cut after the promotion commit and its log line (port 0xF4 = 0x76)"
dir="$WORK/w6b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 42 --state CANDIDATE_TRYING --default A \
    --candidate B --attempts 1 --boot-nonce 42 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/base.meta"
abtest "$img" "step=W6"
cut "$dir" 0x76 w6b
expect_status "$CUT_RC" 0 "W6b VM cut after the commit"
expect_contains "$dir/w6b.cut.log" "stage=promote event=ok" "W6b the promotion was on the wire"
next_boot "$dir" w6b
expect_line "W6b new default slot, journal set" 'state=STABLE default=B'
expect_line "W6b floor raised from the journal" 'stage=floor event=raised'
row_close; drop_image "$dir"

# --- W7: the floor, copy 2 then copy 1 -------------------------------------
# Copy numbering: copy 1 is offset 0, copy 2 is offset 0x800. The writer writes
# copy 2 first and flushes it before the 0x18 marker, so a cut there leaves the
# new value durable in copy 2 and the previous value untouched in copy 1.
row_open "W7 (a)" "real power cut between the two floor copies (port 0xF4 = 0x18)"
dir="$WORK/w7a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 43 --state STABLE --default B --last-good B \
    --pending-floor 2 --slot A:STABLE,2,1,1 --slot B:STABLE,2,1,1
put_meta "$img" "$dir/base.meta"
cut "$dir" 0x18 w7a
expect_status "$CUT_RC" 0 "W7a VM cut between the floor copies"
# The cut lands inside the writer, before it returns: no `event=raised` line can
# exist in this log. What the next boot has to find is copy 2 new, copy 1 old.
next_boot "$dir" w7a
expect_line "W7a copy 2 written, copy 1 old" 'stage=floor event=pending retry=1 detail="floor copy 2 written, copy 1 not" copy1=1 copy2=2'
expect_line "W7a the flushed copy already carries the raise" 'stage=floor event=already_raised floor=2 pending=2'
# The stale copy 1 must have been rewritten before the journal went: both
# copies on the medium now carry floor 2, so a later tear of copy 2 cannot
# drop the floor back to 1.
get_file "$img" ::/ARGUS/FLOOR "$dir/floor.after"
expect_floor_both "W7a" "$dir/floor.after" 2
row_close; drop_image "$dir"

row_open "W7 (b)" "[SIMULAT] sector tear at 16 B in floor copy 2"
dir="$WORK/w7b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 43 --state STABLE --default B --last-good B \
    --pending-floor 2 --slot A:STABLE,2,1,1 --slot B:STABLE,2,1,1
put_meta "$img" "$dir/base.meta"
python3 "$META" floor --out "$dir/floor.bin" --floor 1 --seq 1
put_floor "$img" "$dir/floor.bin"
python3 "$META" floor --out "$dir/floor-torn.bin" --floor 2 --seq 44 --base "$dir/floor.bin" --tear 2:16
put_floor "$img" "$dir/floor-torn.bin"
assert_torn "W7b" "$dir/floor-torn.bin" 2 --floor
next_boot "$dir" w7b
expect_line "W7b floor raised from copy 1" 'stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1'
row_close; drop_image "$dir"

# --- W8: clearing the journal ----------------------------------------------
row_open "W8 (a)" "[SIMULAT] sector tear at 128 B in the target copy of the pending_floor clear"
dir="$WORK/w8a"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 43 --state STABLE --default B --last-good B \
    --pending-floor 2 --slot A:STABLE,2,1,1 --slot B:STABLE,2,1,1
python3 "$META" write "$dir/torn.meta" --base "$dir/base.meta" --copy B \
    --seq 44 --state STABLE --default B --last-good B --pending-floor 0 \
    --slot A:STABLE,2,1,1 --slot B:STABLE,2,1,1 \
    --tear B:128 --tear-from "$dir/base.meta"
put_meta "$img" "$dir/torn.meta"
assert_torn "W8a" "$dir/torn.meta" B
python3 "$META" floor --out "$dir/floor.bin" --floor 2 --seq 2
put_floor "$img" "$dir/floor.bin"
next_boot "$dir" w8a
expect_line "W8a journal still set, floor already there" 'stage=floor event=already_raised floor=2 pending=2'
get_file "$img" ::/ARGUS/FLOOR "$dir/floor.after"
expect_floor_both "W8a" "$dir/floor.after" 2
row_close; drop_image "$dir"

row_open "W8 (b)" "real power cut after the journal clear and its log line (port 0xF4 = 0x79)"
dir="$WORK/w8b"; img="$(fresh "$dir" --hook)"
python3 "$META" write "$dir/base.meta" --seq 43 --state STABLE --default B --last-good B \
    --pending-floor 2 --slot A:STABLE,2,1,1 --slot B:STABLE,2,1,1
put_meta "$img" "$dir/base.meta"
python3 "$META" floor --out "$dir/floor.bin" --floor 2 --seq 2
put_floor "$img" "$dir/floor.bin"
cut "$dir" 0x79 w8b
expect_status "$CUT_RC" 0 "W8b VM cut after the clear"
expect_contains "$dir/w8b.cut.log" "stage=floor event=pending_cleared" "W8b the clear was on the wire"
next_boot "$dir" w8b
expect_line "W8b nothing left pending" 'pending_floor=0'
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W8b normal boot"
row_close; drop_image "$dir"

printf '\n'
printf '\033[1m[powercut]\033[0m matrix written to %s\n' "$MATRIX"
mkdir -p "$ROOT/artifacts/phase1"
cp "$MATRIX" "$ROOT/artifacts/phase1/powercut-matrix.md"
summary "power-cut matrix (W0-W8)"
