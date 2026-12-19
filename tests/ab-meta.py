#!/usr/bin/env python3
"""Build, tear and inspect `\\ARGUS\\AB.META` images for the A/B tests.

This is a *second* implementation of the format in `security/src/abmeta.rs`, on
purpose: a test that writes the file with the same code the loader reads it with
cannot catch a field placed at the wrong offset. Everything here is taken from
`spec/boot-ab-v1.md` §2, not from the Rust.

Usage (all values decimal unless they start with 0x):

  ab-meta.py write OUT [--seq N] [--epoch N] [--boot-nonce N]
                        [--state FACTORY|STABLE|CANDIDATE_READY|CANDIDATE_TRYING|
                                 CANDIDATE_CONFIRMED|ROLLBACK|RECOVERY]
                        [--default A|B] [--candidate A|B|-] [--last-good A|B|-]
                        [--attempts N] [--pending-floor N] [--flags N]
                        [--slot A:state,sv,gen,mv] [--slot B:state,sv,gen,mv]
                        [--copy both|A|B] [--fmt-version N] [--bad-crc A|B|AB]
                        [--tear A|B:OFFSET --tear-from OLD]
  ab-meta.py show FILE

`--tear B:2048 --tear-from OLD` reproduces a sector tear: the first 2048 bytes
of copy B come from the record being written, the rest from the record already
on the medium. It is exactly the state a real torn write leaves, and it is
marked `[SIMULAT]` in the matrix because QEMU cannot stop mid-write.
"""

import argparse
import struct
import sys
import zlib

MAGIC = b"ARGAB001"
FMT_VERSION = 1
HDR_LEN = 64
RECORD_LEN = 240
COPY_LEN = 4096
COPY_STRIDE = 4096
FILE_LEN = 8192
CRC_OFFSET = 0x0EC

STATES = {
    "FACTORY": 0,
    "STABLE": 1,
    "CANDIDATE_READY": 2,
    "CANDIDATE_TRYING": 3,
    "CANDIDATE_CONFIRMED": 4,
    "ROLLBACK": 5,
    "RECOVERY": 6,
}
SLOT_STATES = {"EMPTY": 0, "STABLE": 1, "CANDIDATE": 2}
NO_SLOT = 0xFF


def slot_index(name):
    if name in ("-", "none", "0xFF"):
        return NO_SLOT
    if name.upper() == "A":
        return 0
    if name.upper() == "B":
        return 1
    raise SystemExit(f"bad slot {name!r}")


def parse_slot(spec):
    """`A:STABLE,2,1,1` -> (index, state, security_version, gen, manifest_version)."""
    name, _, rest = spec.partition(":")
    fields = [f for f in rest.split(",") if f]
    state = SLOT_STATES[fields[0].upper()] if fields else SLOT_STATES["EMPTY"]
    sv = int(fields[1], 0) if len(fields) > 1 else 0
    gen = int(fields[2], 0) if len(fields) > 2 else 0
    mv = int(fields[3], 0) if len(fields) > 3 else 0
    return slot_index(name), state, sv, gen, mv


def encode_copy(rec):
    buf = bytearray(COPY_LEN)
    buf[0x000:0x008] = MAGIC
    struct.pack_into("<H", buf, 0x008, rec["fmt_version"])
    struct.pack_into("<H", buf, 0x00A, HDR_LEN)
    struct.pack_into("<I", buf, 0x00C, RECORD_LEN)
    struct.pack_into("<Q", buf, 0x010, rec["seq"])
    struct.pack_into("<Q", buf, 0x018, rec["epoch"])
    struct.pack_into("<Q", buf, 0x020, rec["boot_nonce"])
    buf[0x028] = rec["default_slot"]
    buf[0x029] = rec["candidate_slot"]
    buf[0x02A] = rec["last_good_slot"]
    buf[0x02B] = rec["state"]
    buf[0x02C] = rec["attempts_used"]
    struct.pack_into("<I", buf, 0x030, rec["flags"])
    struct.pack_into("<Q", buf, 0x038, rec["pending_floor"])
    for i in (0, 1):
        base = 0x040 + i * 0x40
        e = rec["slots"][i]
        buf[base] = e["state"]
        buf[base + 1] = i
        struct.pack_into("<Q", buf, base + 0x04, e["security_version"])
        struct.pack_into("<Q", buf, base + 0x0C, e["slot_generation"])
        struct.pack_into("<Q", buf, base + 0x14, e["manifest_version"])
        buf[base + 0x20:base + 0x40] = e["digest"]
    struct.pack_into("<I", buf, CRC_OFFSET, zlib.crc32(bytes(buf[:CRC_OFFSET])) & 0xFFFFFFFF)
    return bytes(buf)


