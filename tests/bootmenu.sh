#!/usr/bin/env bash
#
# tests/bootmenu.sh — photograph the boot manager screen, in QEMU.
#
#   ./tests/bootmenu.sh [default|ember|teal|log]
#
# The argument selects what goes into \ARGUS\BOOTMENU.CFG, and with no argument
# nothing is written at all — which is the point: a normal boot, with no file to
# add, shows the EMBER menu (shared/src/ember.rs, the ARGUS OS V30 REV22 theme).
# The file can only move away from that default: `oxr` draws the measured teal
# interface (shared/src/bootmenu.rs), `log` draws no menu and keeps the plain
# boot log console. `ember` is still accepted and means the same as `default`.
#
# Boots the built image with `\ARGUS\BOOTMENU.CFG` added to the ESP, waits for
# the loader to say it painted the menu, and asks QEMU for a `screendump` while
# the loader is still holding the screen (the menu's own 2000 ms timeout). The
# PNG lands in artifacts/screens/bootmenu-ember-<WxH>.png, at whatever mode the
# loader reported it drew into.
#
# This is a separate script on purpose: it does not touch tests/screens.sh, and
# the boot it photographs is the same proven boot — the same manifest chain, the
# same BootInfo, the same handoff to the kernel. The only difference is the file
# on the ESP, which selects the second screen.
#
# The resolution in the file name is read back out of the loader's own serial
# line and then checked against the PNG's IHDR, so a file whose name says
# 1920x1080 can only exist if its bytes say 1920x1080.
#
# Exit status: 0 when the menu was painted, captured, and the capture is the
# mode that was asked for (`FORCE_MODE`, or whatever the firmware chose).

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

CASE="${1:-default}"
case "$CASE" in
    # The default boot: no \ARGUS\BOOTMENU.CFG on the ESP at all.
    default|ember) CFG_WORD="" ;;
    teal)          CFG_WORD="oxr" ;;
    log)           CFG_WORD="log" ;;
    *) printf '[bootmenu] ERROR: unknown case %s — use default, ember, teal or log\n' "$CASE" >&2; exit 1 ;;
esac

# The mode the firmware is asked for, through `\ARGUS\SCREEN.CFG` on the ESP.
# Empty means "whatever the firmware prefers", which is the 1920x1080 reference
# case. `FORCE_MODE=1366x768 ./tests/bootmenu.sh` photographs the same menu at
# the X250's other panel size; if the firmware refuses the mode the loader says
# so and this script fails rather than writing a file with the wrong size in its
# name.
MODE="${FORCE_MODE:-}"

OUT="$ROOT/artifacts/screens"
WORK="${ARGUS_SCREEN_WORK:-/opt/argus-test/bootmenu}"

QEMU="${QEMU:-qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
IMG="$ROOT/dist/argus-disk.img"

say() { printf '\033[1m[bootmenu]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[bootmenu] ERROR:\033[0m %s\n' "$*" >&2; exit 1; }
pass() { printf '\033[1;32mPASS\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31mFAIL\033[0m %s\n' "$*" >&2; FAILED=1; }
FAILED=0

command -v "$QEMU" >/dev/null 2>&1 || die "$QEMU not found"
[ -f "$IMG" ] || die "$IMG not found — run ./build.sh first"
[ -f "$OVMF_CODE" ] || die "OVMF code blob not found at $OVMF_CODE"
[ -f "$OVMF_VARS" ] || die "OVMF vars blob not found at $OVMF_VARS"

mkdir -p "$OUT" "$WORK"

ppm_to_png() {
    python3 - "$1" "$2" <<'PY'
import struct, sys, zlib

raw, out = sys.argv[1], sys.argv[2]
data = open(raw, "rb").read()
if not data.startswith(b"P6"):
    sys.exit("not a P6 PPM: %r" % data[:8])
parts = data.split(b"\n", 3)
width, height = (int(x) for x in parts[1].split())
pixels = parts[3]
# QEMU writes each row into a 4-byte aligned slot: at 1366 px wide a row is
# 4098 bytes of colour in a 4100-byte slot. The stride is read off the file
# instead of assumed, or every row after the first slides sideways.
row_bytes = width * 3
stride = len(pixels) // height
if len(pixels) % height or stride < row_bytes:
    sys.exit("short PPM: %d bytes for %dx%d" % (len(pixels), width, height))

rows = bytearray()
for y in range(height):
    rows.append(0)                      # PNG filter type 0 (none)
    rows += pixels[y * stride:y * stride + row_bytes]

def chunk(kind, payload):
    return (struct.pack(">I", len(payload)) + kind + payload
            + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF))

