#!/usr/bin/env python3
"""Craft malformed \\ARGUS\\KEYREV.MF files for tests/keyrev-tests.sh.

    tests/keyrev-craft.py <mode> <in> <out>

The input is a valid 8192-byte list produced by `sign-manifest keyrev sign`.
The modes are the attacks K06-K10 of spec/boot-key-revocation-v1.md §11:

  sig-both      flip one signature byte in both copies          (K06)
  magic-a       break copy A's magic only, copy B intact        (K07)
  count-both    entry_count = 9 in both copies                  (K08)
  role1         entry 0 role = 1 (K1) in both copies            (K10)
  role2         entry 0 role = 2 (K2) in both copies            (K10)
  duplicate     entry 1 = entry 0, entry_count = 2              (K10)
  self          entry 0 key_id = signer_key_id                  (K10)

The byte edits are done by hand from the format table in §4.2 — this is a
second implementation of just enough of the layout to attack it, the same way
tests/ab-meta.py is a second implementation of AB.META.
"""
import struct
import sys

COPY = 4096
ENTRIES_OFF = 0x40
ENTRY_SIZE = 48


def put_both(b, off, data):
    b[off:off + len(data)] = data
    b[COPY + off:COPY + off + len(data)] = data


def main():
    mode, src, dst = sys.argv[1], sys.argv[2], sys.argv[3]
    b = bytearray(open(src, 'rb').read())
    assert len(b) == 8192, len(b)
    base = bytearray(b[:740])

    if mode == 'sig-both':
        base[0x1E4 + 10] ^= 0x01
    elif mode == 'magic-a':
        b[0] ^= 0x01
        open(dst, 'wb').write(b)
        return
    elif mode == 'count-both':
        base[0x20] = 9
    elif mode in ('role1', 'role2'):
        base[ENTRIES_OFF] = 1 if mode == 'role1' else 2
    elif mode == 'duplicate':
        e0 = bytes(base[ENTRIES_OFF:ENTRIES_OFF + ENTRY_SIZE])
        base[ENTRIES_OFF + ENTRY_SIZE:ENTRIES_OFF + 2 * ENTRY_SIZE] = e0
        base[0x20] = 2
    elif mode == 'self':
        signer = bytes(base[0x24:0x34])
        base[ENTRIES_OFF + 8:ENTRIES_OFF + 24] = signer
    else:
        raise SystemExit('unknown mode %r' % mode)

    put_both(b, 0, base)
    open(dst, 'wb').write(b)


if __name__ == '__main__':
    main()
