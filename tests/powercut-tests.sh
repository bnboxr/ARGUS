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

SIGN="${CARGO_TARGET_DIR:-$ROOT/target}/release/sign-manifest"
KERNEL_A="$ROOT/dist/esp/ARGUS/SLOT/A/KERNEL.ELF"
KERNEL_B="$ROOT/dist/esp/ARGUS/SLOT/B/KERNEL.ELF"
CONFIG="$ROOT/dist/esp/ARGUS/BOOT.CFG"
INITRD="$ROOT/dist/esp/INITRD.BIN"
KEY="$ROOT/keys/test/manifest-key.pem"
OTHER_KEY="$ROOT/keys/test/other-key.pem"

# resign_slot <out> <slot> <kernel> — sign a manifest for one slot over an
# arbitrary kernel file, with the test key. Used to corrupt a candidate's
# manifest and kernel while keeping the manifest otherwise well-formed.
resign_slot() {
    local out="$1" slot="$2" kernel="$3"
    "$SIGN" sign --kernel "$kernel" --config "$CONFIG" --initrd "$INITRD" \
        --slot "$slot" --security-version 2 --slot-generation 1 --manifest-version 1 \
        --min-loader-version 3 --issued-counter 1 \
        --key "$KEY" --out "$out" >/dev/null 2>&1
}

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

