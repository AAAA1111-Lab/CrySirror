#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Test BCAS20097 sphere collector result arbitration in isolated guest RAM.

Uses the owner's hash-checked retail EBOOT.elf. Supplies controlled, completed
48-byte result records instead of running a Havok world / SPU job. Exercises
the original slot initializer and real +0x0c dispatch in 6C3CA0, stopping
BEFORE the consumer's normal, layer and actor tests. Not a gameplay replay.
"""
from pathlib import Path
from struct import pack, unpack
import argparse
import json
import shutil

from replay_nd_message_button import run


def fixture(g, u, execute):
    obj, work = 0x23B0000, 0x23C0000
    # Current physics group is needed by the original collector's 3AD3F0.
    g.word(u(u(0xE103A0) - 32764) + 0x1BF8, 1)
    cases = [
        (2, [-0.9], 1),
        (2, [-0.9, -0.7], 1),
        (2, [-0.7, -0.9], 1),
        (2, [-0.9, 0.42], 1),
        (2, [0.42, -0.9], 1),
        (2, [0.42, 0.14], 1),
        (2, [0.0, -0.8], 1),
        (2, [0.0, 0.42], 1),
        (2, [0.42, 0.0], 1),
        (2, [0.0, 0.0], 2),
        (2, [0.0001, 0.0], 2),
        (2, [0.000101, 0.0], 1),
        # In 3ACC54 the flag is a *halfword* at +8, not a 32-bit word.
        (0x402, [0.42, -0.9], 2),
    ]
    rows = []
    g.ok("Z0,6c3d28,4")
    for flags, distances, expected in cases:
        # 6C5258 nonzero sweep, extra flags disabled as in the paired query.
        execute(0x3AB994, obj)
        execute(0x3A83E4, obj, 1, 0x20, flags, 0)
        size = int(g.cmd("p3"), 16)
        assert 0 < size < 0x10000
        execute(0x3AA938, obj, 1, 0x20, flags, 1, work, size)
        assert u(u(u(obj) + 0xC)) == 0x3ACB28
        slot = u(obj + 64)
        data = u(slot + 52)
        assert slot == work and work <= data <= work + size - 96
        g.write(slot, pack(">8f", 0, 1, 0, 2, 0, 1, 1, 0))
        g.word(slot + 48, 0x880000C0)
        g.word(slot + 60, len(distances))
        for i, value in enumerate(distances):
            g.write(data + 48 * i, pack(">8f4I", i, 1, 1, 0, 0, 0, -1, value, 0, 0, 0, 0))
        execute(0x6C3CA0, obj, 0, 0, 0, 0, stop_at=0x6C3D28)
        count = u(slot + 60)
        retained = [int(unpack(">f", g.read(data + 48 * i, 4))[0]) for i in range(count)]
        assert count == expected and sorted(retained) == sorted(
            sorted(range(len(distances)), key=distances.__getitem__)[:expected]
        ), (flags, distances, count, retained)
        rows.append(dict(flags=flags, supplied=distances, retained_indices=retained))
    return rows


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("elf", type=Path)
    ap.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = ap.parse_args()
    print(json.dumps(run(args.elf, args.qemu, fixture), indent=2))
