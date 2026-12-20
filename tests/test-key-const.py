#!/usr/bin/env python3
"""Read a TEST_* public key constant out of bootloader/src/test_key.rs.

    tests/test-key-const.py TEST_K1 modulus   -> hex modulus
    tests/test-key-const.py TEST_K1 key-id    -> hex key_id

Used by tests/crypto-kat.sh so the K1 and K5 test-key checks do not each carry
their own regex.
"""
import re
import sys

sym, what = sys.argv[1], sys.argv[2]
src = open('bootloader/src/test_key.rs').read()


def arr(name, n):
    m = re.search(name + r': \[u8; ' + str(n) + r'\] = \[(.*?)\];', src, re.S)
    if not m:
        raise SystemExit('constant %s not found in bootloader/src/test_key.rs' % name)
    return bytes(int(x, 16) for x in re.findall(r'0x([0-9a-f]{2})', m.group(1))).hex()


if what == 'modulus':
    print(arr(sym + '_PUBKEY_N', 256))
elif what == 'key-id':
    print(arr(sym + '_KEY_ID', 16))
else:
    raise SystemExit('what must be modulus or key-id')
