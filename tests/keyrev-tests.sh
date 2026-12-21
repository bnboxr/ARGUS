#!/usr/bin/env bash
#
# Key revocation in the boot path — K01-K11 of spec/boot-key-revocation-v1.md §11.
#
# Every case copies the good image, changes exactly one thing (the
# \ARGUS\KEYREV.MF list, the AB.META state, or the FLOOR), boots it with the real
# run.sh, and asserts on the serial log the spec names for that case.
#
# The keys are TEST keys (keys/test/*.pem, private halves committed): K3 signs
# the manifests, K1 signs the K3 revocation, K3 signs the K5 revocation. None
# of this is a trust root, and the reference configuration is recovery_key =
# none — K5 exists as a test key so the K5 path (K09) exists as a test-key case.
#
# Two cases carry the logic:
#   K05  the revocation is driven by the floor: pending until a kernel-written
#        confirmation raises it, then E_KEY_REVOKED.
#   K11  restoring the old list after activation is NOT stopped. It asserts the
#        declared limit of §9.2; it is not a security property.

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# With the menu switched to `log` in BOOTMENU.CFG a boot reaches the handoff in
# ~3 s; a successful boot then idles until the timeout because the kernel halts
# forever by design. Measured on the team host 2026-12-21: qemu_to_loader_banner
# is 24-29 s under TCG, so 15 s and 30 s cut boots off mid-boot. 45 s is margin,
# not patience. Set before lib.sh is sourced: lib.sh keeps an existing
# TEST_TIMEOUT and defaults it to 45 otherwise.
export TEST_TIMEOUT="${TEST_TIMEOUT:-45}"

. "$ROOT/tests/lib.sh"

SIGN="${CARGO_TARGET_DIR:-$ROOT/target}/release/sign-manifest"
[ -x "$SIGN" ] || { printf 'FAIL: %s not built; run ./build.sh first\n' "$SIGN"; exit 1; }

KEY_K3="$ROOT/keys/test/manifest-key.pem"
KEY_K1="$ROOT/keys/test/k1-key.pem"
KEY_K5="$ROOT/keys/test/k5-key.pem"
K3_ID="$("$SIGN" pubkey --key "$KEY_K3" --key-id)"
K1_ID="$("$SIGN" pubkey --key "$KEY_K1" --key-id)"
K5_ID="$("$SIGN" pubkey --key "$KEY_K5" --key-id)"
CRAFT="$ROOT/tests/keyrev-craft.py"

WORK="$WORK_ROOT/keyrev"
rm -rf "$WORK"
mkdir -p "$WORK"

fresh() { local dir="$WORK/$1"; new_image "$dir" >/dev/null; printf '%s\n' "$dir"; }
img() { printf '%s/dist/argus-disk.img\n' "$1"; }

# bootmenu_log <image> — skip the painted menu so a boot reaches the loader in
# ~3 s instead of ~24 s. The key-revocation stage is before the menu.
bootmenu_log() {
    printf 'log\n' > "$WORK/bootmenu.cfg"
    put_file "$1" "$WORK/bootmenu.cfg" ::/ARGUS/BOOTMENU.CFG
}

# keyrev_sign <out> <signer-role> <signer-key> <rev-seq> [ROLE:KEYID:VERSION...]
keyrev_sign() {
    local out="$1" role="$2" key="$3" seq="$4"; shift 4
    local a=()
    for r in "$@"; do a+=(--revoke "$r"); done
    "$SIGN" keyrev sign --key "$key" --signer-role "$role" --rev-seq "$seq" \
        --issued-counter 1 ${a[@]+"${a[@]}"} --out "$out" >/dev/null
}

put_keyrev() { put_file "$1" "$2" ::/ARGUS/KEYREV.MF; }

# ab_meta <image> <args...> — write \ARGUS\AB.META (tests/ab-meta.py).
ab_meta() {
    local i="$1"; shift
    python3 "$ROOT/tests/ab-meta.py" write "$WORK/ab.meta.tmp" "$@" || return 1
    put_file "$i" "$WORK/ab.meta.tmp" ::/ARGUS/AB.META
}

case_title() { printf '\n\033[1m-- %s\033[0m\n' "$*"; }

printf '\033[1m[keyrev-tests] %s\033[0m\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
printf '[keyrev-tests] K3(key_id)=%s K1=%s K5=%s\n' "$K3_ID" "$K1_ID" "$K5_ID"

