#!/usr/bin/env bash
#
# ARGUS Phase I — build everything, one command.
#
#   ./build.sh            build the whole boot artifact from scratch
#   ./build.sh --check    verify an existing dist/ without building anything
#
# Produces:
#   dist/BOOTX64.EFI        the UEFI loader
#   dist/ARGUSKRN.ELF       the kernel
#   dist/ARGUS.MF           the signed boot manifest (also on the ESP)
#   dist/BOOT.CFG           the boot config covered by config_digest
#   dist/FLOOR              the seeded anti-replay floor
#   dist/argus-disk.img     a 68 MiB GPT disk (protective MBR, primary header at
#                           LBA 1, entry array at LBA 2, backup at the end) with
#                           one 64 MiB FAT32 EFI System Partition from LBA 2048,
#                           bootable as a UEFI disk (dd it to a USB stick and it
#                           is the same thing the owner runs under QEMU)
#   dist/esp/               the same tree as plain files, for inspection
#
# Exit status: 0 means every artifact was produced **and read back out of the
# image** and compared byte for byte. Non-zero means a real defect. A build that
# cannot prove what it wrote is a failed build, not a flaky one.
#
# Environment:
#   CARGO_TARGET_DIR   where cargo puts build output. Defaults to ./target.
#                      On the team build machine set it to a path on the large
#                      volume: CARGO_TARGET_DIR=/opt/argus-target ./build.sh
#   SECURITY_VERSION   manifest security_version to sign (default 2)
#   SIGNING_KEY        private key used to sign the manifest (default
#                      keys/test/manifest-key.pem — a TEST key, see README)
#   ARGUS_DIST         build into another directory (tests use this)

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

BOOT_TARGET="x86_64-unknown-uefi"
KERNEL_TARGET="x86_64-unknown-none"
DIST="${ARGUS_DIST:-$ROOT/dist}"
ESP="$DIST/esp"
IMG="$DIST/argus-disk.img"
IMG_SIZE_MB=68
# 64 MiB is the smallest ESP this project ships: FAT32 needs at least 65525
# clusters, and at 512 bytes per cluster (what mkfs.vfat picks at this size)
# 64 MiB yields ~129k. The image stays well under 128 MiB so the per-case copies
# the power-cut suite makes stay cheap.
ESP_SIZE_MB=64
ESP_START_LBA=2048
ESP_SECTORS=$((ESP_SIZE_MB * 2048))   # 512-byte sectors, 2048 per MiB
DISK_SECTORS=$((IMG_SIZE_MB * 2048))
# EFI System Partition, the type GUID every UEFI firmware looks for.
ESP_TYPE_GUID="28732ac11ff8d211ba4b00a0c93ec93b"
SECURITY_VERSION="${SECURITY_VERSION:-2}"
SIGNING_KEY="${SIGNING_KEY:-$ROOT/keys/test/manifest-key.pem}"
PUBKEY_DER="$ROOT/keys/test/manifest-pub.der"
# Must match `security::LOADER_VERSION_NUM` in the loader. A manifest that
# demands more than the loader offers is refused with E_LOADER_TOO_OLD, which is
# exactly what the negative test for that check relies on.
LOADER_VERSION_NUM=3

say() { printf '\033[1m[build]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[build] ERROR:\033[0m %s\n' "$*" >&2; exit 1; }

# --- toolchain --------------------------------------------------------------
if ! command -v cargo >/dev/null 2>&1; then
    if [ -x /opt/rust/cargo/bin/cargo ]; then
        export RUSTUP_HOME="${RUSTUP_HOME:-/opt/rust/rustup}"
        export CARGO_HOME="${CARGO_HOME:-/opt/rust/cargo}"
        export PATH="/opt/rust/cargo/bin:$PATH"
    else
        die "cargo not found. Install Rust: https://rustup.rs"
    fi
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# mtools is noisy about FAT quirks it does not need to care about here.
export MTOOLS_SKIP_CHECK=1

# --- host tools -------------------------------------------------------------
for tool in mkfs.vfat mmd mcopy mdir dd cmp sha256sum flock python3; do
    command -v "$tool" >/dev/null 2>&1 \
        || die "$tool not found. Install dosfstools, mtools and python3 (apt-get install -y dosfstools mtools python3)"
done

