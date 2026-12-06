#!/usr/bin/env bash
#
# T01-T08 of `boot-ab-v1.md` §10: the AB.META format and the §2.4 read rules.
#
#   ./tests/ab-tests.sh
#
# Every case starts from the image as built, replaces exactly one thing about
# `\ARGUS\AB.META`, boots it, and asserts on named lines in the serial log. The
# metadata is written by `tests/ab-meta.py`, which is a second implementation of
# the format (§2) on purpose — a test that writes the file with the same code
# the loader reads it with cannot catch a field at the wrong offset.

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# shellcheck source=tests/lib.sh
. "$ROOT/tests/lib.sh"

[ -f "$ROOT/dist/argus-disk.img" ] || { echo "build first: ./build.sh"; exit 2; }

WORK="$WORK_ROOT/ab"
rm -rf "$WORK"; mkdir -p "$WORK"
META="$ROOT/tests/ab-meta.py"

printf '\033[1m[ab] AB.META format and read rules (T01-T08)\033[0m\n'

# prepare <dir> — a fresh image with the boot menu off (the menu costs ~19 s of
# emulation per boot and has nothing to do with the metadata), and no AB.META.
prepare() {
    local dir="$1" img
    img="$(new_image "$dir")"
    printf 'log\n' > "$dir/bootmenu.cfg"
    put_file "$img" "$dir/bootmenu.cfg" ::/ARGUS/BOOTMENU.CFG
    MTOOLS_SKIP_CHECK=1 mdel -i "$img@@1M" ::/ARGUS/AB.META </dev/null 2>/dev/null || true
    printf '%s\n' "$img"
}

put_meta() {
    local img="$1" file="$2"
    put_file "$img" "$file" ::/ARGUS/AB.META
}

run_case() { # <name> <expect: ok|refused>
    local name="$1" expect="$2" dir="$WORK/$1" rc log
    rc="$(boot "$dir" "$name")"
    log="$dir/$name.log"
    CASE_RC="$rc"
    CASE_LOG="$log"
    printf '\n-- %s --\n' "$name"
}

expect_boot_ok() {
    local label="$1"
    expect_status "$CASE_RC" 0 "$label"
    expect_contains "$CASE_LOG" "[ARGUS-LOADER] stage=handoff event=jump" "$label reached handoff"
}

expect_refused() { # <label> <code>
    local label="$1" code="$2"
    expect_nonzero "$CASE_RC" "$label"
    expect_contains "$CASE_LOG" "code=$code" "$label code $code"
    expect_absent "$CASE_LOG" "[ARGUS-KERNEL] stage=entry event=banner" "$label loaded no kernel"
}

# --- T01: a valid record written by the tool --------------------------------
dir="$WORK/t01"; img="$(prepare "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 1 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --slot B:EMPTY,0,0,0
put_meta "$img" "$dir/ab.meta"
run_case t01 ok
expect_boot_ok "T01"
expect_contains "$CASE_LOG" "[ARGUS-AB] stage=meta event=loaded seq=1" "T01 seq=1 as written"
expect_contains "$CASE_LOG" "copy=A" "T01 read from copy A"
expect_contains "$CASE_LOG" "state=STABLE" "T01 state=STABLE"
show_evidence "$CASE_LOG" "ARGUS-AB" "T01"

# --- T02: copy B torn, copy A valid -----------------------------------------
dir="$WORK/t02"; img="$(prepare "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 7 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --bad-crc B
put_meta "$img" "$dir/ab.meta"
run_case t02 ok
expect_boot_ok "T02"
expect_contains "$CASE_LOG" "[ARGUS-AB] stage=meta event=copy_torn copy=B" "T02 torn copy B reported"
expect_contains "$CASE_LOG" "detail=\"using copy A seq=7" "T02 used copy A"
show_evidence "$CASE_LOG" "copy_torn|event=loaded" "T02"

# --- T03: both copies bad ----------------------------------------------------
dir="$WORK/t03"; img="$(prepare "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 7 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --bad-crc AB
put_meta "$img" "$dir/ab.meta"
run_case t03 refused
expect_refused "T03" "E_AB_CORRUPT"
expect_contains "$CASE_LOG" "copy A crc fail, copy B crc fail" "T03 names both copies"
show_evidence "$CASE_LOG" "ARGUS-AB" "T03"

# --- T04: no file at all, slot A verifies -----------------------------------
dir="$WORK/t04"; img="$(prepare "$dir")"
run_case t04 ok
expect_boot_ok "T04"
expect_contains "$CASE_LOG" "[ARGUS-AB] stage=meta event=absent" "T04 reported absent"
expect_contains "$CASE_LOG" "[ARGUS-AB] stage=state event=transition from=FACTORY to=STABLE trigger=bootstrap" "T04 bootstrapped"
expect_contains "$CASE_LOG" "[ARGUS-AB] stage=bootstrap event=ok seq=1 copies=2" "T04 wrote both copies"
show_evidence "$CASE_LOG" "ARGUS-AB" "T04"

# --- T05: fmt_version = 2 ---------------------------------------------------
dir="$WORK/t05"; img="$(prepare "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 3 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --fmt-version 2
put_meta "$img" "$dir/ab.meta"
run_case t05 refused
expect_refused "T05" "E_AB_VERSION"
expect_contains "$CASE_LOG" "fmt_version" "T05 said which field"
show_evidence "$CASE_LOG" "ARGUS-AB" "T05"

# --- T06: both copies valid, same (epoch, seq), different records -----------
# Identical copies are the bootstrap's own output and are accepted (§4.5); two
# *different* records at the same (epoch, seq) are what a correct commit cannot
# produce, and that is the refusal.
dir="$WORK/t06"; img="$(prepare "$dir")"
python3 "$META" write "$dir/a.meta" --seq 9 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --copy A
python3 "$META" write "$dir/b.meta" --seq 9 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --pending-floor 5 --copy B
{ head -c 4096 "$dir/a.meta"; tail -c 4096 "$dir/b.meta"; } > "$dir/ab.meta"
put_meta "$img" "$dir/ab.meta"
run_case t06 refused
expect_refused "T06" "E_AB_SEQ"
show_evidence "$CASE_LOG" "ARGUS-AB" "T06"

# --- T07: candidate_slot == default_slot ------------------------------------
dir="$WORK/t07"; img="$(prepare "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 4 --state CANDIDATE_READY --default A \
    --candidate A --attempts 0 --slot A:CANDIDATE,2,1,1
put_meta "$img" "$dir/ab.meta"
run_case t07 refused
expect_refused "T07" "E_AB_CORRUPT"
show_evidence "$CASE_LOG" "ARGUS-AB" "T07"

# --- T08: attempts_used = 4 -------------------------------------------------
dir="$WORK/t08"; img="$(prepare "$dir")"
python3 "$META" write "$dir/ab.meta" --seq 5 --state STABLE --default A --last-good A \
    --attempts 4 --slot A:STABLE,2,1,1
put_meta "$img" "$dir/ab.meta"
run_case t08 refused
expect_refused "T08" "E_AB_CORRUPT"
show_evidence "$CASE_LOG" "ARGUS-AB" "T08"

printf '\n'
summary "AB.META format and read rules (T01-T08)"
