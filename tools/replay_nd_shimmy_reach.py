#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 ordinary ledge shimmy: reach and final decision.

Requires the owner's hash-checked EBOOT.elf. Optional --contact uses a
CrySirror contact.json with the short, linked train-car holds. No assets are
embedded. World-resolved segments, unobstructed sweeps and a full, already
filtered lateral input are supplied, not measured in a running console.
The ordinary choice block is entered *after* special corner handling.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack

from replay_nd_message_button import run


def word_float(bits):
    return unpack(">f", pack(">I", bits))[0]


def geometry(contact):
    if contact:
        features = json.loads(contact.read_text())["features"]
        db = {e["index"]: e for e in features if e["body"] == 1292}
        for a, b in ((139, 153), (150, 148), (220, 217)):
            assert db[a]["links"] == [None, b] and db[b]["links"] == [a, None]
            assert db[a]["owner"] == db[b]["owner"] == "train-wreck-car-b-1"
            yield f"car-{a}-{b}", [db[a], db[b]]
    # Distinguish a bare length check, a test on the first segment alone,
    # and an unrestricted sum over all links. Vary the bend and flags.
    for flags, cosine in ((4, .3499), (4, .3501), (32, 1.), (0, 1.)):
        yield f"synthetic-{flags}-{cosine}", [
            dict(index=0, links=[None, 1], p0=(0, 0, 0), p1=(.085, 0, 0),
                 n0=(0, 1, 0), n1=(0, 0, 1), flags=4),
            dict(index=1, links=[0, None], p0=(.085, 0, 0), p1=(.2, 0, 0),
                 n0=(0, 1, 0), n1=(math.sqrt(1-cosine*cosine), 0, cosine), flags=flags),
        ]


def probe(g, u, execute, contact):
    base, ref, point, out, job = 0x2341000, 0x2347000, 0x2348000, 0x2349000, 0x234A000
    sync, submit, collect, gate = 0x2008000, 0x2008100, 0x2008200, 0x2008300
    blr = 0x4E800020

    def code(pc, *words):
        g.write(pc, pack(f">{len(words)}I", *words))

    def branch(pc, target, link=True):
        return 0x48000000 | ((target-pc) & 0x3FFFFFC) | int(link)

    def reg(index, value):
        g.ok(f"P{index:x}={value:016x}")

    def miss(addr):
        g.write(addr, pack(">f", -1.))

    # No collision provider in a detached controller. Stub only query
    # submission, initialization, and delivery, not traversal/normal tests.
    for pc in (0x6C3314, 0x6C33E0, 0x6C5A10, 0x6C6470, 0x6C3660, 0x3A74F0, 0x6C4A70):
        g.word(pc, blr)
    miss(0x2350000)
    code(0x6C5258, 0x3D600235, 0xC02B0000, blr)
    # Save LR, load point and direction in v2/v3, call the unmodified
    # routine, and store v2 at r14 for the two returning paths.
    code(sync, 0x7DE802A6, 0x7C4020CE, 0x7C6028CE, branch(sync+12, 0x599B40),
         0x7C4071CE, 0x7DE803A6, blr)
    code(submit, 0x7DE802A6, 0x7C4028CE, 0x7C6030CE, branch(submit+12, 0x59B7B8),
         0x7DE803A6, blr)
    code(collect, 0x7DE802A6, branch(collect+4, 0x59B268), 0x7C4071CE, 0x7DE803A6, blr)
    # Feed reach (f27), absolute filtered input (f28), clear sweep (f29)
    # and no corner veto (r16). Observe which branch is reached; do not
    # dispatch an animation or run any of the owning character's logic.
    code(gate, 0xC3630000, 0xC3830004, 0xC3A30008, branch(gate+12, 0x5A62C8, False))
    for label, result in ((0x5A62F0, 0), (0x5A794C, 1), (0x5A7230, 2)):
        code(label, 0x38600000 + result, blr)

    def choice(reach, side):
        g.write(point, pack(">3f", reach, abs(side), -1.))
        g.write(point+32, pack(">4f", side, 0, 0, 0))
        reg(30, u(0xE105B8))
        reg(16, 0)
        reg(17, point)
        execute(gate, point)
        return ("hold", "left", "right")[int(g.cmd("p3"), 16)]

    assert u(u(0xE105B8)-30988) == 0x3DD70A3E
    for bits in (0x3DD70A3D, 0x3DD70A3E, 0x3DD70A3F):
        value = word_float(bits)
        result = [choice(value, side) for side in (-1, 1)]
        assert result == (["hold", "hold"] if bits == 0x3DD70A3D else ["left", "right"])
        print(json.dumps(dict(bits=hex(bits), metres=value, choices=result)))

    for name, pair in geometry(contact):
        for edge in pair:
            # World axes are supplied, so do not apply a second owner
            # transform through EdgeForeground.
            links = [0xFFFF if v is None else v for v in edge["links"]]
            i = edge["index"]
            g.write(base+64*i, pack(">12f8x4H", *edge["p0"], *edge["p1"], *edge["n0"],
                                    *edge["n1"], *links, edge["flags"] & ~0x2000, i))
        for index, edge in enumerate(pair):
            i = edge["index"]
            length = math.dist(edge["p0"], edge["p1"])
            for fraction in (.5, 0., 1.):
                for side in (-1, 1):
                    line = list(zip(edge["p0"], edge["p1"]))
                    pos = [a + (b-a)*fraction for a, b in line]
                    vec = [(b-a)*side/length for a, b in line]
                    g.write(point, pack(">8f", *pos, 0., *vec, 0.))
                    reg(14, out)
                    g.word(ref, base+64*i)
                    for k in range(6):
                        miss(0x2020000 - 1392 + 484 + 144*k)
                    execute(sync, ref, point, point+16, 0, 0, 0, 0, 0)
                    distance = word_float(u(out))
                    # Empty → completed asynchronous query, same free path.
                    code(0x3A6F98, 0x38600000, blr)
                    g.word(ref, base+64*i)
                    execute(submit, job, ref, point, point+16, 0, 0, 0, 0)
                    assert 1 <= u(job+960) <= 6
                    for k in range(6):
                        miss(job+212+144*k)
                    code(0x3A6F98, 0x38600001, blr)
                    execute(collect, job)
                    queued = word_float(u(out))
                    decision = choice(queued, side)
                    assert abs(distance-queued) < 1e-5
                    # Both ways on every pair: either stay on this segment,
                    # or extend through the compatible terminal segment.
                    expected = length * (fraction if side < 0 else 1.-fraction)
                    link = pair[1-index]
                    if (side > 0) == (index == 0) and link["flags"] & 0x24:
                        if sum(a*b for a, b in zip(edge["n1"], link["n1"])) >= .35:
                            expected = max(0., expected + math.dist(link["p0"], link["p1"]) - .05)
                    assert abs(distance-expected) < 1e-5, (name, i, fraction, side, distance, expected)
                    assert decision == ("hold" if queued < word_float(0x3DD70A3E)
                                        else "left" if side < 0 else "right")
                    print(json.dumps(dict(case=name, edge=i, fraction=fraction, direction=side,
                                          sync=distance, queued=queued, choice=decision)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--contact", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    run(args.elf, args.qemu, lambda g, u, execute: probe(g, u, execute, args.contact))