def default_record():
    return {
        "seq": 1,
        "epoch": 1,
        "boot_nonce": 0,
        "default_slot": 0,
        "candidate_slot": NO_SLOT,
        "last_good_slot": 0,
        "state": STATES["STABLE"],
        "attempts_used": 0,
        "flags": 0,
        "pending_floor": 0,
        "fmt_version": FMT_VERSION,
        "slots": [
            {"state": SLOT_STATES["STABLE"], "security_version": 2, "slot_generation": 1,
             "manifest_version": 1, "digest": b"\x00" * 32},
            {"state": SLOT_STATES["EMPTY"], "security_version": 0, "slot_generation": 0,
             "manifest_version": 0, "digest": b"\x00" * 32},
        ],
    }


def cmd_write(args):
    rec = default_record()
    if args.seq is not None:
        rec["seq"] = args.seq
    if args.epoch is not None:
        rec["epoch"] = args.epoch
    if args.boot_nonce is not None:
        rec["boot_nonce"] = args.boot_nonce
    if args.state is not None:
        rec["state"] = STATES[args.state.upper()]
    if args.default is not None:
        rec["default_slot"] = slot_index(args.default)
    if args.candidate is not None:
        rec["candidate_slot"] = slot_index(args.candidate)
    if args.last_good is not None:
        rec["last_good_slot"] = slot_index(args.last_good)
    if args.attempts is not None:
        rec["attempts_used"] = args.attempts
    if args.pending_floor is not None:
        rec["pending_floor"] = args.pending_floor
    if args.flags is not None:
        rec["flags"] = args.flags
    if args.fmt_version is not None:
        rec["fmt_version"] = args.fmt_version
    for spec in args.slot or []:
        idx, state, sv, gen, mv = parse_slot(spec)
        rec["slots"][idx] = {"state": state, "security_version": sv,
                             "slot_generation": gen, "manifest_version": mv,
                             "digest": b"\x00" * 32}

    copy = encode_copy(rec)

    # A tear is applied against the record already on the medium.
    old = b"\x00" * COPY_LEN
    if args.tear_from:
        with open(args.tear_from, "rb") as f:
            old_file = f.read()
        which, _, off = args.tear.partition(":")
        base = 0 if which.upper() == "A" else COPY_STRIDE
        old = old_file[base:base + COPY_LEN]

    which = args.copy.upper()
    if args.base:
        with open(args.base, "rb") as f:
            base = f.read()
        out = bytearray(base + b"\x00" * (COPY_LEN * 2 - len(base)))
    else:
        out = bytearray(COPY_LEN * 2)
    if which in ("BOTH", "A"):
        out[0:COPY_LEN] = copy
    if which in ("BOTH", "B"):
        out[COPY_STRIDE:COPY_STRIDE + COPY_LEN] = copy

    if args.tear:
        t_which, _, t_off = args.tear.partition(":")
        t_off = int(t_off, 0)
        check_tear_inside(t_off, RECORD_LEN, "an AB.META copy")
        base = 0 if t_which.upper() == "A" else COPY_STRIDE
        torn = bytearray(copy)
        torn[t_off:] = old[t_off:]
        out[base:base + COPY_LEN] = torn

    if args.bad_crc:
        for c in args.bad_crc.upper():
            base = 0 if c == "A" else COPY_STRIDE
            struct.pack_into("<I", out, base + CRC_OFFSET, 0x00000000)

    with open(args.out, "wb") as f:
        f.write(out)
    return 0


