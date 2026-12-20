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
#   nav      `↓` moves the selection; the capture is polled (screendumps until
#            the rows region changed, bounded, fail if not) and must differ
#            from the hold frame in both rows, `Enter` activates the second
#            entry: the log-console entry runs and the log names it; a second
#            screenshot shows the log console it left on screen.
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

# mon_cmd <socket> <command> — run one HMP command and wait for the prompt to
# come back, so a caller can poll without a fixed sleep per command.
mon_cmd() {
    python3 - "$1" "$2" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(sys.argv[1])
def read_prompt(deadline):
    buf = b""
    while b"(qemu) " not in buf and time.time() < deadline:
        try:
            chunk = s.recv(65536)
        except socket.timeout:
            break
        if not chunk:
            break
        buf += chunk
    return buf
deadline = time.time() + 10
read_prompt(deadline)          # the greeting and the first prompt
s.sendall((sys.argv[2] + "\n").encode())
read_prompt(deadline)
s.close()
PY
}

# wait_ppm <path> — wait until a screendump file has stopped growing. Prints
# its byte size; returns 1 if it never appears.
wait_ppm() {
    local p="$1" n=0 a b
    while [ "$n" -lt 250 ]; do
        if [ -s "$p" ]; then
            a="$(stat -c %s "$p")"
            sleep 0.03
            b="$(stat -c %s "$p")"
            if [ "$a" = "$b" ] && [ "$a" -gt 1000 ]; then
                echo "$a"
                return 0
            fi
        fi
        sleep 0.01
        n=$((n + 1))
    done
    return 1
}

# ppm_region_diff <a.ppm> <b.ppm> <x0> <y0> <x1> <y1> — number of pixels that
# differ inside the half-open rectangle; -1 when the captures differ in size.
ppm_region_diff() {
    python3 - "$@" <<'PY'
import sys

def load(path):
    data = open(path, "rb").read()
    parts = data.split(b"\n", 3)
    w, h = (int(v) for v in parts[1].split())
    pix = parts[3]
    return w, h, pix, len(pix) // h

a, b = sys.argv[1], sys.argv[2]
x0, y0, x1, y1 = (int(v) for v in sys.argv[3:7])
wa, ha, pa, sa = load(a)
wb, hb, pb, sb = load(b)
if (wa, ha) != (wb, hb):
    print(-1)
    sys.exit(0)
x0, y0 = max(0, x0), max(0, y0)
x1, y1 = min(wa, x1), min(ha, y1)
n = 0
for y in range(y0, y1):
    ra = pa[y * sa + x0 * 3:y * sa + x1 * 3]
    rb = pb[y * sb + x0 * 3:y * sb + x1 * 3]
    if ra == rb:
        continue
    for i in range(0, len(ra), 3):
        if ra[i:i + 3] != rb[i:i + 3]:
            n += 1
print(n)
PY
}

# The two menu rows at 1920x1080. The menu box is the theme's left 24%, top
# 33%, width 52% of the canvas (`ember::Geo`): x 460..1458, y 356..788. The
# rows are the 42 px items at a 51 px pitch, so row 1 is y 356..398 and row 2
# is y 407..449.
ROWS_X0=460 ROWS_X1=1458
ROWS_Y0=356 ROWS_Y1=450
ROW1_Y1=399
ROW2_Y0=407