png = (b"\x89PNG\r\n\x1a\n"
       + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
       + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
       + chunk(b"IEND", b""))
open(out, "wb").write(png)
print("%dx%d" % (width, height))
PY
}

png_ihdr() {
    python3 - "$1" <<'PY'
import struct, sys
data = open(sys.argv[1], "rb").read()
if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
    sys.exit("no IHDR at offset 12")
width, height = struct.unpack(">II", data[16:24])
print("%dx%d" % (width, height))
PY
}

# --- the image: the built one, plus the one file that selects the menu -------
DIR="$WORK/case"
rm -rf "$DIR"
mkdir -p "$DIR/dist"
cp "$IMG" "$DIR/dist/argus-disk.img"
ESP="$DIR/dist/argus-disk.img@@1M"
# Boot state a previous run left behind would refuse for the wrong reason.
MTOOLS_SKIP_CHECK=1 mdel -i "$ESP" ::/ARGUS/CONFIRM 2>/dev/null || true
cp "$ROOT/dist/esp/ARGUS/FLOOR" "$DIR/dist/floor.seed"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$ESP" "$DIR/dist/floor.seed" ::/ARGUS/FLOOR

# The default case writes nothing: an ESP with no \ARGUS\BOOTMENU.CFG at all is
# exactly the boot a normal machine does, and it is the case worth photographing.
if [ -n "$CFG_WORD" ]; then
    printf '%s\n' "$CFG_WORD" > "$DIR/BOOTMENU.CFG"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$ESP" "$DIR/BOOTMENU.CFG" ::/ARGUS/BOOTMENU.CFG \
        || die "could not put \\ARGUS\\BOOTMENU.CFG on the ESP"
else
    MTOOLS_SKIP_CHECK=1 mdel -i "$ESP" ::/ARGUS/BOOTMENU.CFG 2>/dev/null || true
fi

# The mode, when one was asked for: the same `\ARGUS\SCREEN.CFG` the screens
# test uses, one line, `WxH`.
if [ -n "$MODE" ]; then
    printf '%s\n' "$MODE" > "$DIR/screen.cfg"
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$ESP" "$DIR/screen.cfg" ::/ARGUS/SCREEN.CFG \
        || die "could not put \\ARGUS\\SCREEN.CFG on the ESP"
    say "asking the firmware for $MODE through \\ARGUS\\SCREEN.CFG"
fi

SOCK="$DIR/monitor.sock"
LOG="$DIR/serial.log"
rm -f "$SOCK" "$LOG"
cp "$OVMF_VARS" "$DIR/vars.fd"

# Which display device carries the picture.
#
# QEMU's standard VGA cannot carry 1366x768: its VBE XRES register counts in
# 8-pixel units, so the 1366 the firmware's GOP advertises is silently dropped,
# the device stays 1360 wide while the loader is told 1366, and the capture comes
# back sheared — every row one 6-pixel step further left than the one above it.
# `bochs-display` takes any width, and its mode list carries 1366x768, so a
# forced mode is photographed on that. The 1920x1080 reference stays on the
# standard VGA it was measured on.
DISPLAY_ARGS=()
if [ -n "$MODE" ]; then
    DISPLAY_ARGS=(-vga none -device bochs-display)
fi

if [ -n "$CFG_WORD" ]; then
    say "booting with \\ARGUS\\BOOTMENU.CFG = $CFG_WORD"
else
    say "booting with no \\ARGUS\\BOOTMENU.CFG — the default boot"
fi
"$QEMU" \
    -machine q35 -m 128M -cpu max \
    -drive "if=pflash,format=raw,unit=0,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,unit=1,file=$DIR/vars.fd" \
    -drive "file=$DIR/dist/argus-disk.img,format=raw,if=virtio" \
    -serial "file:$LOG" \
    -monitor "unix:$SOCK,server=on,wait=off" \
    -display none "${DISPLAY_ARGS[@]}" -no-reboot -no-shutdown \
    >"$DIR/qemu.out" 2>&1 &
QPID=$!

if [ "$CASE" = log ]; then
    # The diagnostic path draws nothing, so there is nothing to photograph: the
    # loader's own line saying it skipped the menu is the evidence here.
    MARKER="stage=bootmenu event=skipped path="
else
    MARKER="stage=bootmenu event=painted"
fi
waited=0
while [ "$waited" -lt 600 ]; do
    if [ -f "$LOG" ] && grep -qF "$MARKER" "$LOG" 2>/dev/null; then
        break
    fi
    sleep 0.1
    waited=$((waited + 1))
done
if ! grep -qF "$MARKER" "$LOG" 2>/dev/null; then
    fail "the loader never reported the boot manager screen ($MARKER); see $LOG"
    kill "$QPID" 2>/dev/null
    wait "$QPID" 2>/dev/null
    exit 1