FLOOR_MAGIC = b"ARGFLR01"
FLOOR_COPY = 2048
FLOOR_RECORD_LEN = 24


def check_tear_inside(off, used, what):
    """A tear past the used bytes changes nothing: the rest of the copy is zero
    in both the old and the new record, so the torn copy is byte-identical to a
    clean one and its CRC still matches. Every tear offset must be inside the
    region the CRC covers, or the row proves nothing."""
    if off >= used:
        raise SystemExit(
            f"tear at {off} B is in the zero padding of {what} (record is {used} B): "
            f"the copy would stay CRC-valid and the row would prove nothing. "
            f"Pick an offset below {used}."
        )


def cmd_floor(args):
    """Build `\\ARGUS\\FLOOR`, optionally with one copy torn."""
    def encode(seq, floor):
        buf = bytearray(FLOOR_COPY)
        buf[0:8] = FLOOR_MAGIC
        struct.pack_into("<I", buf, 8, seq)
        struct.pack_into("<Q", buf, 12, floor)
        struct.pack_into("<I", buf, 20, zlib.crc32(bytes(buf[:20])) & 0xFFFFFFFF)
        return bytes(buf)

    new = encode(args.seq, args.floor)
    # The file as it stands before this write: copy 1 at offset 0, copy 2 at
    # offset 2048 (the loader's naming, and the order in which it reads them).
    if args.base:
        with open(args.base, "rb") as f:
            out = bytearray(f.read())
        out = bytearray(out + b"\x00" * (FLOOR_COPY * 2 - len(out)))
    else:
        old = encode(args.seq, 1)
        out = bytearray(old + old)

    if args.tear:
        # A tear replaces the tail of one copy with what that copy held before.
        # The other copy is *not* touched: the writer writes one copy at a time,
        # so a torn second copy leaves the first one at its previous value.
        which, _, off = args.tear.partition(":")
        off = int(off, 0)
        check_tear_inside(off, FLOOR_RECORD_LEN, "a FLOOR copy")
        base = 0 if which == "1" else FLOOR_COPY
        old_copy = bytes(out[base:base + FLOOR_COPY])
        torn = bytearray(new)
        torn[off:] = old_copy[off:]
        out[base:base + FLOOR_COPY] = torn
    else:
        out[0:FLOOR_COPY] = new
        out[FLOOR_COPY:FLOOR_COPY * 2] = new
    with open(args.out, "wb") as f:
        f.write(out)
    return 0


def cmd_floorcheck(args):
    """Exit 0 only if both copies of `\\ARGUS\\FLOOR` are CRC-valid and carry
    the expected floor. A stale copy after the journal is cleared is a downgrade
    waiting for a tear, so both copies must agree."""
    with open(args.file, "rb") as f:
        data = f.read()
    ok = True
    parts = []
    for name, base in (("1", 0), ("2", FLOOR_COPY)):
        chunk = data[base:base + FLOOR_COPY]
        good = len(chunk) == FLOOR_COPY and chunk[:8] == FLOOR_MAGIC
        seq = floor = None
        if good:
            seq = struct.unpack_from("<I", chunk, 8)[0]
            floor = struct.unpack_from("<Q", chunk, 12)[0]
            crc_stored = struct.unpack_from("<I", chunk, 20)[0]
            good = (zlib.crc32(chunk[:20]) & 0xFFFFFFFF) == crc_stored
        if not good:
            ok = False
            parts.append(f"copy {name}: invalid")
        else:
            parts.append(f"copy {name}: seq={seq} floor={floor}")
            if args.floor is not None and floor != args.floor:
                ok = False
                parts.append(f"(expected floor={args.floor})")
    print("; ".join(parts))
    return 0 if ok else 1


