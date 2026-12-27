#!/usr/bin/env python3
"""Cut the power to the VM at an exact write step, or on a serial line.

The loader announces the step it is about to perform on I/O port `0xF4`
(`boot-ab-v1.md` §10). QEMU exposes that port through `isa-debugcon`, so the
byte lands on a socket in the host. When the byte for the requested step
arrives, this script sends QMP `quit` to the same VM: a hard stop, no flush, no
ACPI shutdown, no chance for the guest to tidy up. That is what a power cut
looks like to the disk, and it is why the row is not marked `[SIMULAT]`.

    powercut.py --image IMG --step 0x12 --log serial.log

`--text` cuts on the serial line instead: the VM runs until the literal appears
in the serial log, then the same QMP `quit` stops it. That is the only trigger
that exists once the kernel is running — the kernel announces no port — and it
is how a cut *during* the candidate's run is injected (the loader has already
counted the attempt and handed over; the kernel's banner is on the wire).

    powercut.py --image IMG --text "[ARGUS-KERNEL] stage=entry event=banner" --log serial.log

Exit status 0 means the step or line was reached and the VM was cut. Non-zero
means it never got there, which is a failure of the test, not a pass by default.
"""

import argparse
import json
import os
import socket
import subprocess
import sys
import tempfile
import time

QEMU = os.environ.get("QEMU", "qemu-system-x86_64")
OVMF_CODE = os.environ.get("OVMF_CODE", "/usr/share/OVMF/OVMF_CODE_4M.fd")
OVMF_VARS = os.environ.get("OVMF_VARS", "/usr/share/OVMF/OVMF_VARS_4M.fd")


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def connect_with_retry(port, deadline):
    while time.time() < deadline:
        try:
            c = socket.create_connection(("127.0.0.1", port), timeout=1)
            return c
        except OSError:
            time.sleep(0.05)
    raise SystemExit(f"could not connect to the step monitor on port {port}")


def qmp_quit(sock_path):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sock_path)
    s.settimeout(5)
    f = s.makefile("rwb")
    f.readline()  # greeting
    f.write(b'{"execute":"qmp_capabilities"}\n')
    f.flush()
    f.readline()
    f.write(b'{"execute":"quit"}\n')
    f.flush()
    try:
        f.readline()
    except OSError:
        pass
    s.close()


def wait_for_text(path, needle, deadline):
    """Watch the serial log file until `needle` appears in it.

    The VM writes its serial output straight to that file, so the literal the
    loader or kernel printed is visible here as soon as the guest emitted it.
    """
    buf = b""
    pos = 0
    while time.time() < deadline:
        try:
            with open(path, "rb") as f:
                f.seek(pos)
                chunk = f.read()
                pos += len(chunk)
        except OSError:
            chunk = b""
        if chunk:
            # Search the whole new chunk before trimming the tail: a boot that
            # finishes fast can land in one read, and the line may be far from
            # the end of that read.
            tail = buf + chunk
            if needle in tail:
                return True
            buf = tail[-(len(needle) + 4096):]
        else:
            time.sleep(0.005)
    return False


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--image", required=True)
    p.add_argument("--step", default=None, help="marker byte, e.g. 0x12")
    p.add_argument("--text", default=None,
                   help="cut on this literal in the serial log instead of a step marker")
    p.add_argument("--log", required=True, help="where the serial output goes")
    p.add_argument("--timeout", type=float, default=90.0)
    p.add_argument("--vars", default=None, help="writable OVMF vars copy")
    args = p.parse_args()

    if (args.step is None) == (args.text is None):
        p.error("give exactly one of --step and --text")
    step = int(args.step, 0) if args.step is not None else None
    tmpdir = tempfile.mkdtemp(prefix="powercut-")
    vars_path = args.vars or os.path.join(tmpdir, "VARS.fd")
    if args.vars is None:
        with open(OVMF_VARS, "rb") as src, open(vars_path, "wb") as dst:
            dst.write(src.read())

    step_port = free_port()
    qmp_path = os.path.join(tmpdir, "qmp.sock")

    cmd = [
        QEMU,
        "-machine", "q35",
        "-m", "128M",
        "-cpu", "max",
        "-drive", f"if=pflash,format=raw,unit=0,readonly=on,file={OVMF_CODE}",
        "-drive", f"if=pflash,format=raw,unit=1,file={vars_path}",
        "-drive", f"file={args.image},format=raw,if=virtio",
        "-serial", "stdio",
        "-display", "none",
        "-no-reboot",
        "-no-shutdown",
        "-chardev", f"socket,id=stepmon,host=127.0.0.1,port={step_port},server=on,wait=off",
        "-device", "isa-debugcon,iobase=0xf4,chardev=stepmon",
        "-qmp", f"unix:{qmp_path},server=on,wait=off",
    ]

    log = open(args.log, "wb")
    proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT)
    deadline = time.time() + args.timeout

    try:
        if step is None:
            needle = args.text.encode()
            cut = wait_for_text(args.log, needle, deadline)
            if cut:
                qmp_quit(qmp_path)
            else:
                print(f"serial line {args.text!r} never appeared", file=sys.stderr)
        else:
            mon = connect_with_retry(step_port, deadline)
            mon.settimeout(max(1.0, args.timeout))
            seen = []
            cut = False
            while time.time() < deadline:
                try:
                    chunk = mon.recv(64)
                except socket.timeout:
                    break
                if not chunk:
                    break
                for b in chunk:
                    seen.append(b)
                    if b == step:
                        cut = True
                        break
                if cut:
                    break
            if cut:
                qmp_quit(qmp_path)
            else:
                print(f"step 0x{step:02x} never appeared; markers seen: "
                      f"{[hex(b) for b in seen]}", file=sys.stderr)
    finally:
        try:
            proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        log.close()

    if not cut:
        return 3
    return 0


if __name__ == "__main__":
    sys.exit(main())