fi

if [ "$CASE" = log ]; then
    if grep -qF 'reason=log_requested' "$LOG"; then
        pass "the log path asks for no menu (reason=log_requested)"
    else
        fail "the log path skipped the menu for some other reason"
    fi
    if grep -qF 'stage=bootmenu event=painted' "$LOG"; then
        fail "the log path drew a menu anyway"
    else
        pass "nothing was painted on the log path"
    fi
else
    # The loader holds the menu for its own 2000 ms timeout after that line, so
    # this sleep lands inside the hold and photographs the menu, not the
    # kernel's block.
    sleep 0.6

REPORTED="$(grep -oE 'stage=bootmenu event=painted path=[^ ]+ canvas=[0-9]+x[0-9]+' "$LOG" \
    | tail -1 | sed -E 's/.*canvas=([0-9]+x[0-9]+)/\1/')"
if [ -z "$REPORTED" ]; then
    fail "the loader painted the menu but never said at what size"
fi

# The mode that was asked for is the mode that has to be photographed: a capture
# at the firmware's own preferred size under a 1366x768 name would be a lie.
if [ -n "$MODE" ] && [ "$REPORTED" != "$MODE" ]; then
    fail "asked for $MODE, the loader painted into $REPORTED — nothing captured"
    printf '        the mode request was not honoured; see %s\n' "$LOG"
    kill "$QPID" 2>/dev/null
    wait "$QPID" 2>/dev/null
    exit 1
fi

if [ "$CASE" = teal ]; then
    PNG="$OUT/bootmenu-${REPORTED:-unknown}.png"
else
    PNG="$OUT/bootmenu-ember-${REPORTED:-unknown}.png"
fi
PPM="$DIR/bootmenu.ppm"
rm -f "$PNG" "$PPM"
python3 - "$SOCK" "$PPM" <<'PY'
import socket, sys, time
sock_path, out = sys.argv[1], sys.argv[2]
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(sock_path)
time.sleep(0.2)
try:
    s.recv(65536)                       # the monitor's greeting
except socket.timeout:
    pass
s.sendall(("screendump %s\n" % out).encode())
time.sleep(1.0)
try:
    s.recv(65536)
except socket.timeout:
    pass
s.close()
PY
fi

# The menu's timeout expires and the loader carries on: the boot this screen
# belongs to still has to reach the handoff, and that is checked below. QEMU is
# left running until it does, or for ten seconds if it does not.
carried=0
while [ "$carried" -lt 100 ]; do
    if grep -qF 'stage=handoff event=jump' "$LOG" 2>/dev/null; then
        break
    fi
    sleep 0.1
    carried=$((carried + 1))
done
python3 - "$SOCK" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
try:
    s.connect(sys.argv[1])
    time.sleep(0.1)
    try:
        s.recv(65536)
    except socket.timeout:
        pass
    s.sendall(b"quit\n")
    time.sleep(0.2)
except OSError:
    pass
s.close()
PY

kill "$QPID" 2>/dev/null
wait "$QPID" 2>/dev/null

if [ "$CASE" != log ]; then
    [ -s "$PPM" ] || die "no screendump written"
    GOT="$(ppm_to_png "$PPM" "$PNG")" || die "could not convert the screendump"
    rm -f "$PPM"
    IHDR="$(png_ihdr "$PNG")" || die "could not read the IHDR of $PNG"

    if [ "$IHDR" != "$REPORTED" ]; then
        fail "$(basename "$PNG") is $IHDR, the loader reported $REPORTED — the name would be a lie"
    else
        pass "$(basename "$PNG") is $IHDR, the canvas the loader reported"
    fi
fi

# The boot must still be a boot: the menu is a screen, not a replacement for the
# handoff.
if [ "$CASE" = log ]; then
    MENU_LINE="reason=log_requested"
else
    MENU_LINE="stage=bootmenu event=hold"
fi
for line in "stage=bootinfo event=sealed" "stage=exit-boot-services result=EFI_SUCCESS" \
            "stage=handoff event=jump" "$MENU_LINE"; do
    if grep -qF "$line" "$LOG"; then
        pass "serial log has \"$line\""
    else
        fail "serial log is missing \"$line\""
    fi
done

printf '\n'
if [ "$FAILED" -ne 0 ]; then
    printf '\033[1;31m[bootmenu] FAIL\033[0m\n' >&2
    exit 1
fi
if [ "$CASE" = log ]; then
    say "no screenshot: the log path draws no menu"
else
    say "screenshot: $PNG"
fi
exit 0
