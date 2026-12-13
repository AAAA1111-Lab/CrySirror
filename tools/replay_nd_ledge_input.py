#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 ordinary ledge input, isolated against the owner's EBOOT.elf.

Profile: live special-action priority, moving owner and gait selection are
not emulated here. Supply the resolved AP and display frame and pad input
to 5990F4. Separately check the 373150 velocity and the final 5A62C8
branch after reach and obstruction testing on controlled data. Optional
--trace reads nd-grip-input rows (body, grip, displayed camera, pad) from
CrySirror. None of this is a console gameplay capture.
"""
import argparse
import ast
import json
import math
import re
import shutil
from pathlib import Path
from struct import pack, unpack
from replay_nd_message_button import run


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def mul(a, k):
    return tuple(x * k for x in a)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return tuple(
        a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3] for i in range(3)
    )


def normalize(a):
    z = math.sqrt(dot(a, a))
    return mul(a, 1 / z) if z > 1e-8 else a


def lens(eye, forward, up, fov):
    f = normalize(forward)
    right = normalize(cross(f, up))
    u = cross(right, f)
    s = 1 / math.tan(math.radians(fov) / 2)
    rs, us = mul(right, s * 9 / 16), mul(u, s)
    rows = [a + (-dot(a, eye),) for a in (rs, us, f, f)]
    return list(zip(*rows))


def calc(anchor, angle, axis, cam, key):
    eye, f, up, fov = cam
    f = normalize(f)
    right = normalize(cross(f, up))
    u = cross(right, f)

    def pt(p):
        d = sub(p, eye)
        z = dot(d, f)
        return (dot(d, right) / z, dot(d, u) / z)

    delta = normalize(sub(pt(add(anchor, mul(axis, 0.05))), pt(anchor)))
    dx = dot(axis, (math.cos(angle), 0, -math.sin(angle)))
    c = -dot(normalize(key), delta) * (-1 if dx < 0 else 1)
    return c, math.copysign(
        min(1.0, max(0.0, (abs(c) - 0.5) / (math.sqrt(0.5) - 0.5) / 0.707)), c
    ) * math.sqrt(dot(key, key))


def controlled():
    for axis, angle in [((1.0, 0.5, -0.9), 0.8), ((0, 0.2, -0.7), 1.1), ((-0.91, 0.6, 0.1), -2.7)]:
        for cam in [
            ((0, 0, 2.0), (0, 0, -1), (0, 1, 0), 55),
            ((1.1, 0.2, -1.4), (-0.5, 0.12, 1), (0, 1, 0), 61),
        ]:
            for key in [(1, 0), (0, 1), (-0.7, 0.3), (0.7, -0.29), (0.2, 0.8), (0.2, -0.6)]:
                yield (0.3, 0.7, -0.02), angle, axis, cam, key


def rows(src):
    for line in src:
        if not line.startswith("nd-grip-input "):
            continue
        kv = dict(t.split("=", 1) for t in re.split(r" (?=[a-z0-9]+=)", line.strip())[1:])
        f = lambda k: float(kv[k])
        arr = lambda k: ast.literal_eval(kv[k].removeprefix("Vec3").removeprefix("Some"))
        t = int(kv["tick"])
        if kv["camera"] == "None":
            continue
        p0, p1, cam, key, ang = arr("p0"), arr("p1"), arr("camera"), arr("pad"), f("yaw")
        axis = sub(p1, p0)
        anchor = add(p0, mul(normalize(axis), f("s")))
        args = (anchor, ang, axis, cam, key)
        yield t, kv, args


def probe(g, u, execute, opts):
    ctl, pad, w, gate, out = 0x2341000, 0x2342000, 0x2008000, 0x2008100, 0x2350000
    b = 0x4E800020

    def code(a, *z):
        g.write(a, pack(">%dI" % len(z), *z))

    def vec(a, t):
        g.write(a, pack(">4f", *t))

    def x(a):
        return unpack(">4f", g.read(a, 16))[0]

    def branch(a, d, link=1):
        return 0x48000000 | ((d - a) & 0x3FFFFFC) | link

    # Isolate an enabled ledge controller with a valid live grip.
    for pc in [0x708EF0, 0x378B7C]:
        code(pc, 0x38600001, b)
    code(0x2932C, b)
    # Caller supplies resolved view-projection matrix, pose, dimensions and edge.
    def transfer(pc, src, dst, n):
        ins = [0x3D200235, 0x39290000 | src, 0x38630000 | dst]
        for j in range(n):
            ins.extend([0x7C0048CE, 0x7C0019CE, 0x39290010, 0x38630010])
        code(pc, *ins, b)

    transfer(0x29B6C, 0x80, 0, 2)
    transfer(0x5801B0, 0xC0, 208, 4)
    edge = 0x2348000
    g.word(u(0xDB7F44), edge)
    g.word(0x1025E28, 1280)
    g.word(0x1025E2C, 720)
    g.write(0xF504DC, b"\1")
    code(w, 0x7DE802A6, 0x7C4028CE, branch(w + 8, 0x5990F4), 0x3D200235, 0x7C4049CE, 0x7DE803A6, b)

    def process(anchor, angle, axis, cam, key):
        vec(out + 64, (math.sqrt(dot(key, key)),) * 4)
        vec(out + 128, (*anchor, 1))
        vec(out + 144, (0, math.sin(angle / 2), 0, math.cos(angle / 2)))
        for j, vv in enumerate(lens(*cam)):
            vec(out + 192 + 16 * j, vv)
        g.write(edge, pack(">12f8x4H", 0, 0, 0, *axis, 0, 1, 0, 0, 0, -1, 65535, 65535, 4, 0))
        g.write(pad + 128, pack(">2f", key[0], -key[1]))
        execute(w, ctl, pad, out + 64)
        c, expect = calc(anchor, angle, axis, cam, key)
        real = x(out)
        return c, expect, real

    # Verify camera orientation, rising/falling edges, mirror and stick sign.
    cases = list(controlled())
    err = [abs(x - y) for _, x, y in (process(*args) for args in cases)]
    assert max(err) < 0.001, err
    print(json.dumps(dict(controlled=len(cases), max_error=max(err))))
    if opts.trace:
        count = 0
        with opts.trace.open() as fp:
            for tick, k, args in rows(fp):
                if not opts.start <= tick <= opts.end:
                    continue
                c, p, y = process(*args)
                assert abs(p - y) < 0.001, (tick, c, p, y)
                count += 1
                print(
                    json.dumps(
                        dict(
                            tick=tick,
                            body=k["body"],
                            edge=int(k["edge"]),
                            pad=args[-1],
                            raw=float(k["raw"]),
                            screen_cos=c,
                            retail=y,
                        )
                    )
                )
        assert count, "no matching input samples"
    # Use the real final ordinary branch on a controlled unobstructed reach.
    code(w, 0x7DE802A6, 0xC0260000, 0xC0460004, branch(w + 12, 0x373150), 0x7C4021CE, 0x7DE803A6, b)
    code(gate, 0xC3630000, 0xC3830004, 0xC3A30008, branch(gate + 12, 0x5A62C8, 0))
    for label, result in ((0x5A62F0, 0), (0x5A794C, 1), (0x5A7230, 2), (0x5A638C, 3)):
        code(label, 0x38600000 + result, b)
    vec(ctl + 32, (0,) * 4)
    vec(ctl + 48, (0,) * 4)
    g.write(out + 96, pack(">2f", 0.016, 30))
    outcomes = []
    value = velocity = 0.0
    for fv in [1] * 4 + [0] * 15:
        vec(out + 80, (fv, 0, 0, 0))
        execute(w, ctl + 48, ctl + 32, out + 80, out + 96)
        z = x(ctl + 32)
        g.write(ctl, pack(">3f", 0.25, abs(z), -1))
        for rid, val in [(16, 0), (17, ctl), (30, u(0xE105B8))]:
            g.ok(f"P{rid:x}={val:016x}")
        execute(gate, ctl)
        value0 = value
        d = value0 - fv
        step = (30 * d + velocity) * 0.016
        zeta = 0.016 * 30
        decay = 1 / (1 + zeta + 0.48 * zeta**2 + 0.235 * zeta**3)
        velocity = (velocity - 30 * step) * decay
        value = fv + (d + step) * decay
        assert abs(value - z) < 1.0e-5, (value, z)
        actual = ("hold", "left", "right", "keep")[int(g.cmd("p3"), 16)]
        assert actual == (
            "hold" if abs(z) < 0.005 else "right" if z > 0.05 else "left" if z < -0.05 else "keep"
        )
        outcomes.append([fv, z, actual])
    print(json.dumps(dict(controlled_filter=outcomes)))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    p.add_argument("--trace", type=Path)
    p.add_argument("--start", type=int, default=18860)
    p.add_argument("--end", type=int, default=18879)
    args = p.parse_args()
    run(args.elf, args.qemu, lambda g, u, execute: probe(g, u, execute, args))
