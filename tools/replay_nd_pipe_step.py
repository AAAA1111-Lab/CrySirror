#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 fixed-vine advancement and actor-reference checks.

Supply the original EBOOT.elf, dc1.psarc anim-player.bin and actor27.psarc
anim-proto-hurt.pak (or actor27 proto.pak with --healthy).
No game bytes are included. This runs in offline PPU
memory with controlled phases, resolved AP leaves, an identity grip frame
and supplied projected distance and length. It is not a retail frame trace.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, execute, player, package, entry, healthy=False):
    prefix = "" if healthy else "hurt-"
    idle = prefix + "wall-pipe-idle"
    name = prefix + ("wall-pipe-idle^climb" if entry else "wall-pipe-climb")
    pages = [package.u32(44 + 12 * i) for i in range(package.u32(16))]
    items = {package.text(max(x for x in pages if x <= pos) + package.u32(pos - 28)): pos
             for pos in package.items["ANIM"]}
    periods, sample, _ = original_channels(g, execute, package, [name, idle])
    ctl, layer, node, leaf = 0x2340000, 0x2341000, 0x2342000, 0x2344000
    keys, dest, out, shim, tmp = 0x2345000, 0x2346000, 0x2347000, 0x2008000, 0x2292000
    path, skill, old = 0x234A000, 0x234B000, 0x234C000
    head = layer + 808
    tr = pack(">8f", 0., 0., 0., 0., 0., 0., 0., 1.)

    def f(addr):
        return unpack(">f", g.read(addr, 4))[0]

    def bind(at, desc, clip, source, deltas):
        flags = unpack_from(">I", player, desc + 12)[0]
        assert flags == 0x44
        g.write(at + 32, tr)
        g.write(at + 64, tr)
        g.write(at + 96, pack(">3I", keys, deltas, 2))
        g.word(at + 120, flags)
        g.word(at + 124, source)
        # Source is an ordinary resolved action leaf. No marker dispatch
        # or reconstruction of the additive skin tree in this probe.
        g.word(source - 4, 0xEF949D7D)
        g.word(source + 8, 0x2500000 + items[clip] - 32)
        g.word(at + 244, tmp + 0x200)
        g.word(at + 256, tmp + 0x300)
        rate = 1. / periods[clip] if periods[clip] else 0.
        g.write(at + 140, pack(">f", rate))
        g.word(at + 192, 0x10000000)
        g.word(at + 204, 1)
        g.write(at + 208, pack(">6f", *([0., 1., 1.] * 2)))

    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(ctl + 152, 1)
    g.word(ctl + 8, layer)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.))
    g.write(layer + 160, tr)
    g.write(tmp + 512, tr)
    g.write(head, pack(">II", node, old if entry else node))
    g.write(node, pack(">II", old if entry else head, head))
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    bind(node, 0xA730 if entry else 0xA778, name, leaf, dest)
    if entry:
        g.write(old, pack(">II", head, node))
        bind(old, 0xA6E8, idle, 0x234D000, 0x234E000)
        edge = 0x6FCAC
        assert unpack_from(">I", player, edge + 4)[0] == 0x80
        assert unpack_from(">I", player, edge + 12)[0] == 0xDBE4EF80
        fade, root_fade = unpack_from(">ff", player, edge + 24)
        assert math.isclose(fade, 0.1, abs_tol=1e-6) and root_fade == -1.
        g.word(node + 204, 2)
        g.write(node + 208, pack(">6f", *([fade, fade, 0.] * 2)))

    # Only resource readiness, event dispatch and non-animated geometry are
    # supplied. Keep original phase update and both channel samplers, including
    # 2D5C80, live. All changes below are confined to temporary QEMU RAM.
    g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))
    g.word(0x2E0FF0, 0x4E800020)
    for code, pc in ((shim, 0x2E4318), (shim + 16, 0x2E2A5C)):
        g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((pc - code - 4) & 0x3FFFFFC)))
    g.write(tmp, pack(">f", .016))
    g.word(0xF3704, 0x4E800020)
    # Return length and projected distance from the two supplied scalars.
    g.write(0x343FC, pack(">II", 0xC0230000, 0x4E800020))
    g.write(0x37224, pack(">II", 0xC0230004, 0x4E800020))
    g.word(skill + 172, ctl)
    g.write(skill + 272 + 16, tr)
    g.write(skill + 272 + 48, tr)
    # Observe f1 instead of calling the spline sampler.
    g.word(0x685F9C, 0xD0210074)
    g.ok("Z0,685fa0,4")

    def advance(code, at, flag):
        g.ok(f"P9={tmp:016x}")
        execute(code, at, 0, flag, 0)

    def distance(start, length=8.034597):
        g.write(path, pack(">2f", length, start))
        for reg, value in ((28, skill), (29, skill), (30, u(0xE10680)), (31, path)):
            g.ok(f"P{reg:x}={value:016x}")
        execute(0x685E88, stop_at=0x685FA0)
        return f(0x2020000 + 116)

    rows = []
    idle_ref = sample(idle, 0xEB87513F, 0.)[8:11]
    phases = [None] * 31 if entry else [i / 100 for i in range(100)]
    for tick, preset in enumerate(phases, 1):
        if preset is not None:
            g.write(node + 232, pack(">f", preset))
        phase = f(node + 232)
        execute(0x2E27D0, node)
        if entry:
            execute(0x2E27D0, old)
            advance(shim + 16, node, 0)
        advance(shim, node, 1)
        if entry:
            advance(shim, old, 0)
        now, weight = f(node + 232), f(node + 228)
        execute(0x2EDBA0, ctl, 0x7339D08C, out)
        motion = unpack(">3f", g.read(out, 12))
        execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
        root = unpack(">3f", g.read(tmp + 544, 12))
        projected = distance(5.87)
        channels = [[sample(name, key, t) for key in (0x76655CC5, 0xEB87513F)]
                    for t in (phase, now)]
        assert all(math.dist(c[4:8], (0., 0., 0., 1.)) < 1e-5 for pose in channels for c in pose)
        expected_delta = [weight * sum(b[i] - a[i] for a, b in zip(*channels)) for i in range(8, 11)]
        expected_root = [-(weight * x + (1. - weight) * y)
                         for x, y in zip(channels[1][1][8:11], idle_ref)]
        assert math.dist(expected_delta, motion) < 2e-6
        assert math.dist(expected_root, root) < 2e-6
        assert abs(projected - 5.87 - math.hypot(*motion)) < 2e-6
        assert abs(distance(8.03) - min(8.034597, 8.03 + math.hypot(*motion))) < 2e-6
        if tick in ((1, 2, 6, 7, 31) if entry else (1, 41, 46, 91, 99)):
            rows.append(dict(phase=phase, weight=weight, align_dy=f(dest + 4),
                             reference_dy=f(dest + 36), motion=motion, distance=projected, root=root))
    return {"clip": name, "checks": len(phases), "samples": rows}


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("elf", type=Path)
    ap.add_argument("player", type=Path)
    ap.add_argument("package", type=Path)
    ap.add_argument("--healthy", action="store_true", help="sample the installed uninjured proto.pak leaves")
    ap.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = ap.parse_args()
    player = checked(args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    checked(args.package, "d3cbb55449bbd9a6557139bb853f386c2de33e6b65379392321634903578acfe" if args.healthy else
            "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d")
    package = PAK(args.package)
    print(json.dumps([run(args.elf, args.qemu, lambda g, u, e:
                          probe(g, u, e, player, package, entry, args.healthy)) for entry in (True, False)], indent=2))