# --- K01: no KEYREV.MF -------------------------------------------------------
case_title "K01  no KEYREV.MF -> event=absent, boot normal"
d="$(fresh k01)"; bootmenu_log "$(img "$d")"
status="$(boot "$d" k01)"
expect_status "$status" 0 "K01"
expect_contains "$d/k01.log" "[ARGUS-LOADER] stage=keyrev event=absent entries=0" "K01: list absent, reported"
expect_contains "$d/k01.log" "[ARGUS-KERNEL] stage=entry event=banner" "K01: boot normal"
show_evidence "$d/k01.log" "stage=keyrev" "K01"
drop_image "$d"

# --- K02: valid list, entry on a key that is not the slot's -----------------
case_title "K02  valid list revoking K5, slot is signed by K3 -> event=ok slot=A, boot normal"
d="$(fresh k02)"
keyrev_sign "$WORK/k02.mf" K3 "$KEY_K3" 2 "K5:${K5_ID}:1"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k02.mf"
status="$(boot "$d" k02)"
expect_status "$status" 0 "K02"
expect_contains "$d/k02.log" "[ARGUS-LOADER] stage=keyrev event=read copy=A rev_seq=2 entries=1" "K02: list read"
expect_contains "$d/k02.log" "[ARGUS-LOADER] stage=keyrev event=ok path=slot slot=A key_id=$K3_ID" "K02: slot key not revoked"
expect_absent   "$d/k02.log" "E_KEY_REVOKED" "K02: no revocation refusal"
expect_contains "$d/k02.log" "[ARGUS-KERNEL] stage=entry event=banner" "K02: boot normal"
show_evidence "$d/k02.log" "stage=keyrev" "K02"
drop_image "$d"

# --- K03: active entry on the slot's own key --------------------------------
# Only K1 may revoke K3 (§3), so this list is signed with the K1 test key and
# its entry targets K3 at effective=1, which the seeded floor of 1 has reached.
case_title "K03  active entry on K3 signed by K1 -> E_KEY_REVOKED, no kernel read"
d="$(fresh k03)"
keyrev_sign "$WORK/k03.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:1"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k03.mf"
status="$(boot "$d" k03)"
expect_nonzero "$status" "K03"
expect_contains "$d/k03.log" "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path=slot slot=A key_id=$K3_ID" "K03: slot A refused with E_KEY_REVOKED"
expect_contains "$d/k03.log" "state=active" "K03: entry active at floor"
expect_contains "$d/k03.log" "effective=1 floor=1" "K03: effective and floor reported"
expect_absent   "$d/k03.log" "stage=kernel-read" "K03: kernel never read"
expect_absent   "$d/k03.log" "[ARGUS-KERNEL] stage=entry event=banner" "K03: kernel never ran"
expect_contains "$d/k03.log" "[ARGUS-LOADER] stage=handoff result=REFUSED reason=security_policy stage=slot code=E_KEY_REVOKED" "K03: refusal carried to the handoff"
show_evidence "$d/k03.log" "stage=(keyrev|handoff)" "K03"
drop_image "$d"

# --- K04: entry with effective above the floor ------------------------------
case_title "K04  entry effective=5 above floor=1 -> state=pending, boot normal"
d="$(fresh k04)"
keyrev_sign "$WORK/k04.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:5"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k04.mf"
status="$(boot "$d" k04)"
expect_status "$status" 0 "K04"
expect_contains "$d/k04.log" "[ARGUS-LOADER] stage=keyrev event=entry path=slot slot=A role=K3 key_id=$K3_ID effective=5 floor=1 state=pending" "K04: entry pending"
expect_absent   "$d/k04.log" "E_KEY_REVOKED" "K04: pending entry does not bite"
expect_contains "$d/k04.log" "[ARGUS-KERNEL] stage=entry event=banner" "K04: boot normal"
show_evidence "$d/k04.log" "stage=keyrev" "K04"
drop_image "$d"