# cut_text <dir> <literal> <name> — boot and kill the VM once that serial line
# appears. The kernel announces no I/O port, so a cut *while the kernel runs*
# can only be triggered on its own serial output: the loader has already
# counted the attempt and handed over, the kernel's banner is on the wire, and
# the QMP `quit` is the same hard stop as for the port-driven rows.
#
# A cut boot whose log carries no loader banner never reached ARGUS (OVMF hung
# in BDS — the same firmware flake the other rows retry); the image is
# untouched, so the cut is repeated.
cut_text() {
    local dir="$1" literal="$2" name="$3" attempt
    for attempt in 1 2 3; do
        python3 "$PC" --image "$dir/dist/argus-disk.img" --text "$literal" \
            --log "$dir/$name.cut.log" --timeout 120
        CUT_RC=$?
        [ "$CUT_RC" -eq 0 ] && return 0
        if ! grep -qa "\[ARGUS-LOADER\] stage=banner event=start" "$dir/$name.cut.log"; then
            printf '\033[1;33m[powercut]\033[0m %s: the firmware never launched the loader — retrying the cut (%d)\n' "$name" "$attempt"
            continue
        fi
        return 0
    done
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
printf '\033[1m[powercut]\033[0m the power-cut matrix, W0-W8 and W10-W15\n'
build_hook
cat > "$MATRIX" <<'HDR'
# Power-cut matrix — `spec/boot-ab-v1.md` §10

Produced by `tests/powercut-tests.sh`. One row per write step. "real" rows cut
the VM with QMP `quit` on the byte the loader puts on port `0xF4` immediately
before the write; `[SIMULAT]` rows inject the sector tear offline, because QEMU
cannot stop inside a write. The serial line is quoted from the log of the boot
after the cut — the one that had to make sense of what was on the medium.

Rows W0–W8 cut before the handoff. Rows W10–W15 cover the other half: a cut
while the candidate kernel is running (the loader announces no port once the
kernel runs, so the cut lands on the kernel's own banner), and a corrupted
candidate kernel / manifest / ELF, a corrupted stable slot, both AB.META copies
invalid, and a cut during the rollback boot. Their serial logs are committed
under `artifacts/phase1/powercut-run/`.

## Ce se întâmplă la o pană de curent (în română)

- **Pană în timpul update-ului, înainte de predare (W0–W8).** Metadatele A/B au
  două copii, iar commit-ul scrie doar copia care nu e cea mai recentă. O pană
  pierde cel mult ultimul commit; copia bună rămâne, iar următorul boot
  pornește slotul stabil. Update-ul întrerupt nu strică pornirea.
- **Pană în timpul rulării candidatului (W10).** Încercarea e numărată durabil
  înainte de handoff. După pană, următorul boot citește contorul cu unul mai
  mare și mai încearcă; după a treia încercare epuizată candidatul e scos din
  metadate, starea devine ROLLBACK și bootează slotul stabil A. Nu există a
  patra încercare. (Observat: bootul de rollback are `boot_nonce=0`, deci
  kernelul stabil sare peste confirmare în acel boot — vezi W10 (c).)
- **Candidat corupt (W11 kernel, W12 manifest / ELF).** Loaderul refuză
  candidatul cu codul lui (`E_KERNEL_DIGEST`, `E_SIG_INVALID`, `E_MAGIC`), nu
  consumă nicio încercare, îl scoate din metadate (`E_AB_SLOT_INVALID`) și
  verifică apoi slotul stabil A, pe care îl bootează.
- **Slotul stabil corupt, fără candidat (W13).** Loaderul refuză cu
  `E_KERNEL_DIGEST` și se oprește pe ecranul de refuz. Nu bootează în tăcere
  slotul B.
- **Ambele copii AB.META invalide (W14).** Starea e necunoscută: `E_AB_CORRUPT`,
  niciun boot pe metadate ghicite, ecran de refuz. Recuperarea (T12–T15) nu e
  încă implementată, deci mașina se oprește acolo — comportamentul documentat al
  fazei, nu un boot.
- **Pană în bootul de rollback, înainte ca kernelul stabil să confirme (W15).**
  Starea de pe disc rămâne ROLLBACK; următorul boot o citește din nou și
  bootează tot slotul stabil A.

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

# ===========================================================================
# W10-W15: the cut while the candidate runs, and the corrupted images.
# ===========================================================================

# --- W10: cut while the candidate kernel runs ------------------------------
# The loader counts the attempt durably and hands over (W2/W3/W4); the cut lands
# on the candidate kernel's own banner, while it runs, long before it can write
# a confirmation. Three cuts in a row: the counter is durable across each one,
# and the third attempt exhausts the candidate, so the next boot rolls back to
# the stable slot instead of handing over a fourth time.
printf '\n\033[1m-- W10: cut while the candidate kernel runs --\033[0m\n'
dir="$WORK/w10"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 41 --state CANDIDATE_READY --default A \
    --last-good A --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/ab.meta"

row_open "W10 (a)" "real power cut while the candidate kernel runs, attempt 1 (QMP quit on the kernel banner)"
cut_text "$dir" "[ARGUS-KERNEL] stage=entry event=banner" w10a
expect_status "$CUT_RC" 0 "W10a VM cut while the candidate kernel ran"
expect_contains "$dir/w10a.cut.log" "stage=attempt event=consumed slot=B attempts_used=1 of=3" "W10a attempt 1 was counted before the handoff"
expect_absent "$dir/w10a.cut.log" "stage=confirm event=written" "W10a the cut landed before the kernel confirmed"
cut_text "$dir" "[ARGUS-KERNEL] stage=entry event=banner" w10b
expect_status "$CUT_RC" 0 "W10b VM cut while the candidate kernel ran (attempt 2)"
expect_absent "$dir/w10b.cut.log" "stage=confirm event=written" "W10b the cut landed before the kernel confirmed"
LOG="$dir/w10b.cut.log"
expect_line "W10a next boot reads attempts_used=1 from the medium" 'stage=meta event=state state=CANDIDATE_TRYING default=A candidate=B attempts_used=1'
row_close

row_open "W10 (b)" "real power cut while the candidate kernel runs, attempt 2 (QMP quit on the kernel banner)"
expect_contains "$dir/w10b.cut.log" "stage=attempt event=consumed slot=B attempts_used=2 of=3" "W10b attempt 2 was counted before the handoff"
cut_text "$dir" "[ARGUS-KERNEL] stage=entry event=banner" w10c
expect_status "$CUT_RC" 0 "W10c VM cut while the candidate kernel ran (attempt 3)"
expect_absent "$dir/w10c.cut.log" "stage=confirm event=written" "W10c the cut landed before the kernel confirmed"
LOG="$dir/w10c.cut.log"
expect_line "W10b next boot reads attempts_used=2 from the medium" 'stage=meta event=state state=CANDIDATE_TRYING default=A candidate=B attempts_used=2'
row_close

row_open "W10 (c)" "real power cut while the candidate kernel runs, attempt 3 (QMP quit on the kernel banner)"
expect_contains "$dir/w10c.cut.log" "stage=attempt event=consumed slot=B attempts_used=3 of=3" "W10c attempt 3 was counted before the handoff"
next_boot "$dir" w10d
expect_line "W10c rollback after the third attempt, no fourth handoff" 'stage=rollback event=exhausted slot=B attempts_used=3 target=A'
expect_line "W10c the transition to ROLLBACK was logged" 'stage=state event=transition from=CANDIDATE_TRYING to=ROLLBACK trigger=exhausted'
expect_absent "$LOG" "stage=attempt event=consumed" "W10c no attempt was consumed on the rollback boot"
expect_contains "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\A\\KERNEL.ELF" "W10c the stable slot A was verified and loaded"
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W10c the stable slot A was booted"
expect_contains "$LOG" "[ARGUS-KERNEL] stage=entry event=banner" "W10c the stable kernel ran"
expect_absent "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\B\\KERNEL.ELF" "W10c the exhausted candidate was not read"
row_close; drop_image "$dir"

# --- W11: corrupted candidate kernel ---------------------------------------
# One byte flipped in \ARGUS\SLOT\B\KERNEL.ELF: the manifest is intact, so the
# digest is what catches it. The candidate is removed (T11, E_AB_SLOT_INVALID)
# without consuming an attempt, and the stable slot A is verified and booted.
row_open "W11" "one byte flipped in the candidate kernel \\ARGUS\\SLOT\\B\\KERNEL.ELF"
dir="$WORK/w11"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 41 --state CANDIDATE_READY --default A \
    --last-good A --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/ab.meta"
cp "$KERNEL_B" "$dir/flipped.elf"
python3 - "$dir/flipped.elf" <<'PY'
import sys
p = sys.argv[1]
b = bytearray(open(p, 'rb').read())
b[len(b) // 2] ^= 0x01
open(p, 'wb').write(b)
PY
put_file "$img" "$dir/flipped.elf" ::/ARGUS/SLOT/B/KERNEL.ELF
next_boot "$dir" w11
expect_line "W11 candidate kernel refused on its digest" 'stage=kernel-digest result=REFUSED code=E_KERNEL_DIGEST'
expect_line "W11 candidate removed, no attempt consumed" 'stage=slot event=invalid slot=B code=E_AB_SLOT_INVALID'
expect_line "W11 transition logged for the invalid candidate" 'stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code=E_KERNEL_DIGEST'
expect_absent "$LOG" "stage=attempt event=consumed" "W11 no attempt was consumed"
expect_contains "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\A\\KERNEL.ELF" "W11 the stable slot A was verified and loaded"
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W11 the stable slot A was booted"
expect_contains "$LOG" "[ARGUS-KERNEL] stage=entry event=banner" "W11 the stable kernel ran"
row_close; drop_image "$dir"

# --- W12: corrupted candidate manifest / invalid ELF ------------------------
row_open "W12 (a)" "candidate manifest \\ARGUS\\SLOT\\B\\ARGUS.MF signed by the wrong key (bad signature)"
dir="$WORK/w12a"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 41 --state CANDIDATE_READY --default A \
    --last-good A --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/ab.meta"
"$SIGN" sign --kernel "$KERNEL_B" --config "$CONFIG" --initrd "$INITRD" \
    --slot B --security-version 2 --slot-generation 1 --manifest-version 1 \
    --min-loader-version 3 --issued-counter 1 \
    --key "$OTHER_KEY" --key-id-from "$KEY" --out "$dir/badsig.mf" >/dev/null 2>&1
put_file "$img" "$dir/badsig.mf" ::/ARGUS/SLOT/B/ARGUS.MF
next_boot "$dir" w12a
expect_line "W12a manifest signature refused" 'stage=manifest result=REFUSED code=E_SIG_INVALID'
expect_line "W12a candidate removed, no attempt consumed" 'stage=slot event=invalid slot=B code=E_AB_SLOT_INVALID'
expect_line "W12a transition logged for the invalid candidate" 'stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code=E_SIG_INVALID'
expect_absent "$LOG" "stage=attempt event=consumed" "W12a no attempt was consumed"
expect_contains "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\A\\KERNEL.ELF" "W12a the stable slot A was verified and loaded"
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W12a the stable slot A was booted"
row_close; drop_image "$dir"

row_open "W12 (b)" "candidate kernel \\ARGUS\\SLOT\\B\\KERNEL.ELF is not an ELF (manifest re-signed over it)"
dir="$WORK/w12b"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 41 --state CANDIDATE_READY --default A \
    --last-good A --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
put_meta "$img" "$dir/ab.meta"
python3 - "$dir/not-an-elf.elf" <<'PY'
import sys
open(sys.argv[1], 'wb').write(b'X' * 128)
PY
resign_slot "$dir/not-an-elf.mf" B "$dir/not-an-elf.elf"
put_file "$img" "$dir/not-an-elf.elf" ::/ARGUS/SLOT/B/KERNEL.ELF
put_file "$img" "$dir/not-an-elf.mf" ::/ARGUS/SLOT/B/ARGUS.MF
next_boot "$dir" w12b
expect_line "W12b invalid ELF refused at validation" 'stage=elf-validate result=REJECT code=E_MAGIC'
expect_line "W12b candidate removed, no attempt consumed" 'stage=slot event=invalid slot=B code=E_AB_SLOT_INVALID'
expect_line "W12b transition logged for the invalid candidate" 'stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code=E_MAGIC'
expect_absent "$LOG" "stage=attempt event=consumed" "W12b no attempt was consumed"
expect_contains "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\A\\KERNEL.ELF" "W12b the stable slot A was verified and loaded"
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W12b the stable slot A was booted"
row_close; drop_image "$dir"

# --- W13: corrupted stable slot, no candidate --------------------------------
# Slot A's kernel flipped, metadata says A is the stable default and there is
# no candidate. The loader must refuse with the code and stop; slot B on the
# same disk is valid and must not be booted in silence.
row_open "W13" "one byte flipped in the stable kernel \\ARGUS\\SLOT\\A\\KERNEL.ELF, no candidate"
dir="$WORK/w13"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 41 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
put_meta "$img" "$dir/ab.meta"
cp "$KERNEL_A" "$dir/flipped.elf"
python3 - "$dir/flipped.elf" <<'PY'
import sys
p = sys.argv[1]
b = bytearray(open(p, 'rb').read())
b[len(b) // 2] ^= 0x01
open(p, 'wb').write(b)
PY
put_file "$img" "$dir/flipped.elf" ::/ARGUS/SLOT/A/KERNEL.ELF
next_boot "$dir" w13
expect_line "W13 stable kernel refused on its digest" 'stage=kernel-digest result=REFUSED code=E_KERNEL_DIGEST'
expect_line "W13 the boot is refused, not handed over" 'stage=handoff result=REFUSED reason=security_policy stage=slot code=E_KERNEL_DIGEST'
expect_absent "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W13 no handoff"
expect_absent "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\B\\KERNEL.ELF" "W13 slot B was not silently booted"
expect_absent "$LOG" "[ARGUS-KERNEL] stage=entry event=banner" "W13 no kernel ran"
row_close; drop_image "$dir"

# --- W14: both AB.META copies invalid ----------------------------------------
# Both copies carry the magic and both CRCs fail: the state is unrecoverable.
# Documented behaviour (§9): E_AB_CORRUPT, RECOVERY, no guessed boot. Recovery
# (T12-T15) is not implemented in this slice, so the machine stops on the
# refusal screen; the row records that, it does not pretend otherwise.
row_open "W14" "both AB.META copies invalid (CRC fail in copy A and copy B)"
dir="$WORK/w14"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 42 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
python3 - "$dir/ab.meta" <<'PY'
import sys
p = sys.argv[1]
b = bytearray(open(p, 'rb').read())
b[0x10] ^= 0x01      # copy A: seq
b[0x1010] ^= 0x01    # copy B: seq
open(p, 'wb').write(b)
PY
put_meta "$img" "$dir/ab.meta"
assert_torn "W14" "$dir/ab.meta" A
assert_torn "W14" "$dir/ab.meta" B
next_boot "$dir" w14
expect_line "W14 both copies invalid" 'stage=meta event=corrupt detail="copy A crc fail, copy B crc fail" code=E_AB_CORRUPT'
expect_line "W14 recovery, no guessed boot" 'stage=state event=transition from=UNKNOWN to=RECOVERY trigger=metadata_refused code=E_AB_CORRUPT'
expect_line "W14 the boot stops on the refusal" 'stage=handoff result=REFUSED reason=metadata_refused code=E_AB_CORRUPT'
expect_absent "$LOG" "[ARGUS-KERNEL] stage=entry event=banner" "W14 no kernel ran"
row_close; drop_image "$dir"

# --- W15: cut during the rollback boot, before the stable kernel confirms ----
# The record is ROLLBACK: the loader reads it, hands over the stable slot and
# arms the handoff nonce (W9). The cut lands on the stable kernel's banner,
# before it writes a confirmation. The record on the medium is still ROLLBACK,
# so the next boot must read ROLLBACK again and boot the stable slot.
row_open "W15" "real power cut during the rollback boot, on the stable kernel's banner before it confirms"
dir="$WORK/w15"; img="$(fresh "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 45 --state ROLLBACK --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
put_meta "$img" "$dir/ab.meta"
cut_text "$dir" "[ARGUS-KERNEL] stage=entry event=banner" w15a
expect_status "$CUT_RC" 0 "W15 VM cut during the rollback boot"
expect_contains "$dir/w15a.cut.log" "stage=rollback event=confirmed" "W15 the rollback boot started from ROLLBACK"
expect_contains "$dir/w15a.cut.log" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\A\\KERNEL.ELF" "W15 the stable slot A was handed over"
expect_absent "$dir/w15a.cut.log" "stage=confirm event=written" "W15 the cut landed before the stable kernel confirmed"
next_boot "$dir" w15b
expect_line "W15 next boot is still in the rollback state" 'stage=meta event=state state=ROLLBACK default=A'
expect_line "W15 the stable slot boots again" 'stage=rollback event=confirmed detail="rollback already durable, the stable slot boots" slot=A'
expect_contains "$LOG" "stage=kernel-read event=ok path=\\ARGUS\\SLOT\\A\\KERNEL.ELF" "W15 the stable slot A was loaded"
expect_contains "$LOG" "[ARGUS-LOADER] stage=handoff event=jump" "W15 the stable slot A was booted"
row_close; drop_image "$dir"

printf '\n'
printf '\033[1m[powercut]\033[0m matrix written to %s\n' "$MATRIX"
mkdir -p "$ROOT/artifacts/phase1"
cp "$MATRIX" "$ROOT/artifacts/phase1/powercut-matrix.md"
# The serial logs of the W10-W15 rows, committed as the evidence behind the
# matrix lines. The scratch directory is outside /home and does not survive.
LOGDIR="$ROOT/artifacts/phase1/powercut-run"
rm -rf "$LOGDIR"; mkdir -p "$LOGDIR"
for f in w10a.cut.log w10b.cut.log w10c.cut.log w10d.log \
         w11.log w12a.log w12b.log w13.log w14.log w15a.cut.log w15b.log; do
    [ -f "$WORK/$f" ] && cp "$WORK/$f" "$LOGDIR/$f"
done
summary "power-cut matrix (W0-W8, W10-W15)"