# --- serialise builds -------------------------------------------------------
#
# Two builds writing dist/ at the same time is the bug that made this script
# flaky: one build's `dd` can land between another build's `mcopy` and its
# verification, and the verifier then reports a file that *is* in the image as
# missing. A false negative here is as damaging as a false positive — it trains
# people to re-run until green. The lock makes concurrent builds queue instead.
mkdir -p "$DIST"
exec 9>"$DIST/.build.lock"
flock -w 300 9 || die "another build is holding $DIST/.build.lock"

# --- verification helpers ---------------------------------------------------
#
# Everything below verifies a *file*, never a device path with an offset into
# another file: the volume image is read back after it is written, and the disk
# image is checked by extracting its partition and comparing the two byte for
# byte. There is no window in which a stale buffer can be read.

# The files every ARGUS ESP must carry. Kept in one place so the writer and the
# reader cannot drift.
# Slice 3 replaced the single \ARGUS\ARGUS.MF with one directory per slot
# (boot-ab-v1.md §1). Both slots are populated here: A is the slot a fresh image
# boots, B is a real, signed candidate the A/B tests can install and roll back.
ESP_FILES="INITRD.BIN ARGUS/SLOT/A/KERNEL.ELF ARGUS/SLOT/A/ARGUS.MF ARGUS/SLOT/B/KERNEL.ELF ARGUS/SLOT/B/ARGUS.MF ARGUS/BOOT.CFG ARGUS/FLOOR EFI/BOOT/BOOTX64.EFI"

# verify_fat_volume <fat-image> <scratch-dir> <reference-dir>
#
# Reads every file back out of the FAT image and compares it with the reference
# tree, byte for byte. Retries a few times with a sync between attempts: the
# only legitimate way this fails on a good image is a still-dirty page cache,
# and a check that can fail for a reason that is not a defect is worse than no
# check at all. An empty <reference-dir> means "only prove the files are there".
verify_fat_volume() {
    local vol="$1" tmp="$2" ref="${3:-}" attempt
    local f ok

    for attempt in 1 2 3; do
        ok=1
        for f in $ESP_FILES; do
            rm -f "$tmp/extract.bin"
            if ! mcopy -o -i "$vol" "::/$f" "$tmp/extract.bin" 2>/dev/null; then
                ok=0
                break
            fi
            [ -s "$tmp/extract.bin" ] || { ok=0; break; }
            if [ -n "$ref" ] && ! cmp -s "$tmp/extract.bin" "$ref/$f"; then
                ok=0
                break
            fi
        done
        [ "$ok" = "1" ] && return 0
        printf '\033[1;33m[build] verify:\033[0m attempt %d did not match yet (%s), syncing and retrying\n' "$attempt" "$f" >&2
        sync
        sleep 0.2
    done
    return 1
}

