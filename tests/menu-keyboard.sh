#!/usr/bin/env bash
#
# tests/menu-keyboard.sh — the boot menu's keyboard path, its real countdown,
# and the entries built from AB.META, in QEMU with sendkey + screendump.
#
#   ./tests/menu-keyboard.sh
#
# Three boots, each on a fresh copy of dist/argus-disk.img (never dist itself):
#
#   default  no key pressed: the countdown expires, the default entry boots,
#            the serial log says so, and a screenshot is taken during the hold.
#   nav      `↓` moves the selection (screenshot: second row selected),
#            `Enter` activates it: the log-console entry runs and the log names
#            it; a second screenshot shows the log console it left on screen.
#   stop     any key stops the countdown: after the key the log shows
#            `event=key ... countdown=stopped`, no timeout line appears while
#            the remaining time passes, and only `Enter` launches the entry.
#
# Evidence written (and meant to be committed):
#   artifacts/screens/menu-keyboard-default-<WxH>.png
#   artifacts/screens/menu-keyboard-selected-<WxH>.png
#   artifacts/screens/menu-keyboard-logconsole-<WxH>.png
#   artifacts/phase1/menu-keyboard-{default,nav,stop}.log
#
# Exit status 0 only when every case passes.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

OUT="$ROOT/artifacts/screens"
LOGS="$ROOT/artifacts/phase1"
WORK="${ARGUS_KBD_WORK:-/opt/argus-test/menu-keyboard}"
QEMU="${QEMU:-qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
IMG="$ROOT/dist/argus-disk.img"

say() { printf '\033[1m[menu-keyboard]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[menu-keyboard] ERROR:\033[0m %s\n' "$*" >&2; exit 1; }
pass() { printf '\033[1;32mPASS\033[0m %s\n' "$*"; }
FAILED=0
fail() { printf '\033[1;31mFAIL\033[0m %s\n' "$*" >&2; FAILED=1; }

command -v "$QEMU" >/dev/null 2>&1 || die "$QEMU not found"
[ -f "$IMG" ] || die "$IMG not found — run ./build.sh first"
[ -f "$OVMF_CODE" ] || die "OVMF code blob not found at $OVMF_CODE"
[ -f "$OVMF_VARS" ] || die "OVMF vars blob not found at $OVMF_VARS"
mkdir -p "$OUT" "$LOGS" "$WORK"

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
row_bytes = width * 3
stride = len(pixels) // height
if len(pixels) % height or stride < row_bytes:
    sys.exit("short PPM: %d bytes for %dx%d" % (len(pixels), width, height))
rows = bytearray()
for y in range(height):
    rows.append(0)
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

mon() {
    python3 - "$1" "$2" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(15)
s.connect(sys.argv[1])
time.sleep(0.15)
try: s.recv(65536)
except socket.timeout: pass
s.sendall((sys.argv[2] + "\n").encode())
time.sleep(0.35)
try: s.recv(65536)
except socket.timeout: pass
s.close()
PY
}

# wait_for <log> <fixed string> <seconds>
wait_for() {
    local log="$1" marker="$2" limit="${3:-40}" n=0
    while [ "$n" -lt $((limit * 20)) ]; do
        if [ -f "$log" ] && grep -qF -- "$marker" "$log" 2>/dev/null; then
            return 0
        fi
        sleep 0.05
        n=$((n + 1))
    done
    return 1
}

# run_case <name>  — boots QEMU on a fresh image, leaves it to the per-case
# body; defines $DIR $LOG $SOCK, sets CASE_LOG.
boot() {
    local name="$1"
    DIR="$WORK/$name"
    rm -rf "$DIR"
    mkdir -p "$DIR/dist"
    cp "$IMG" "$DIR/dist/argus-disk.img"
    cp "$OVMF_VARS" "$DIR/vars.fd"
    ESP="$DIR/dist/argus-disk.img@@1M"
    MTOOLS_SKIP_CHECK=1 mdel -i "$ESP" ::/ARGUS/CONFIRM 2>/dev/null || true
    MTOOLS_SKIP_CHECK=1 mcopy -o -i "$ESP" "$ROOT/dist/esp/ARGUS/FLOOR" ::/ARGUS/FLOOR \
        || die "could not seed FLOOR"
    LOG="$DIR/serial.log"
    SOCK="$DIR/monitor.sock"
    rm -f "$LOG" "$SOCK"
    "$QEMU" \
        -machine q35 -m 128M -cpu max \
        -drive "if=pflash,format=raw,unit=0,readonly=on,file=$OVMF_CODE" \
        -drive "if=pflash,format=raw,unit=1,file=$DIR/vars.fd" \
        -drive "file=$DIR/dist/argus-disk.img,format=raw,if=virtio" \
        -serial "file:$LOG" \
        -monitor "unix:$SOCK,server=on,wait=off" \
        -display none -no-reboot -no-shutdown \
        >"$DIR/qemu.out" 2>&1 &
    QPID=$!
    wait_for "$LOG" "stage=bootmenu event=painted" 60 \
        || { fail "$name: the menu was never painted; see $LOG"; }
    CASE_LOG="$LOGS/menu-keyboard-$name.log"
    : > "$CASE_LOG"
}

