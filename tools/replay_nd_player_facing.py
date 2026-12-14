#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 isolated script-facing gate (678678), not an interactive PS3 run.

Only the 575744 player lookup and its 1A9688EE query result are supplied;
the installed code constructs and resolves the actor locator, loads the
script point, evaluates the angular predicate and writes the result.
"""
import argparse
import json
import math
import shutil
import struct
from pathlib import Path

from replay_nd_message_button import run


def probe(g, u, execute):
    result, args, target = 0x2190000, 0x2190040, 0x2190080
    actor, pose = 0x2190100, 0x2190500
    holder = actor + 144
    toc = u(0xe17d38 - 30404)
    default = struct.unpack(">f", g.read(toc - 32652, 4))[0]
    minimum = struct.unpack(">f", g.read(u(toc - 29632), 4))[0]
    assert default == 0.0 and math.isclose(minimum, 1e-30, rel_tol=1e-6)
    g.write(actor, bytes(512))
    for pc in (0x678700, 0x678780):
        g.ok(f"Z0,{pc:x},4")

    def supply(pc, expected):
        g.ok(f"P40={pc:016x}")
        g.cmd("c")
        assert int(g.cmd("p40"), 16) == expected

    def measure(delta, limit, yaw=0, pitch=0, available=True, origin=(1, 2, 3)):
        y, x = math.radians(yaw / 2), math.radians(pitch / 2)
        q = (math.cos(y) * math.sin(x), math.sin(y) * math.cos(x),
             -math.sin(y) * math.sin(x), math.cos(y) * math.cos(x))
        record = struct.pack(">8f", *origin, 1, *q)
        g.write(pose, record)
        execute(0x29ccc, holder, pose, 0)
        execute(0x29b6c, pose + 64, holder)
        actual = struct.unpack(">8f", g.read(pose + 64, 32))
        assert max(abs(a - b) for a, b in zip(actual, struct.unpack(">8f", record))) < 1e-6

        g.word(result, 0xdeadbeef)
        g.write(args, struct.pack(">If", target, limit or 0))
        point = [d + p for d, p in zip(delta, origin)]
        g.write(target, struct.pack(">4f", *point, 1))
        execute(0x678678, result, 1 if limit is None else 2, args, stop_at=0x678700)
        g.ok(f"P3={actor:016x}")
        supply(0x678704, 0x678780)
        assert int(g.cmd("p4"), 16) & 0xffffffff == 0x1a9688ee
        g.word(int(g.cmd("p3"), 16), actor if available else 0)
        supply(0x678784, 0x2000100)
        return u(result)

    thresholds = [None, 0, 1, 30, 45, 46, 89, 90, 91, 120, 180, 181]
    cases = [((0, 0, 1), 0), ((1, 0, 0), 90), ((0, 0, -1), 180),
             ((0, 5, 1), 0), ((1, 5, 0), 90), ((0, 2, 0), 0),
             ((0, 0, 0), 0), ((1, 0, 1), 45)]
    axes = []
    for delta, angle in cases:
        row = [measure(delta, limit) for limit in thresholds]
        assert row == [int((limit or 0) > angle) for limit in thresholds], (delta, row)
        axes.append((delta, row))
    tiny = [measure((dx, 0, 0), 30, origin=(0, 0, 0)) for dx in (1e-17, 1e-16, 1e-14, 1e-13)]
    rotated = [measure((0, 2, 0), limit, yaw=90) for limit in (89, 91)]
    pitch = [measure((0, 0, 1), limit, pitch=-60) for limit in (30, 61)]
    unavailable = measure((0, 0, 1), 120, available=False)
    assert (tiny, rotated, pitch, unavailable) == ([1, 1, 0, 0], [0, 1], [0, 1], 0)
    return dict(default=default, min_length_squared=minimum, thresholds=thresholds,
                axes=axes, tiny=tiny, rotated=rotated, pitch=pitch, unavailable=unavailable)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("elf", type=Path)
    cli.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    opts = cli.parse_args()
    if not opts.qemu:
        cli.error("install qemu-system-ppc64 or pass --qemu")
    print(json.dumps(run(opts.elf, opts.qemu, probe)))