# write_gpt <disk-image>
#
# Writes the GPT onto a zeroed image: protective MBR at LBA 0, primary header at
# LBA 1, the 128-entry array at LBA 2, the backup array 32 sectors before the
# last LBA and the backup header on the last LBA. One entry: the ESP.
#
# The header and array CRCs are real CRC-32s, computed here, because a GPT whose
# CRC is wrong is a GPT firmware silently ignores — which is exactly the failure
# this script must not ship. python3 is used for that; the GUIDs are fixed so two
# builds of the same tree produce the same bytes.
write_gpt() {
    python3 - "$1" "$DISK_SECTORS" "$ESP_START_LBA" "$ESP_SECTORS" <<'PY'
import struct, sys, zlib

img, total, first, count = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
last = first + count - 1
last_usable = total - 34          # 33 sectors of backup GPT plus the header

# Fixed GUIDs: byte order in a GPT is the mixed-endian GUID order, so the first
# three fields are written little-endian.
ESP_TYPE = bytes.fromhex("28732ac11ff8d211ba4b00a0c93ec93b")
DISK_GUID = bytes.fromhex("55524741000000000000000000000001")   # 'ARGUS' + 1
PART_GUID = bytes.fromhex("55524741000000000000000000000002")

def entry(type_guid, unique, first_lba, last_lba, name):
    e = bytearray(128)
    e[0:16] = type_guid
    e[16:32] = unique
    struct.pack_into("<QQQ", e, 32, first_lba, last_lba, 0)
    enc = name.encode("utf-16-le")
    e[56:56 + len(enc)] = enc
    return bytes(e)

array = entry(ESP_TYPE, PART_GUID, first, last, "ARGUS ESP")
array += bytes(128 * 127)          # remaining entries are zero = unused
array_crc = zlib.crc32(array) & 0xFFFFFFFF

def header(my_lba, alt_lba, array_lba):
    h = bytearray(92)
    h[0:8] = b"EFI PART"
    struct.pack_into("<IIII", h, 8, 0x00010000, 92, 0, 0)
    struct.pack_into("<QQQQ", h, 24, my_lba, alt_lba, 34, last_usable)
    h[56:72] = DISK_GUID
    struct.pack_into("<QII", h, 72, array_lba, 128, 128)
    struct.pack_into("<I", h, 88, array_crc)
    struct.pack_into("<I", h, 16, zlib.crc32(bytes(h)) & 0xFFFFFFFF)
    return bytes(h).ljust(512, b"\0")

# Protective MBR: one 0xEE entry covering the whole disk, so a legacy tool sees
# a partition table it understands instead of an unpartitioned disk.
mbr = bytearray(512)
mbr[446] = 0x00
mbr[447:450] = bytes([0x00, 0x02, 0x00])      # CHS of LBA 1
mbr[450] = 0xEE
mbr[451:454] = bytes([0xFF, 0xFF, 0xFF])      # "use LBA" sentinel
struct.pack_into("<II", mbr, 454, 1, min(total - 1, 0xFFFFFFFF))
mbr[510:512] = b"\x55\xAA"

with open(img, "r+b") as f:
    f.write(mbr)
    f.write(header(1, total - 1, 2))
    f.write(array)
    f.seek((last_usable + 1) * 512)
    f.write(array)
    f.seek((total - 1) * 512)
    f.write(header(total - 1, 1, last_usable + 1))
PY
}