def cmd_show(args):
    with open(args.file, "rb") as f:
        data = f.read()
    for name, base in (("A", 0), ("B", COPY_STRIDE)):
        buf = data[base:base + COPY_LEN]
        if len(buf) < COPY_LEN or buf[:8] != MAGIC:
            print(f"copy {name}: absent")
            continue
        crc_stored = struct.unpack_from("<I", buf, CRC_OFFSET)[0]
        crc = zlib.crc32(buf[:CRC_OFFSET]) & 0xFFFFFFFF
        seq = struct.unpack_from("<Q", buf, 0x010)[0]
        epoch = struct.unpack_from("<Q", buf, 0x018)[0]
        state = buf[0x02B]
        attempts = buf[0x02C]
        names = {v: k for k, v in STATES.items()}
        print(f"copy {name}: seq={seq} epoch={epoch} state={names.get(state, state)} "
              f"attempts_used={attempts} crc=0x{crc:08x} stored=0x{crc_stored:08x} "
              f"{'OK' if crc == crc_stored else 'BAD'}")
    return 0


def cmd_torn(args):
    """Exit 0 only if the named copy carries the magic and fails its CRC.

    This is the precondition of every `[SIMULAT]` row: a copy that is still
    CRC-valid is a clean record, and booting it proves nothing about a torn
    write. The test asserts this before it boots.
    """
    with open(args.file, "rb") as f:
        data = f.read()
    if args.floor:
        idx = 0 if args.copy == "1" else FLOOR_COPY
        chunk = data[idx:idx + FLOOR_COPY]
        good = (len(chunk) == FLOOR_COPY and chunk[:8] == FLOOR_MAGIC
                and zlib.crc32(chunk[:20]) & 0xFFFFFFFF
                != struct.unpack_from("<I", chunk, 20)[0])
        what = f"FLOOR copy {args.copy}"
    else:
        base = 0 if args.copy.upper() == "A" else COPY_STRIDE
        chunk = data[base:base + COPY_LEN]
        good = (len(chunk) == COPY_LEN and chunk[:8] == MAGIC
                and zlib.crc32(chunk[:CRC_OFFSET]) & 0xFFFFFFFF
                != struct.unpack_from("<I", chunk, CRC_OFFSET)[0])
        what = f"AB.META copy {args.copy.upper()}"
    if good:
        print(f"{what}: torn (magic present, CRC invalid)")
        return 0
    print(f"{what}: NOT torn — magic absent or CRC still valid")
    return 1


def main():
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd", required=True)
    w = sub.add_parser("write")
    w.add_argument("out")
    w.add_argument("--seq", type=lambda v: int(v, 0))
    w.add_argument("--epoch", type=lambda v: int(v, 0))
    w.add_argument("--boot-nonce", dest="boot_nonce", type=lambda v: int(v, 0))
    w.add_argument("--state")
    w.add_argument("--default")
    w.add_argument("--candidate")
    w.add_argument("--last-good", dest="last_good")
    w.add_argument("--attempts", type=lambda v: int(v, 0))
    w.add_argument("--pending-floor", dest="pending_floor", type=lambda v: int(v, 0))
    w.add_argument("--flags", type=lambda v: int(v, 0))
    w.add_argument("--slot", action="append")
    w.add_argument("--copy", default="both")
    w.add_argument("--fmt-version", dest="fmt_version", type=lambda v: int(v, 0))
    w.add_argument("--bad-crc")
    w.add_argument("--tear")
    w.add_argument("--tear-from", dest="tear_from")
    w.add_argument("--base")
    w.set_defaults(func=cmd_write)

    f = sub.add_parser("floor")
    f.add_argument("--out", required=True)
    f.add_argument("--floor", type=lambda v: int(v, 0), required=True)
    f.add_argument("--seq", type=lambda v: int(v, 0), default=2)
    f.add_argument("--base")
    f.add_argument("--tear")
    f.set_defaults(func=cmd_floor)

    fc = sub.add_parser("floorcheck")
    fc.add_argument("file")
    fc.add_argument("--floor", type=lambda v: int(v, 0))
    fc.set_defaults(func=cmd_floorcheck)

    s = sub.add_parser("show")
    s.add_argument("file")
    s.set_defaults(func=cmd_show)

    t = sub.add_parser("torn")
    t.add_argument("file")
    t.add_argument("--copy", required=True)
    t.add_argument("--floor", action="store_true")
    t.set_defaults(func=cmd_torn)

    args = p.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