# --- K05: revocation is driven by the floor ---------------------------------
# A candidate is installed (slot B, CANDIDATE_READY) and the list revokes K3
# (the manifest key of both slots) from effective=2, while the floor is 1.
#   boot 1  effective floor 1 -> entry pending; candidate B is handed over; the
#           kernel writes its confirmation.
#   boot 2  the confirmation matches; the candidate is promoted and its
#           security_version 2 is journalled in AB.META.pending_floor. This
#           boot still ran with floor 1, so the entry was still pending.
#   boot 3  effective floor = max(floor_file=1, pending_floor=2) = 2 -> the
#           entry is active and slot B is refused with E_KEY_REVOKED.
# That is the order §5 requires: the revocation only bites after a kernel's
# written confirmation has raised the floor.
case_title "K05  revocation driven by the floor: boot 1 pending, boot 3 active + E_KEY_REVOKED"
d="$WORK/k05"
new_image "$d" >/dev/null
bootmenu_log "$(img "$d")"
ab_meta "$(img "$d")" --seq 42 --state CANDIDATE_READY --default A --last-good A \
    --candidate B --attempts 0 --slot A:STABLE,2,1,1 --slot B:CANDIDATE,2,1,1
keyrev_sign "$WORK/k05.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:2"
put_keyrev "$(img "$d")" "$WORK/k05.mf"
s1="$(boot "$d" boot1)"
s2="$(boot "$d" boot2)"
s3="$(boot "$d" boot3)"
expect_status "$s1" 0 "K05 boot 1"
expect_contains "$d/boot1.log" "[ARGUS-LOADER] stage=keyrev event=entry path=slot slot=B role=K3 key_id=$K3_ID effective=2 floor=1 state=pending" "K05 boot 1: pending at floor 1"
expect_contains "$d/boot1.log" "[ARGUS-KERNEL] stage=confirm event=written" "K05 boot 1: the kernel confirmed the candidate"
expect_status "$s2" 0 "K05 boot 2"
expect_contains "$d/boot2.log" "[ARGUS-AB] stage=promote event=ok from=A to=B" "K05 boot 2: the confirmation promoted the candidate"
expect_contains "$d/boot2.log" "pending_floor=2" "K05 boot 2: security_version 2 journalled in pending_floor"
expect_contains "$d/boot2.log" "state=pending" "K05 boot 2: still pending — the floor had not moved yet"
expect_nonzero "$s3" "K05 boot 3"
expect_contains "$d/boot3.log" "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path=slot slot=B key_id=$K3_ID role=K3 effective=2 floor=2 state=active" "K05 boot 3: active at floor 2, slot B refused"
expect_absent   "$d/boot3.log" "stage=kernel-read" "K05 boot 3: kernel never read"
expect_absent   "$d/boot3.log" "[ARGUS-KERNEL] stage=entry event=banner" "K05 boot 3: kernel never ran"
show_evidence "$d/boot1.log" "stage=keyrev" "K05 boot 1 (pending)"
show_evidence "$d/boot3.log" "stage=(keyrev|handoff)" "K05 boot 3 (active)"
mkdir -p "$ROOT/artifacts/phase1"
cp "$d/boot1.log" "$ROOT/artifacts/phase1/keyrev-k05-boot1-pending.log"
cp "$d/boot3.log" "$ROOT/artifacts/phase1/keyrev-k05-boot3-active.log"
drop_image "$d"

# --- K06: signature broken in both copies -----------------------------------
# The list is the active K1->K3 revocation; corrupting the signature of both
# copies makes it invalid in its entirety. Fail-open: the boot continues with
# no revocations applied and says so.
case_title "K06  broken signature in both copies -> E_KEYREV_INVALID + not_applied, boot normal"
d="$(fresh k06)"
keyrev_sign "$WORK/k06.base.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:1"
python3 "$CRAFT" sig-both "$WORK/k06.base.mf" "$WORK/k06.mf"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k06.mf"
status="$(boot "$d" k06)"
expect_status "$status" 0 "K06"
expect_contains "$d/k06.log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=A code=E_KEYREV_INVALID" "K06: copy A invalid (signature)"
expect_contains "$d/k06.log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=B code=E_KEYREV_INVALID" "K06: copy B invalid (signature)"
expect_contains "$d/k06.log" "[ARGUS-LOADER] stage=keyrev event=not_applied entries=0" "K06: not_applied is mandatory"
expect_absent   "$d/k06.log" "E_KEY_REVOKED" "K06: an invalid list revokes nothing"
expect_contains "$d/k06.log" "[ARGUS-KERNEL] stage=entry event=banner" "K06: boot normal"
show_evidence "$d/k06.log" "stage=keyrev" "K06"
drop_image "$d"