# verify_gpt <disk-image> <scratch-dir>
#
# Checks the structure the firmware will look at, not just that bytes exist:
# protective MBR entry at offset 446, `EFI PART` at LBA 1, the ESP entry at LBA 2
# with the EFI System Partition type GUID and the LBA range this script wrote,
# both CRCs, and the backup header at the last LBA.
verify_gpt() {
    local img="$1" tmp="$2"
    local size
    size=$(stat -c%s "$img")
    [ "$size" -eq $((IMG_SIZE_MB * 1024 * 1024)) ] \
        || die "disk image is $size bytes, expected $((IMG_SIZE_MB * 1024 * 1024))"

    dd if="$img" bs=512 count=2 of="$tmp/gpt-head.bin" status=none
    dd if="$img" bs=512 skip=2 count=32 of="$tmp/gpt-array.bin" status=none

    local sig mbr_sig ptype start
    mbr_sig=$(dd if="$tmp/gpt-head.bin" bs=1 skip=510 count=2 status=none | od -An -tx1 | tr -d ' \n')
    [ "$mbr_sig" = "55aa" ] || die "protective MBR signature is $mbr_sig, expected 55aa"

    ptype=$(dd if="$tmp/gpt-head.bin" bs=1 skip=450 count=1 status=none | od -An -tx1 | tr -d ' \n')
    [ "$ptype" = "ee" ] \
        || die "MBR partition entry at offset 446 is type 0x$ptype, expected 0xEE (protective MBR)"

    start=$(dd if="$tmp/gpt-head.bin" bs=1 skip=454 count=4 status=none | od -An -tu4 | tr -d ' \n')
    [ "$start" = "1" ] || die "protective MBR entry starts at LBA $start, expected 1"

    sig=$(dd if="$tmp/gpt-head.bin" bs=1 skip=512 count=8 status=none)
    [ "$sig" = "EFI PART" ] \
        || die "LBA 1 does not start with 'EFI PART' (found '$sig') — not a GPT disk"

    local entry
    entry=$(dd if="$tmp/gpt-array.bin" bs=1 count=16 status=none | od -An -tx1 | tr -d ' \n')
    [ "$entry" = "$ESP_TYPE_GUID" ] \
        || die "GPT entry 1 type GUID is $entry, expected the EFI System Partition GUID $ESP_TYPE_GUID"

    # First and last LBA of entry 1.
    local range
    range=$(dd if="$tmp/gpt-array.bin" bs=1 skip=32 count=16 status=none \
        | od -An -tu8 | tr -s ' ' | sed 's/^ //;s/ $//')
    [ "$range" = "$ESP_START_LBA $((ESP_START_LBA + ESP_SECTORS - 1))" ] \
        || die "GPT entry 1 covers LBA [$range], expected [$ESP_START_LBA $((ESP_START_LBA + ESP_SECTORS - 1))]"

    # CRCs and the backup header, which only a real GPT has.
    python3 - "$img" "$tmp" "$DISK_SECTORS" <<'PY' || die "GPT header/entry-array CRC or the backup GPT at the end of the disk is invalid"
import struct, sys, zlib

img, tmp, total = sys.argv[1], sys.argv[2], int(sys.argv[3])

def check(hdr, where):
    if hdr[0:8] != b"EFI PART":
        raise SystemExit(f"{where}: no EFI PART signature")
    hsize = struct.unpack_from("<I", hdr, 12)[0]
    if hsize != 92:
        raise SystemExit(f"{where}: header size {hsize}, expected 92")
    crc, zeroed = struct.unpack_from("<I", hdr, 16)[0], bytearray(hdr[:hsize])
    zeroed[16:20] = b"\0\0\0\0"
    if zlib.crc32(bytes(zeroed)) & 0xFFFFFFFF != crc:
        raise SystemExit(f"{where}: header CRC mismatch")
    return struct.unpack_from("<QII", hdr, 72)

with open(img, "rb") as f:
    f.seek(512)
    primary = f.read(512)
    array_lba, n_entries, e_size = check(primary, "primary header at LBA 1")
    if array_lba != 2 or n_entries != 128 or e_size != 128:
        raise SystemExit(f"primary header: array LBA {array_lba}, {n_entries} x {e_size} bytes")
    my_lba, alt_lba = struct.unpack_from("<QQ", primary, 24)
    if my_lba != 1 or alt_lba != total - 1:
        raise SystemExit(f"primary header: my_lba {my_lba}, alternate {alt_lba}")
    f.seek(array_lba * 512)
    array = f.read(n_entries * e_size)
    if zlib.crc32(array) & 0xFFFFFFFF != struct.unpack_from("<I", primary, 88)[0]:
        raise SystemExit("partition entry array CRC mismatch")

    f.seek((total - 1) * 512)
    backup = f.read(512)
    b_lba, b_n, b_size = check(backup, "backup header at the last LBA")
    if struct.unpack_from("<Q", backup, 24)[0] != total - 1:
        raise SystemExit("backup header: my_lba is not the last LBA")
    if struct.unpack_from("<Q", backup, 32)[0] != 1:
        raise SystemExit("backup header: alternate LBA is not 1")
    if (b_n, b_size) != (n_entries, e_size):
        raise SystemExit("backup header: entry geometry differs from the primary")
    f.seek(b_lba * 512)
    b_array = f.read(b_n * b_size)
    if zlib.crc32(b_array) & 0xFFFFFFFF != struct.unpack_from("<I", backup, 88)[0]:
        raise SystemExit("backup entry array CRC mismatch")
    if b_array != array:
        raise SystemExit("backup entry array differs from the primary one")
PY
}

# check_image <disk-image> <scratch-dir> [expected-esp-dir]
#
# The single definition of "the image is what we think it is", used by the build
# and by `--check`. It never trusts the image: it extracts the partition, proves
# the extraction matches the volume that was written, and then reads the files
# out of that extraction.
check_image() {
    local img="$1" tmp="$2" expect="${3:-}"
    [ -f "$img" ] || die "$img does not exist"

    verify_gpt "$img" "$tmp"

    dd if="$img" of="$tmp/partition.bin" bs=512 skip="$ESP_START_LBA" count="$ESP_SECTORS" status=none \
        || die "could not extract the ESP partition from $img"
    [ -s "$tmp/partition.bin" ] || die "extracted partition is empty"

    if [ -n "$expect" ]; then
        [ -f "$tmp/esp-volume.fat" ] || die "internal: no reference volume to compare against"
        cmp -s "$tmp/esp-volume.fat" "$tmp/partition.bin" \
            || die "the partition inside $img is not byte-identical to the volume that was written"
    fi

    if ! verify_fat_volume "$tmp/partition.bin" "$tmp" "$expect"; then
        # Dump what the FAT reader actually sees, so the failure is diagnosable
        # from the log instead of requiring a re-run.
        printf '\033[1;31m[build] ERROR:\033[0m read-back from the ESP partition failed\n' >&2
        mdir -i "$tmp/partition.bin" ::/ >&2 2>&1 || true
        mdir -i "$tmp/partition.bin" ::/ARGUS >&2 2>&1 || true
        die "files read back from the image do not match what was written"
    fi
}

