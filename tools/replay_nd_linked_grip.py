#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 ledge facing under supplied, already world-resolved edge inputs.

Use the owner's hash-checked EBOOT.elf. This runs 59086C and its actual
373150 controller in isolated QEMU RAM. It does not reproduce where, or
on which game tick, the native traversal controller picks an edge.
"""
import argparse
import json
import math
from pathlib import Path
import re
import shutil
from struct import pack, unpack

from replay_nd_message_button import run


def facing(yaw):
    return -math.sin(yaw), 0., -math.cos(yaw)


def angle(rad):
    return math.atan2(math.sin(rad), math.cos(rad))


def reference(before, dst, velocity, dt):
    # 590A80: the time coefficient is 12, not a duration in seconds.
    x = 12. * dt
    exp = 1. / (1. + x + .48 * x**2 + .235 * x**3)
    delta = angle(before - dst)
    change = dt * (12. * delta + velocity)
    return angle(dst + (delta + change) * exp), (velocity - 12. * change) * exp


def from_trace(log, tick, contact):
    """Use only the two resolved edge frames, not the measured result."""
    frames = {}
    with log.open() as stream:
        for line in stream:
            if line.startswith("nd-grip tick="):
                at = int(line.split()[1][5:])
                if at in (tick - 1, tick):
                    frames[at] = line
                if len(frames) == 2:
                    break
    prev, cur = frames[tick - 1], frames[tick]
    def vec(key, row):
        return tuple(map(float, re.search(rf"\b{key}=Vec3\(([^)]+)", row).group(1).split(",")))
    flags = int(re.search(r"flags=([0-9a-f]+)", cur).group(1), 16)
    if not contact:
        # Deliberately independent, controlled yaw and target samples.
        before = float(re.search(r"yaw=([^ ]+)", prev).group(1))
        return before, vec("n0", cur), [vec("n1", cur)] * 12, flags

    # The motion clock advances the moving owner after player placement.
    # Re-express both linked faces in the owner's *same* pose. The previous
    # boundary contains the world axes used at the beginning of this step.
    def link(row):
        return tuple(map(int, re.search(r"body: Some\((\d+)\), edge: (\d+)", row).groups()))

    def unit(x):
        return tuple(t / math.hypot(*x) for t in x)

    def cross(a, b):
        return tuple(a[i-2]*b[i-1] - b[i-2]*a[i-1] for i in range(3))

    def basis(n0, n1):
        side = unit(cross(n0, n1))
        return side, unit(cross(n1, side)), unit(n1)

    source, dest = link(prev), link(cur)
    geometry = {(x["body"], x["index"]): x for x in json.loads(contact.read_text())["features"]}
    a, b = geometry[source], geometry[dest]
    assert source[0] == dest[0] and dest[1] in a["links"]
    old = basis(a["n0"], a["n1"])
    here = basis(vec("n0", prev), vec("n1", prev))

    def rotate(v):
        local = [sum(x*y for x, y in zip(axis, v)) for axis in old]
        return tuple(sum(x[i]*y for x, y in zip(here, local)) for i in range(3))

    prior = here[2]
    return math.atan2(-prior[0], -prior[2]), rotate(b["n0"]), [rotate(b["n1"])] * 12, flags


def fixture(g, u, execute, args):
    ctl, ref, edge, out = 0x2341000, 0x2342000, 0x2343000, 0x2344000
    # The only stub supplies the game clock. 378CBC and 378E70 receive
    # resolved normals so that the moving owner's transform is not applied twice.
    g.write(0x46938, pack(">III", 0x3D200235, 0xC0290000, 0x4E800020))
    g.write(0x2350000, pack(">f", args.dt))
    g.write(0xF504DC, b"\1")
    g.word(ref, edge)
    up = (0., 1., 0.)
    cases = {
        "positive": (0., up, [facing(.20)] * 14, 4),
        "negative": (0., up, [facing(-.20)] * 14, 4),
        "wrap": (3.10, up, [facing(-3.)] * 12, 4),
        "reversal": (0., up, [facing(.20)] * 4 + [facing(-.15)] * 9, 4),
    }
    if args.trace:
        cases[f"T{args.tick}"] = from_trace(args.trace, args.tick, args.contact)
    for label, (yaw, n0, vectors, flags) in cases.items():
        g.write(edge + 60, pack(">H", flags))
        g.write(edge + 24, pack(">3f", *n0))
        g.write(ctl + 176, bytes(16))
        tr = pack(">8f", .12, 3., 4., 0., 0., math.sin(yaw/2), 0., math.cos(yaw/2))
        velocity = 0.
        steps = []
        for i, n1 in enumerate(vectors):
            dst = math.atan2(-n1[0], -n1[2])
            g.write(edge + 36, pack(">3f", *n1))
            execute(0x59086C, out, ctl, ref, 0, *unpack(">4Q", tr))
            nxt = g.read(out, 32)
            assert tr[:16] == nxt[:16], "original changed translation"
            tr = nxt
            qx, qy, qz, qw = unpack(">4f", tr[16:])
            assert max(abs(qx), abs(qz)) < 1.e-5
            actual = angle(2. * math.atan2(qy, qw))
            rate, = unpack(">f", g.read(ctl + 176, 4))
            yaw, velocity = reference(yaw, dst, velocity, args.dt)
            err = abs(angle(yaw - actual)), abs(velocity - rate)
            assert err[0] < 1.e-5 and err[1] < 5.e-5, (label, i, err, yaw, actual, rate)
            steps.append((actual, rate, *err))
        print(json.dumps(dict(case=label, samples=len(steps), target=dst, first=steps[0][:2],
                              final=steps[-1][:2], max_errors=[max(s[j] for s in steps) for j in (2, 3)])))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--trace", type=Path)
    parser.add_argument("--contact", type=Path, help="same-owner contact.json with both linked edges")
    parser.add_argument("--tick", type=int, default=15419)
    parser.add_argument("--dt", type=float, default=.016)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    run(args.elf, args.qemu, lambda g, u, execute: fixture(g, u, execute, args))