# --- K07: copy A torn, copy B valid -----------------------------------------
case_title "K07  copy A torn, copy B valid -> copy_torn kept=B, revocation applied"
d="$(fresh k07)"
keyrev_sign "$WORK/k07.base.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:1"
python3 "$CRAFT" magic-a "$WORK/k07.base.mf" "$WORK/k07.mf"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k07.mf"
status="$(boot "$d" k07)"
expect_nonzero "$status" "K07"
expect_contains "$d/k07.log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=A code=E_KEYREV_FORMAT" "K07: copy A invalid"
expect_contains "$d/k07.log" "[ARGUS-LOADER] stage=keyrev event=copy_torn copy=A kept=B rev_seq=2 entries=1" "K07: copy A torn, B kept"
expect_contains "$d/k07.log" "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path=slot slot=A key_id=$K3_ID" "K07: the kept copy's revocation bites"
expect_absent   "$d/k07.log" "[ARGUS-KERNEL] stage=entry event=banner" "K07: kernel never ran"
show_evidence "$d/k07.log" "stage=keyrev" "K07"
drop_image "$d"

# --- K08: both copies invalid, magic present --------------------------------
case_title "K08  both copies invalid (magic present) -> fail-open, not_applied, boot normal"
d="$(fresh k08)"
keyrev_sign "$WORK/k08.base.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:1"
python3 "$CRAFT" count-both "$WORK/k08.base.mf" "$WORK/k08.mf"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k08.mf"
status="$(boot "$d" k08)"
expect_status "$status" 0 "K08"
expect_contains "$d/k08.log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=A code=E_KEYREV_FORMAT" "K08: copy A invalid"
expect_contains "$d/k08.log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=B code=E_KEYREV_FORMAT" "K08: copy B invalid"
expect_contains "$d/k08.log" "[ARGUS-LOADER] stage=keyrev event=not_applied entries=0" "K08: not_applied is mandatory"
expect_absent   "$d/k08.log" "E_KEY_REVOKED" "K08: nothing was revoked"
expect_contains "$d/k08.log" "[ARGUS-KERNEL] stage=entry event=banner" "K08: boot normal"
show_evidence "$d/k08.log" "stage=keyrev" "K08"
drop_image "$d"

# --- K09: active entry on K5, on the recovery path --------------------------
# TEST-KEY CASE. The reference configuration is recovery_key = none (owner
# decision 2026-12-20), so on the owner's machine K5 is absent and this path is
# moot. Phase I has no recovery image loader yet (slice 3b); what exists is the
# transition into RECOVERY when AB.META is refused (T12/T13), and the list
# applies to the K5 recovery key there exactly as it does to a slot. A K5
# entry active at the floor makes the recovery path unavailable
# (E_KEY_REVOKED path=recovery).
case_title "K09  active K5 entry on the recovery path -> E_KEY_REVOKED path=recovery (test-key case)"
# (a) the same refused metadata without a list: the recovery path is not refused
d="$(fresh k09-absent)"
bootmenu_log "$(img "$d")"
ab_meta "$(img "$d")" --seq 7 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --bad-crc AB
status="$(boot "$d" k09a)"
expect_nonzero "$status" "K09a"
expect_contains "$d/k09a.log" "to=RECOVERY trigger=metadata_refused" "K09a: the loader is on the recovery path"
expect_contains "$d/k09a.log" "[ARGUS-LOADER] stage=keyrev event=ok path=recovery" "K09a: no list, recovery key not revoked"
expect_absent   "$d/k09a.log" "E_KEY_REVOKED" "K09a: no revocation"
drop_image "$d"
# (b) active K5 entry (signed by K3, effective=1, floor=1): recovery unavailable
d="$(fresh k09-revoked)"
keyrev_sign "$WORK/k09.mf" K3 "$KEY_K3" 2 "K5:${K5_ID}:1"
bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k09.mf"
ab_meta "$(img "$d")" --seq 7 --state STABLE --default A --last-good A \
    --slot A:STABLE,2,1,1 --bad-crc AB
status="$(boot "$d" k09b)"
expect_nonzero "$status" "K09b"
expect_contains "$d/k09b.log" "to=RECOVERY trigger=metadata_refused" "K09b: the loader is on the recovery path"
expect_contains "$d/k09b.log" "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path=recovery key_id=$K5_ID role=K5 effective=1 floor=1 state=active" "K09b: active K5 entry refuses the recovery path"
expect_contains "$d/k09b.log" "reason=recovery_key_revoked code=E_KEY_REVOKED" "K09b: recovery unavailable"
show_evidence "$d/k09b.log" "stage=(keyrev|handoff)" "K09b"
drop_image "$d"