finish() {
    local name="$1"
    # The menu must not be a replacement for the handoff.
    wait_for "$LOG" "stage=handoff event=jump" 30
    python3 - "$SOCK" <<'PY'
import socket, sys, time
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5); s.connect(sys.argv[1]); time.sleep(0.1)
    try: s.recv(65536)
    except socket.timeout: pass
    s.sendall(b"quit\n"); time.sleep(0.2); s.close()
except OSError:
    pass
PY
    kill "$QPID" 2>/dev/null
    wait "$QPID" 2>/dev/null
    grep -aF 'stage=bootmenu' "$LOG" >> "$CASE_LOG" 2>/dev/null || true
    grep -aF 'stage=handoff event=jump' "$LOG" >> "$CASE_LOG" 2>/dev/null || true
}

# screenshot <ppm-name> <png-name>
shot() {
    local ppm="$DIR/$1" png="$OUT/$2"
    rm -f "$ppm" "$png"
    mon "$SOCK" "screendump $ppm"
    sleep 0.4
    [ -s "$ppm" ] || { fail "no screendump $1"; return 1; }
    local size
    size="$(ppm_to_png "$ppm" "$png")" || { fail "could not convert $1"; return 1; }
    rm -f "$ppm"
    PINGO="$(python3 - "$png" <<'PY'
import struct, sys
d = open(sys.argv[1], "rb").read()
w, h = struct.unpack(">II", d[16:24])
print("%dx%d" % (w, h))
PY
)"
    [ "$PINGO" = "$size" ] || fail "$(basename "$png") IHDR $PINGO != $size"
    say "capture $png ($PINGO)"
}

# --- case 1: no key -> the real countdown expires -> default entry ----------
say "case default: no key, the countdown expires"
boot default
shot hold.ppm "menu-keyboard-default-1920x1080.png"
wait_for "$LOG" "stage=bootmenu event=hold result=timeout" 10
finish default
for line in "event=countdown secs=2" "event=countdown secs=1" \
            "event=hold result=timeout hold_ms=2000 action=launch_default entry=start-argus" \
            "event=entry name=start-argus via=timeout" "stage=handoff event=jump"; do
    if grep -qF -- "$line" "$CASE_LOG"; then pass "default: log has \"$line\""; else fail "default: log missing \"$line\""; fi
done
if grep -qF "event=key" "$CASE_LOG"; then fail "default: a key was logged with none sent"; else pass "default: no key logged"; fi

# --- case 2: down moves the selection; Enter takes the second entry ---------
say "case nav: ↓ moves the selection, Enter activates the second entry"
boot nav
shot before.ppm "menu-keyboard-hold-1920x1080.png"
mon "$SOCK" "sendkey down"
if wait_for "$LOG" "event=key key=down" 5; then pass "nav: key down logged"; else fail "nav: key down never logged"; fi
if grep -qF "event=key key=down" "$LOG" && grep -qF "selected=1 countdown=stopped" "$LOG"; then
    pass "nav: down selected=1 and stopped the countdown"
else
    fail "nav: down did not select the second row with countdown=stopped"
fi
sleep 0.4
shot selected.ppm "menu-keyboard-selected-1920x1080.png"
mon "$SOCK" "sendkey ret"
if wait_for "$LOG" "event=key key=enter" 5; then pass "nav: Enter logged"; else fail "nav: Enter never logged"; fi
if wait_for "$LOG" "event=entry name=log-console via=key selected=1" 5; then
    pass "nav: Enter on the second entry took log-console"
else
    fail "nav: log-console entry not named"
fi
sleep 0.6
shot logconsole.ppm "menu-keyboard-logconsole-1920x1080.png"
finish nav
if grep -qF "stage=handoff event=jump" "$CASE_LOG"; then pass "nav: the boot still reached the handoff"; else fail "nav: no handoff"; fi

# --- case 3: any key stops the countdown -----------------------------------
say "case stop: any key stops the countdown; only Enter launches"
boot stop
mon "$SOCK" "sendkey a"
if wait_for "$LOG" "countdown=stopped" 5; then pass "stop: a key logged countdown=stopped"; else fail "stop: no key logged countdown=stopped"; fi
if grep -qF "event=key key=other" "$LOG"; then pass "stop: the unrelated key was logged as a key event"; else fail "stop: key event missing"; fi
sleep 1.4
if grep -qF "event=hold result=timeout" "$LOG"; then
    fail "stop: the countdown expired although a key stopped it"
else
    pass "stop: no timeout line while the countdown is stopped"
fi
mon "$SOCK" "sendkey ret"
if wait_for "$LOG" "event=entry name=start-argus via=key selected=0" 5; then
    pass "stop: Enter launched the default entry after the stop"
else
    fail "stop: Enter did not launch after the stop"
fi
finish stop
if grep -qF "stage=handoff event=jump" "$CASE_LOG"; then pass "stop: the boot still reached the handoff"; else fail "stop: no handoff"; fi

printf '\n'
if [ "$FAILED" -ne 0 ]; then
    printf '\033[1;31m[menu-keyboard] FAIL\033[0m\n' >&2
    exit 1
fi
say "PASS: keyboard, countdown and entries proven; captures in $OUT, logs in $LOGS"
exit 0
