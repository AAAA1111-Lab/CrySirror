#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolate BCAS20097's linked climb-corner producer on the Museum courtyard.

Requires the matching EBOOT.elf, museum-courtyard-1-ingame10.pak and
player-traversal-settings.bin, not included. The first leg runs the installed
5A5A78's selector through 5A6FC4, including neighbor and distance rejection.
The second supplies the filtered side, a successful eligibility test (596400)
and controlled collision replies; it checks the original message at 5A75EC.
This is not a console playthrough, character timing measurement or proof
that live sweeps on a PS3 would be clear. No program or disc is modified.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack

from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, go, p, settings):
    sp, entry, base = 0x2020000, 0x2008000, 0x2450000
    toc = u(0xE17D38 - 30592)

    def reg(i, v):
        g.ok(f"P{i:x}={v:016x}")

    def point(a):
        return unpack(">3f", g.read(a, 12))

    def branch(start, dest):
        return 0x48000000 | ((dest - start) & 0x03FFFFFC)

    def code(pc, *words):
        g.write(pc, pack(f">{len(words)}I", *words))

    def edge(i):
        return base + 64 * (i - 920)

    def f32(addr):
        return unpack(">f", g.read(addr, 4))[0]

    def near(x, y):
        assert math.dist(x, y) < 3e-5, (x, y)

    assert u(toc - 32768) == 0xF40700 and u(toc - 32560) == 0xF503FC
    assert settings[0x50:0x58] == pack(">II", 0xAC6E6A19, 0xA4)
    assert settings[0xA4:0xA8] == pack(">f", 0.6)
    g.write(0xF504C4, settings[0xA4:0xA8])  # 6974A4 field +C8
    g.write(0xF504DC, b"\1")
    h, = p.items["FEATURE_DB_2"]
    off = p.u32(h)
    assert (h, p.u32(h + 4), off + 922 * 64) == (0x97270, 1962, 0x23DD0)
    g.write(base, p.b[off + 920 * 64:off + 930 * 64])
    for i in (1721, 46):
        g.write(edge(i), p.b[off + i * 64:off + (i + 1) * 64])
    ident = pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1)
    g.write(0xF40700, bytes(16) + ident * 2)
    # Carry the selected point into v27, restore the all-bits mask
    # and load the supplied lateral vector in v30. The original code
    # forms the hand, ray origins, elbow, direction and inside flag.
    code(entry + 32, u(0x5A6FC4), u(0x5A5EE8), 0x7FC018CE, branch(entry + 44, 0x5A6628))
    for pc in (0x6C3314, 0x6C33E0, 0x6C5A10, 0x527A2C):
        g.word(pc, 0x4E800020)  # collision service setup, batch, event recipient lookup
    code(0x6C5258, 0x3D600235, 0xC02B0000, 0x4E800020)  # final sweep result f1
    for pc in (0x5A6FC4, 0x5A5EA8, 0x5A5EB0, 0x5A6BA8, 0x5A75EC, 0x5A7DF0, 0x5A7AD8):
        g.ok(f"Z0,{pc:x},4")

    def case(source, forward, expected, hanging, obstruction=None, s=0.101664856):
        # Actual P270 T2400 source s on 922. Equivalent distance from
        # each incoming end is supplied on the other branch controls.
        raw = edge(source)
        a, b = point(raw), point(raw + 12)
        if forward:
            a, b = b, a
        here = [x + (y - x) * s / math.dist(a, b) for x, y in zip(a, b)]
        g.write(0xF40710, pack(">3f", *here))
        g.write(0xF504FC, bytes([hanging]))
        g.write(sp + 3348, bytes([forward]))
        g.write(sp + 204, pack(">III", raw, 0, 0))
        reg(16, sp + 192)
        reg(25, sp + 204)
        reg(30, toc)
        g.write(base + 4096, pack(">4f", s, 0, 0, 0))
        code(entry, 0x7FA018CE, branch(entry + 4, 0x5A5E38 if hanging else 0x5A6564))
        stop = 0x5A5EA8 if expected is None else 0x5A6FC4
        go(entry, base + 4096, stop_at=0x5A5EB0 if obstruction == "reach" else stop)
        row = dict(source=source, forward=forward, hanging=hanging, receiver=expected, departure=s)
        if expected is None:
            assert u(sp + 192) == 0
            return dict(row, rejected="no neighbor")
        assert u(sp + 192) == edge(expected)
        first, far = point(edge(expected)), point(edge(expected) + 12)
        if not forward:
            first, far = far, first
        distance = f32(sp + 544)
        assert abs(distance - math.dist(here, first)) < 3e-5
        if obstruction == "reach":
            assert distance > 1.1 * 0.6
            return dict(row, rejected="reach", distance=distance)
        assert int(g.cmd("p16"), 16) == 1  # r22: candidate enabled
        g.write(base + 8192, pack(">4f", 1 if forward else -1, 0, 0, 0))
        for name, address in (("entry", sp + 3156), ("exit", sp + 3300), ("floor", 0x2350000)):
            g.write(address, pack(">f", 0.1 if name == obstruction else -1.0))
        go(entry + 32, base + 8192, stop_at=0x5A6BA8 if obstruction else 0x5A75EC)
        if obstruction:
            return dict(row, rejected=obstruction)
        assert int(g.cmd("p4"), 16) == 0xD0435D17
        msg = int(g.cmd("p5"), 16)
        assert u(msg + 80) == edge(expected)
        left, inside = g.read(msg + 92, 2)
        assert left == 1 - forward
        assert inside == int({source, expected} != {926, 927})
        target = point(msg + 48)
        size = math.dist(first, far)
        gap = min(0.3 if hanging else 0.5, size - 0.1)
        near(target, [v + gap * (w - v) / size for v, w in zip(first, far)])
        start, bend = point(sp + 3024), point(sp + 3168)
        end = [x + y for x, y in zip(bend, point(sp + 3184))]
        near(bend, [x + y for x, y in zip(start, point(sp + 3040))])
        assert f32(sp + 3056) == f32(sp + 3200) == unpack(">f", pack(">f", 0.2))[0]
        return dict(row, distance=distance, event="d0435d17", left=left, inside=inside,
                    target=target, sweeps=[start, bend, end])

    cases = []
    for hanging in (True, False):
        for a, b in ((922, 927), (927, 926), (926, 924)):
            cases.append(case(a, 0, b, hanging))
            cases.append(case(b, 1, a, hanging))
        cases.append(case(924, 0, None, hanging))
        for gate in ("entry", "exit", "floor"):
            cases.append(case(922, 0, 927, hanging, gate))
    # Last two incoming s values on each braced bend in the paired
    # Museum Continue. Check reach rejection *one input earlier* as well.
    for a, b, prev, hit in ((922, 927, 0.3476649, 0.33966488),
                            (926, 924, 0.3519641, 0.3439641)):
        cases.append(case(a, 0, b, False, "reach", prev))
        cases.append(case(a, 0, b, False, None, hit))
    # Reciprocal horizontal lips, but the receiving one is 1.27 mm higher.
    cases.append(case(1721, 1, 46, False, "reach", 0.40))
    cases.append(case(1721, 1, 46, False, None, 0.388))
    cases.append(case(1721, 1, 46, True, None, 0.30))
    cases.append(case(46, 0, 1721, False, None, 0.30))
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("elf", "placement", "settings"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    checked(args.placement, "620cc538c3bd5a866cbb2400e5a14b28ec4d17efff83f3321fd7e6cdac9d5ea6")
    settings = checked(args.settings, "0a66634d42f4497added4be895f9efb1d90609bb432a4f81fa9cc34d29bc00f4")
    p = PAK(args.placement)
    print(json.dumps(run(args.elf, qemu, lambda g, u, go: probe(g, u, go, p, settings)), indent=2))


if __name__ == "__main__":
    main()