# --- K10: role=1, role=2, duplicate, self-revocation ------------------------
# Each is a rule violation of §4.3: the file is invalid in its entirety
# (E_KEYREV_FORMAT + not_applied), never partially applied.
case_title "K10  role=1, role=2, duplicate, self-revocation -> whole file invalid, not_applied"
keyrev_sign "$WORK/k10.base.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:1"
for mode in role1 role2 duplicate self; do
    python3 "$CRAFT" "$mode" "$WORK/k10.base.mf" "$WORK/k10-$mode.mf"
    d="$(fresh "k10-$mode")"
    bootmenu_log "$(img "$d")"; put_keyrev "$(img "$d")" "$WORK/k10-$mode.mf"
    status="$(boot "$d" "k10-$mode")"
    log="$d/k10-$mode.log"
    expect_status "$status" 0 "K10 $mode"
    expect_contains "$log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=A code=E_KEYREV_FORMAT" "K10 $mode: invalid (E_KEYREV_FORMAT)"
    expect_contains "$log" "[ARGUS-LOADER] stage=keyrev event=invalid copy=B code=E_KEYREV_FORMAT" "K10 $mode: both copies invalid"
    expect_contains "$log" "[ARGUS-LOADER] stage=keyrev event=not_applied entries=0" "K10 $mode: not_applied"
    expect_absent   "$log" "E_KEY_REVOKED" "K10 $mode: nothing applied"
    expect_contains "$log" "[ARGUS-KERNEL] stage=entry event=banner" "K10 $mode: boot normal"
    show_evidence "$log" "stage=keyrev" "K10 $mode"
    drop_image "$d"
done

# --- K11: restoring the old list after activation is NOT stopped ------------
# This asserts the declared limit of §9.2, not a security property: nothing in
# Phase I stores rev_seq monotonically outside the file (it moves to TPM NV in
# Phase V). Anyone who can write the ESP can put the previous list back and the
# boot passes again. The test exists so the limit is measured, not assumed.
case_title "K11  old list restored after activation -> boot passes (§9.2 limit, not a security property)"
d="$(fresh k11)"
bootmenu_log "$(img "$d")"
keyrev_sign "$WORK/k11-old.mf" K3 "$KEY_K3" 1          # rev_seq 1, entries=0
keyrev_sign "$WORK/k11-active.mf" K1 "$KEY_K1" 2 "K3:${K3_ID}:1"  # rev_seq 2, active
put_keyrev "$(img "$d")" "$WORK/k11-old.mf"
s1="$(boot "$d" old)"
expect_status "$s1" 0 "K11 boot 1 (old list)"
expect_contains "$d/old.log" "[ARGUS-LOADER] stage=keyrev event=read copy=A rev_seq=1 entries=0" "K11 boot 1: empty list read, nothing revoked"
put_keyrev "$(img "$d")" "$WORK/k11-active.mf"
s2="$(boot "$d" active)"
expect_nonzero "$s2" "K11 boot 2 (activated list)"
expect_contains "$d/active.log" "[ARGUS-LOADER] stage=keyrev result=REFUSED code=E_KEY_REVOKED path=slot slot=A key_id=$K3_ID" "K11 boot 2: the revocation bites"
put_keyrev "$(img "$d")" "$WORK/k11-old.mf"
s3="$(boot "$d" restored)"
expect_status "$s3" 0 "K11 boot 3 (old list restored)"
expect_contains "$d/restored.log" "[ARGUS-LOADER] stage=keyrev event=read copy=A rev_seq=1 entries=0" "K11 boot 3: the old list is used again"
expect_absent   "$d/restored.log" "E_KEY_REVOKED" "K11 boot 3: the boot passes — the declared §9.2 limit"
expect_contains "$d/restored.log" "[ARGUS-KERNEL] stage=entry event=banner" "K11 boot 3: kernel ran, boot normal"
show_evidence "$d/restored.log" "stage=keyrev" "K11 boot 3"
mkdir -p "$ROOT/artifacts/phase1"
cp "$d/old.log" "$ROOT/artifacts/phase1/keyrev-k11-boot1-old-list.log"
cp "$d/active.log" "$ROOT/artifacts/phase1/keyrev-k11-boot2-active.log"
cp "$d/restored.log" "$ROOT/artifacts/phase1/keyrev-k11-boot3-restored.log"
drop_image "$d"

summary "keyrev-tests"
