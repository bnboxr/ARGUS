#!/usr/bin/env bash
#
# Negative tests: a corrupted kernel must be rejected with its own named error
# code, the loader must NOT jump to it, and `run.sh` must exit non-zero.
#
#   ./tests/negative-tests.sh
#
# Two gates can stop a corrupted kernel, and both are tested separately, because
# a single case per corruption cannot tell them apart:
#
#   * the signed-manifest gate runs first, so a corrupted kernel under the
#     *unmodified* manifest stops at E_KERNEL_DIGEST (or E_KERNEL_LEN when the
#     corruption changes the length — the digest case below therefore pads the
#     truncated file back to the built kernel's size, so the only difference
#     left is the digest itself);
#   * the ELF parser's own bounds checks, reached only when the corrupted
#     kernel is correctly signed with the test key. Each corruption is then
#     re-signed and must produce the parser's own code:
#
#   1. bad e_ident magic             -> E_MAGIC
#   2. truncated program header table -> E_PHDR_TRUNCATED
#   3. p_vaddr outside usable RAM    -> E_VADDR_UNUSABLE
#   4. overlapping p_paddr, disjoint p_vaddr -> E_SEGMENTS_OVERLAP
#   5. p_memsz above the loader ceiling      -> E_SEGMENT_TOO_LARGE
#   6. kernel file absent            -> E_KERNEL_UNREADABLE (reason=not_found)
#
# Each case builds its own copy of the disk image, so nothing here can leave a
# corrupted kernel behind in dist/.

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# shellcheck source=tests/lib.sh
. "$ROOT/tests/lib.sh"

SIGN="${CARGO_TARGET_DIR:-$ROOT/target}/release/sign-manifest"
[ -x "$SIGN" ] || { printf 'FAIL: %s not built; run ./build.sh first\n' "$SIGN"; exit 1; }

# The kernel the manifest in dist/ actually signs is the one inside the ESP.
KERNEL="$ROOT/dist/esp/ARGUS/SLOT/A/KERNEL.ELF"
if [ ! -f "$KERNEL" ]; then
    KERNEL="${CARGO_TARGET_DIR:-$ROOT/target}/x86_64-unknown-none/release/argus-kernel"
fi
CONFIG="$ROOT/dist/esp/ARGUS/BOOT.CFG"
INITRD="$ROOT/dist/esp/INITRD.BIN"
KEY="$ROOT/keys/test/manifest-key.pem"
[ -f "$KERNEL" ] || { echo "build first: ./build.sh"; exit 2; }
[ -f "$ROOT/dist/argus-disk.img" ] || { echo "build first: ./build.sh"; exit 2; }
[ -f "$CONFIG" ] && [ -f "$INITRD" ] && [ -f "$KEY" ] || { echo "build first: ./build.sh"; exit 2; }

WORK="$WORK_ROOT/elf"
rm -rf "$WORK"; mkdir -p "$WORK"
python3 "$ROOT/tests/corrupt.py" "$KERNEL" "$WORK" >/dev/null

printf '\033[1m[negative] corrupted-ELF tests\033[0m\n'

# resign <out> <kernel-file> — a manifest over *that* kernel, signed with the
# test key. Same shape as the manifest build.sh produces, so the only thing the
# loader can object to is the kernel's own content.
resign() {
    local out="$1" k="$2"
    "$SIGN" sign --kernel "$k" --config "$CONFIG" --initrd "$INITRD" \
        --slot A --security-version 2 --slot-generation 1 --manifest-version 1 \
        --min-loader-version 3 --issued-counter 1 \
        --key "$KEY" --out "$out" >/dev/null 2>&1 \
        || { printf 'FAIL: could not sign a manifest over %s\n' "$k"; exit 2; }
}

run_case() { # <name> <kernel-file|-> <manifest-file|stock> <expected-code> <expected-detail-substring>
    local name="$1" kfile="$2" mfile="$3" code="$4" detail="$5"
    local dir="$WORK/$name"
    local img
    img="$(new_image "$dir")"

    if [ "$kfile" = "-" ]; then
        remove_kernel "$img"
    else
        put_kernel "$img" "$kfile"
    fi
    if [ "$mfile" != "stock" ]; then
        put_file "$img" "$mfile" ::/ARGUS/SLOT/A/ARGUS.MF
    fi

    local rc
    rc="$(boot "$dir" "$name")"
    local log="$dir/$name.log"

    printf '\n-- %s (expecting %s) --\n' "$name" "$code"
    expect_nonzero "$rc" "$name"
    expect_contains "$log" "code=$code" "$name"
    if [ -n "$detail" ]; then
        expect_contains "$log" "$detail" "$name detail"
    fi
    expect_absent "$log" "[ARGUS-KERNEL] stage=entry event=banner" "$name no kernel banner"
    expect_absent "$log" "stage=handoff event=jump" "$name no handoff"
    show_evidence "$log" "elf-validate|kernel-digest result=REFUSED|kernel-read result=REFUSED|stage=handoff result=REFUSED" "$name"
    drop_image "$dir"
}

# digest_case <name> <corrupted-elf>
# The corruption under the manifest as built: the signed-manifest gate has to
# refuse it before the ELF parser is reached.
digest_case() {
    local name="$1" elf="$2" padded="$WORK/$1-samelength.elf"
    cp "$elf" "$padded"
    truncate -s "$(stat -c%s "$KERNEL")" "$padded"
    run_case "$name-wrongdigest" "$padded" stock E_KERNEL_DIGEST "signed digest"
}

# parse_case <name> <corrupted-elf> <code> <detail>
# The same corruption, correctly signed: the manifest gate passes and the ELF
# parser's bounds checks are what has to catch it.
parse_case() {
    local name="$1" elf="$2" code="$3" detail="$4" mf="$WORK/$1.mf"
    resign "$mf" "$elf"
    run_case "$name-parser" "$elf" "$mf" "$code" "$detail"
}

digest_case bad-magic      "$WORK/bad-magic.elf"
parse_case  bad-magic      "$WORK/bad-magic.elf"      E_MAGIC           "e_ident"

digest_case truncated-phdr "$WORK/truncated-phdr.elf"
parse_case  truncated-phdr "$WORK/truncated-phdr.elf" E_PHDR_TRUNCATED  "program header"

digest_case vaddr-unusable "$WORK/vaddr-unusable.elf"
parse_case  vaddr-unusable "$WORK/vaddr-unusable.elf" E_VADDR_UNUSABLE  "usable"

digest_case paddr-overlap "$WORK/paddr-overlap.elf"
parse_case  paddr-overlap "$WORK/paddr-overlap.elf" E_SEGMENTS_OVERLAP "overlap in memory"

digest_case memsz-too-large "$WORK/memsz-too-large.elf"
parse_case  memsz-too-large "$WORK/memsz-too-large.elf" E_SEGMENT_TOO_LARGE "p_memsz exceeds the loader ceiling"

run_case kernel-missing "-" stock E_KERNEL_UNREADABLE "not_found"

summary "negative-tests"