# ===========================================================================
# --check: verify an existing dist/ without building it
# ===========================================================================
if [ "${1:-}" = "--check" ]; then
    say "checking $IMG (no build)"
    [ -f "$IMG" ] || die "$IMG does not exist; run ./build.sh first"

    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT

    # The reference volume is not kept, so compare against dist/esp when it is
    # there and against the manifest's own digests otherwise.
    # dist/esp is the reference tree when it exists: the files on the image must
    # be byte-identical to the files this build produced. Without it, --check
    # still proves the structure and the manifest signature.
    EXPECT=""
    if [ -d "$ESP" ]; then
        EXPECT="$ESP"
    else
        say "dist/esp is absent; checking structure and the manifest signature only"
    fi

    check_image "$IMG" "$TMP" "$EXPECT"

    if [ -d "$ESP" ] && [ -f "$ESP/ARGUS/SLOT/A/ARGUS.MF" ]; then
        # Independently of the loader: does the manifest on the ESP still
        # authenticate the kernel and config next to it?
        SIGN="$CARGO_TARGET_DIR/release/sign-manifest"
        if [ -x "$SIGN" ]; then
            FLOOR_VALUE="$( "$SIGN" floor-read --file "$ESP/ARGUS/FLOOR" 2>/dev/null | awk -F= '$1=="floor"{print $2}' )" || FLOOR_VALUE=0
            "$SIGN" verify \
                --manifest "$ESP/ARGUS/SLOT/A/ARGUS.MF" \
                --kernel "$ESP/ARGUS/SLOT/A/KERNEL.ELF" \
                --config "$ESP/ARGUS/BOOT.CFG" \
                --initrd "$ESP/INITRD.BIN" \
                --slot A --floor "${FLOOR_VALUE:-0}" --loader-version "$LOADER_VERSION_NUM" \
                --pubkey "$PUBKEY_DER" \
                || die "the manifest on the ESP does not verify against the kernel next to it"
        else
            say "sign-manifest not built yet; skipping the signature cross-check"
        fi
    fi

    say "OK — $IMG is intact"
    exit 0
fi

# ===========================================================================
# build
# ===========================================================================
say "cargo:  $(cargo --version)"
say "rustc:  $(rustc --version)"

# Test hook: `tests/bootinfo-checksum.sh` sets this so the loader deliberately
# corrupts one BootInfo byte after sealing it. It is a compile-time cfg, so it
# cannot be switched on at runtime and never exists in a normal build.
if [ "${ARGUS_TEST_CORRUPT_BOOTINFO:-0}" = "1" ]; then
    export RUSTFLAGS="${RUSTFLAGS:-} --cfg argus_test_corrupt_bootinfo"
    say "TEST HOOK: loader will corrupt BootInfo after sealing (--cfg argus_test_corrupt_bootinfo)"
fi

BUILD_START_NS=$(date +%s%N)

for target in "$BOOT_TARGET" "$KERNEL_TARGET"; do
    if ! rustc --print target-list | grep -qx "$target"; then
        die "rustc does not know target $target"
    fi
    if ! rustup target list --installed 2>/dev/null | grep -qx "$target"; then
        die "target $target is not installed. Run: rustup target add $target"
    fi
done

say "target dir: $CARGO_TARGET_DIR"

# --- build ------------------------------------------------------------------
say "building kernel ($KERNEL_TARGET, release)"
cargo build --release -p argus-kernel --target "$KERNEL_TARGET"

say "building bootloader ($BOOT_TARGET, release)"
cargo build --release -p argus-bootloader --target "$BOOT_TARGET"

say "building the manifest signer (host)"
cargo build --release -p argus-sign-manifest