# poll_rows_change <before.ppm> <out.ppm> <seconds> — keep taking screendumps
# until the rows region differs from `before`, bounded in wall time. Prints the
# changed pixel count and returns 0 on a change; 1 when the bound passes with
# the rows unchanged.
poll_rows_change() {
    local before="$1" out="$2" limit="${3:-5}" n deadline
    deadline=$(( $(date +%s%N) + limit * 1000000000 ))
    while [ "$(date +%s%N)" -lt "$deadline" ]; do
        rm -f "$out"
        mon_cmd "$SOCK" "screendump $out"
        if wait_ppm "$out" >/dev/null; then
            n="$(ppm_region_diff "$before" "$out" "$ROWS_X0" "$ROWS_Y0" "$ROWS_X1" "$ROWS_Y1")"
            if [ "${n:-0}" -gt 0 ] 2>/dev/null; then
                echo "$n"
                return 0
            fi
        fi
        sleep 0.05
    done
    return 1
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

# shot <ppm-name> <png-name> [keep] — the third argument keeps the PPM.
shot() {
    local ppm="$DIR/$1" png="$OUT/$2" keep="${3:-}"
    rm -f "$ppm" "$png"
    mon_cmd "$SOCK" "screendump $ppm"
    wait_ppm "$ppm" >/dev/null || { fail "no screendump $1"; return 1; }
    local size
    size="$(ppm_to_png "$ppm" "$png")" || { fail "could not convert $1"; return 1; }
    [ -n "$keep" ] || rm -f "$ppm"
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
shot before.ppm "menu-keyboard-hold-1920x1080.png" keep
T0=$(date +%s%N)
mon_cmd "$SOCK" "sendkey down"
if wait_for "$LOG" "event=key key=down" 5; then pass "nav: key down logged"; else fail "nav: key down never logged"; fi
if grep -qF "event=key key=down" "$LOG" && grep -qF "selected=1 countdown=stopped" "$LOG"; then
    pass "nav: down selected=1 and stopped the countdown"
else
    fail "nav: down did not select the second row with countdown=stopped"
fi
# The repaint is on screen when a screendump shows the rows have changed, so
# poll for that instead of guessing a delay: the capture can then never be the
# frame from before the key.
if changed="$(poll_rows_change "$DIR/before.ppm" "$DIR/selected.ppm" 5)"; then
    T1=$(date +%s%N)
    MS=$(( (T1 - T0) / 1000000 ))
    pass "nav: the rows repainted ($changed px changed, ${MS} ms after the key was sent)"
else
    fail "nav: the rows were unchanged in every screendump for 5 s after the key"
fi
if [ -f "$DIR/selected.ppm" ]; then
    n="$(ppm_region_diff "$DIR/before.ppm" "$DIR/selected.ppm" "$ROWS_X0" "$ROWS_Y0" "$ROWS_X1" "$ROWS_Y1")"
    r1="$(ppm_region_diff "$DIR/before.ppm" "$DIR/selected.ppm" "$ROWS_X0" "$ROWS_Y0" "$ROWS_X1" "$ROW1_Y1")"
    r2="$(ppm_region_diff "$DIR/before.ppm" "$DIR/selected.ppm" "$ROWS_X0" "$ROW2_Y0" "$ROWS_X1" "$ROWS_Y1")"
    if [ "${n:-0}" -gt 0 ] 2>/dev/null; then
        pass "nav: the selected frame differs from the hold frame in the rows ($n px)"
    else
        fail "nav: the selected frame's rows are identical to the hold frame"
    fi
    if [ "${r2:-0}" -gt 0 ] 2>/dev/null; then
        pass "nav: the second row changed from the hold frame ($r2 px): the selection is on row 2"
    else
        fail "nav: the second row is identical to the hold frame: the selection did not move"
    fi
    if [ "${r1:-0}" -gt 0 ] 2>/dev/null; then
        pass "nav: the first row changed from the hold frame ($r1 px): the selection left row 1"
    else
        fail "nav: the first row is still selected in the captured frame"
    fi
    if size="$(ppm_to_png "$DIR/selected.ppm" "$OUT/menu-keyboard-selected-1920x1080.png")"; then
        say "capture $OUT/menu-keyboard-selected-1920x1080.png ($size)"
    else
        fail "could not convert the selected screendump"
    fi
else
    fail "nav: no selected screendump was captured"
fi
mon_cmd "$SOCK" "sendkey ret"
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
mon_cmd "$SOCK" "sendkey a"
if wait_for "$LOG" "countdown=stopped" 5; then pass "stop: a key logged countdown=stopped"; else fail "stop: no key logged countdown=stopped"; fi
if grep -qF "event=key key=other" "$LOG"; then pass "stop: the unrelated key was logged as a key event"; else fail "stop: key event missing"; fi
sleep 1.4
if grep -qF "event=hold result=timeout" "$LOG"; then
    fail "stop: the countdown expired although a key stopped it"
else
    pass "stop: no timeout line while the countdown is stopped"
fi
mon_cmd "$SOCK" "sendkey ret"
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