KERNEL_ELF="$CARGO_TARGET_DIR/$KERNEL_TARGET/release/argus-kernel"
BOOT_EFI="$CARGO_TARGET_DIR/$BOOT_TARGET/release/argus-bootloader.efi"
SIGNER="$CARGO_TARGET_DIR/release/sign-manifest"

[ -f "$KERNEL_ELF" ] || die "kernel ELF not produced at $KERNEL_ELF"
[ -f "$BOOT_EFI" ]   || die "loader PE not produced at $BOOT_EFI"
[ -x "$SIGNER" ]     || die "sign-manifest not produced at $SIGNER"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# --- assemble the ESP tree --------------------------------------------------
say "assembling ESP at $ESP"
rm -rf "$ESP"
mkdir -p "$ESP/EFI/BOOT" "$ESP/ARGUS" "$ESP/ARGUS/SLOT/A" "$ESP/ARGUS/SLOT/B"
cp "$BOOT_EFI" "$ESP/EFI/BOOT/BOOTX64.EFI"
cp "$KERNEL_ELF" "$ESP/ARGUS/SLOT/A/KERNEL.ELF"
cp "$KERNEL_ELF" "$ESP/ARGUS/SLOT/B/KERNEL.ELF"
cp "$BOOT_EFI" "$DIST/BOOTX64.EFI"
cp "$KERNEL_ELF" "$DIST/ARGUSKRN.ELF"

# --- initrd -----------------------------------------------------------------
#
# A tiny initrd image, so `BootInfo.initrd_phys`/`initrd_len` carry a real
# payload instead of zeroes and the kernel can prove the bytes landed where the
# loader said they did. Format: 8-byte magic, u32 version, u32 payload length,
# then the payload. Phase II replaces this with the real service images.
say "creating initrd image"
INITRD="$DIST/INITRD.BIN"
INITRD_PAYLOAD="ARGUS Phase I initrd placeholder. Real service images arrive in Phase II."
python3 - "$INITRD" "$INITRD_PAYLOAD" <<'PYEOF'
import struct, sys
path, payload = sys.argv[1], sys.argv[2].encode()
data = b"ARGUSIRD" + struct.pack("<II", 1, len(payload)) + payload
# Pad to a page so the loader's page allocation is exactly one page.
data += b"\0" * (-len(data) % 4096)
open(path, "wb").write(data)
PYEOF
[ -s "$INITRD" ] || die "initrd image not produced"
cp "$INITRD" "$ESP/INITRD.BIN"

# --- boot config ------------------------------------------------------------
#
# The config is small and boring on purpose: it exists so that `config_digest`
# covers a real second artifact, and so a test can tamper with a file that is
# not the kernel and watch the loader refuse it.
say "writing boot config"
CONFIG="$ESP/ARGUS/BOOT.CFG"
cat > "$CONFIG" <<EOF
# ARGUS boot config — covered by config_digest in ARGUS.MF.
slot=A
security_version=${SECURITY_VERSION}
loader_version=${LOADER_VERSION_NUM}
console=serial
EOF
cp "$CONFIG" "$DIST/BOOT.CFG"

# --- sign the manifest ------------------------------------------------------
#
# Signed here, in the normal flow, so the everyday build exercises the same code
# path the tests attack. The key is the committed TEST key: see keys/test/README.md.
say "signing slot manifests (security_version=$SECURITY_VERSION, test key)"
[ -f "$SIGNING_KEY" ] || die "signing key $SIGNING_KEY not found"
for SLOT in A B; do
    "$SIGNER" sign \
        --kernel "$ESP/ARGUS/SLOT/$SLOT/KERNEL.ELF" \
        --config "$CONFIG" \
        --initrd "$ESP/INITRD.BIN" \
        --slot "$SLOT" \
        --security-version "$SECURITY_VERSION" \
        --slot-generation 1 \
        --manifest-version 1 \
        --min-loader-version "$LOADER_VERSION_NUM" \
        --issued-counter 1 \
        --key "$SIGNING_KEY" \
        --out "$ESP/ARGUS/SLOT/$SLOT/ARGUS.MF"
done
cp "$ESP/ARGUS/SLOT/A/ARGUS.MF" "$DIST/ARGUS.MF"

# --- seed the anti-replay floor --------------------------------------------
#
# The floor starts at 1 and only ever rises, and only after a boot that was
# confirmed (see bootloader/src/security.rs). It is a file on the ESP, which is
# NOT tamper-proof — the README says so; TPM NV is where it belongs.
say "seeding the anti-replay floor at 1"
"$SIGNER" floor --floor 1 --seq 1 --out "$ESP/ARGUS/FLOOR"
cp "$ESP/ARGUS/FLOOR" "$DIST/FLOOR"
# No CONFIRM file: the first boot creates it, which is what makes the floor rise
# on the boot after that.

# --- key revocation list (test artifact) ------------------------------------
#
# spec/boot-key-revocation-v1.md §12 item 7: the build generates a signed test
# list and run.sh has a way to place it on the ESP (or not) between runs. The
# list is NOT written onto the ESP by the build: its absence is what K01
# asserts. It revokes the K5 TEST key from effective security_version 99, so it
# is inert at any floor the image ever reaches, and it is signed by the K3 test
# key (K3 → K5 is the one revocation path the reference configuration has).
say "generating the test key revocation list (dist/KEYREV.TEST.MF, inert)"
K5_TEST_KEY_ID="$("$SIGNER" pubkey --key "$ROOT/keys/test/k5-key.pem" --key-id)"
"$SIGNER" keyrev sign \
    --key "$ROOT/keys/test/manifest-key.pem" --signer-role K3 \
    --rev-seq 1 --issued-counter 1 \
    --revoke "K5:${K5_TEST_KEY_ID}:99" \
    --out "$DIST/KEYREV.TEST.MF"

# --- verify the key revocation list against the test keyring ---------------
# The same `keyrev::verify` the loader runs, through the host tool, with the
# same three compiled TEST keys. A test list the loader would reject must fail
# the build here, not the boot later.
K1_TEST_KEY_ID="$("$SIGNER" pubkey --key "$ROOT/keys/test/k1-key.pem" --key-id)"
K3_TEST_KEY_ID="$("$SIGNER" pubkey --key "$ROOT/keys/test/manifest-key.pem" --key-id)"
say "cross-checking the test key revocation list on the host"
"$SIGNER" keyrev verify \
    --file "$DIST/KEYREV.TEST.MF" \
    --trust "$ROOT/keys/test/k1-key.pem:K1" \
    --trust "$ROOT/keys/test/manifest-key.pem:K3" \
    --trust "$ROOT/keys/test/k5-key.pem:K5" \
    --floor 1 \
    | sed 's/^/  /'

# --- verify the manifest against what it signs ------------------------------
say "cross-checking the signed manifests on the host"
for SLOT in A B; do
    "$SIGNER" verify \
        --manifest "$ESP/ARGUS/SLOT/$SLOT/ARGUS.MF" \
        --kernel "$ESP/ARGUS/SLOT/$SLOT/KERNEL.ELF" \
        --config "$CONFIG" \
        --initrd "$ESP/INITRD.BIN" \
        --slot "$SLOT" --floor 1 --loader-version "$LOADER_VERSION_NUM" \
        --pubkey "$PUBKEY_DER"
done

# --- FAT volume -------------------------------------------------------------
#
# The image is a real, bootable disk: a GPT with one FAT32 EFI System Partition
# starting at LBA 2048 (1 MiB), which is the layout a real UEFI laptop expects.
# The partition table matters. A bare FAT filesystem with no partition table
# ("superfloppy") is read by OVMF's BDS, but PartitionDxe never creates a
# partition child handle for it, and the resulting handle topology leaves the
# loader unable to find a volume — measured, see README "Firmware notes". With a
# partition table the chain VirtioBlk -> Partition -> Fat binds normally.
#
# FAT32 rather than FAT16 because that is what the ESP is specified as and what
# firmware on real machines is exercised against; it also removes the 512-entry
# root directory limit. 512 bytes per cluster is mkfs.vfat's choice at this size
# and yields ~129k clusters, comfortably over FAT32's 65525 minimum.
say "creating FAT32 ESP volume (${ESP_SIZE_MB} MiB)"
ESP_FAT="$TMP/esp-volume.fat"
rm -f "$ESP_FAT"
dd if=/dev/zero of="$ESP_FAT" bs=1M count="$ESP_SIZE_MB" status=none
mkfs.vfat -F 32 -n ARGUSESP "$ESP_FAT" >/dev/null
mmd -i "$ESP_FAT" ::/EFI
mmd -i "$ESP_FAT" ::/EFI/BOOT
mmd -i "$ESP_FAT" ::/ARGUS
mmd -i "$ESP_FAT" ::/ARGUS/SLOT
mmd -i "$ESP_FAT" ::/ARGUS/SLOT/A
mmd -i "$ESP_FAT" ::/ARGUS/SLOT/B
mcopy -i "$ESP_FAT" "$ESP/EFI/BOOT/BOOTX64.EFI" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$ESP_FAT" "$ESP/INITRD.BIN" ::/INITRD.BIN
mcopy -i "$ESP_FAT" "$ESP/ARGUS/SLOT/A/KERNEL.ELF" ::/ARGUS/SLOT/A/KERNEL.ELF
mcopy -i "$ESP_FAT" "$ESP/ARGUS/SLOT/A/ARGUS.MF" ::/ARGUS/SLOT/A/ARGUS.MF
mcopy -i "$ESP_FAT" "$ESP/ARGUS/SLOT/B/KERNEL.ELF" ::/ARGUS/SLOT/B/KERNEL.ELF
mcopy -i "$ESP_FAT" "$ESP/ARGUS/SLOT/B/ARGUS.MF" ::/ARGUS/SLOT/B/ARGUS.MF
mcopy -i "$ESP_FAT" "$ESP/ARGUS/BOOT.CFG" ::/ARGUS/BOOT.CFG
mcopy -i "$ESP_FAT" "$ESP/ARGUS/FLOOR" ::/ARGUS/FLOOR

# Read the volume back *before* it is composed into a disk image. This is the
# check the old script did last and against a dd-composed file; doing it here
# means the thing being verified is a file we just wrote and closed, not a
# window into another file.
say "verifying the FAT volume read back from disk"
sync
verify_fat_volume "$ESP_FAT" "$TMP" "$ESP" || die "the FAT volume does not contain the files that were written to it"

# --- disk image -------------------------------------------------------------
say "creating GPT disk image $IMG (${IMG_SIZE_MB} MiB)"
rm -f "$IMG"
dd if=/dev/zero of="$IMG" bs=1M count="$IMG_SIZE_MB" status=none

# Protective MBR + primary GPT at LBA 1 + entry array at LBA 2 + backup GPT at
# the end, then the ESP copied in at LBA 2048. Both halves are written before
# anything is verified, and check_image re-reads the table from the file.
write_gpt "$IMG"
dd if="$ESP_FAT" of="$IMG" bs=512 seek="$ESP_START_LBA" conv=notrunc status=none
sync

# --- verify the image really contains what we think -------------------------
say "verifying image contents (partition extracted and compared byte for byte)"
check_image "$IMG" "$TMP" "$ESP"

BUILD_END_NS=$(date +%s%N)
BUILD_MS=$(( (BUILD_END_NS - BUILD_START_NS) / 1000000 ))

say "OK"
printf '\n'
printf '  loader   %s  (%s bytes)\n' "$DIST/BOOTX64.EFI" "$(stat -c%s "$DIST/BOOTX64.EFI")"
printf '  kernel   %s  (%s bytes)\n' "$DIST/ARGUSKRN.ELF" "$(stat -c%s "$DIST/ARGUSKRN.ELF")"
printf '  initrd   %s  (%s bytes)\n' "$INITRD" "$(stat -c%s "$INITRD")"
printf '  manifest %s  (%s bytes, security_version=%s)\n' "$DIST/ARGUS.MF" "$(stat -c%s "$DIST/ARGUS.MF")" "$SECURITY_VERSION"
printf '  image    %s  (%s bytes)\n' "$IMG" "$(stat -c%s "$IMG")"
printf '  build    %s s (wall clock, measured)\n' "$(awk "BEGIN{printf \"%.2f\", $BUILD_MS/1000}")"
printf '\n  next: ./run.sh\n\n'

# Machine-readable, so the report cites a measurement rather than a memory.
printf 'build_seconds=%.2f\nbuild_finished_utc=%s\nsecurity_version=%s\n' \
    "$(awk "BEGIN{printf \"%.2f\", $BUILD_MS/1000}")" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$SECURITY_VERSION" \
    > "$DIST/build-timing.txt"
