#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 ledge-shimmy stop, isolated PPU replay (not an in-game frame).

Provide the owner's EBOOT.elf, dc1.psarc anim-player.bin and actor27.psarc
anim-proto-hurt.pak. No disc bytes are included here. This seeds the runtime
flags from the audited record layout, not a full actor/state-machine boot.
Keep the two nodes in the same grip frame. Use a controlled outgoing phase
of .4; its real in-game value and the frame's world anchor are not assumed.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels
from replay_nd_message_button import run


def checked(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"unsupported package: {path.name}")
    return data


def probe(g, u, execute, player, package, *, left, interrupt=False):
    state, record = (0x99B0, 0x6A514) if left else (0x9968, 0x69FB4)
    idle = 0x9890
    request, flags, _, target = unpack_from(">4I", player, record)
    fade, root_fade = unpack_from(">2f", player, record + 24)
    assert request == target == unpack_from(">I", player, idle + 4)[0] == 0x2113723F
    assert flags == 0x204 and fade == 1.0 and root_fade == -1.0
    # 2E6C58 → 2E6B20 → 2E67C0 → 2E3610. 0x04 propagates the
    # freeze to older nodes; 0x200 selects curve 4. 2D5DE0 reads
    # mirror from node +192 bit 59, passed to 2EB898 through 2E149C.
    names = ("ledge-grab-shuffle-r-hurt", "ledge-grab-idle-hurt")
    periods, sample, _ = original_channels(g, execute, package, names)
    layer, old, new, third = 0x2340000, 0x2341000, 0x2342000, 0x2343000
    tmp, code = 0x2292000, 0x2008000
    head, free = layer + 808, layer + 800

    def tr(x=0., y=0., z=0.):
        return pack(">8f", x, y, z, 0., 0., 0., 0., 1.)

    def f(at):
        return unpack(">f", g.read(at, 4))[0]

    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.write(free, pack(">IIII", free, free, new, old))
    g.write(new, pack(">II", old, head))
    g.write(old, pack(">II", head, new))
    for node, desc, name in [(old, state, names[0]), (new, idle, names[1])]:
        sflags, = unpack_from(">I", player, desc + 12)
        assert sflags == 0x44
        g.word(node + 120, sflags)
        g.write(node + 140, pack(">f", 1 / periods[name]))
        mode = (int(left) << 27) if node == old else ((flags & 4) << 27)
        g.word(node + 192, 0x10000000 | mode)
        g.word(node + 204, 4 if node == new else 1)
        clock = [fade if node == new else 0., fade, float(node == old)]
        g.write(node + 208, pack(">7f", *clock, *clock, .4 if node == old else 0.))
        g.write(node + 32, tr())
        g.write(node + 64, tr())
    # Isolate the 2D5C80 delta path. Supply inverse(apReference)
    # decoded below by 2EB898 on the real channels, identity rotation.
    branch = 0x48000000 | ((0xABEA88 - 0x2D5C8C) & 0x3FFFFFC)
    g.write(0x2D5C80, pack(">4I", 0x7CA32B78, 0x38840180, 0x38A00020, branch))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.))
    g.write(layer + 160, tr())
    g.write(tmp + 512, tr())
    g.ok("Z0,2e43f0,4")

    def call(pc, node, flag, stop=0x2000100):
        g.write(tmp, pack(">f", .016))
        g.ok(f"P9={tmp:016x}")
        shim = code if pc == 0x2E2A5C else code + 24
        g.write(shim, pack(">II", 0xC0290000, 0x48000000 | ((pc - shim - 4) & 0x3FFFFFC)))
        execute(shim, node, 0, flag, 0, stop_at=stop)
        return int(g.cmd("p3"), 16)

    rows = []
    for tick in range(1, 26 if interrupt else 64):
        # Optional third controlled AP with .2 s linear fade. Verify the
        # nested-weight rule independently of the next gameplay request.
        if interrupt and tick == 21:
            g.write(third, pack(">II", new, head))
            g.word(new + 4, third)
            g.word(head, third)
            g.word(third + 120, 0x44)
            g.word(third + 192, 0x10000000)
            g.word(third + 204, 1)
            g.write(third + 208, pack(">6f", *([.2, .2, 0.] * 2)))
            g.write(third + 32, tr())
            g.write(third + 64, tr())
            g.write(third + 384, tr(.25, -.5, .1))
        extra = interrupt and tick > 20
        hold = call(0x2E2A5C, third, 0) if extra else 0
        lock = call(0x2E2A5C, new, hold)
        assert lock == 1 and call(0x2E2A5C, old, lock) == 1
        for node, name in [(old, names[0]), (new, names[1])]:
            # Stop immediately after native 2E2BB4 has stored +232.
            call(0x2E4318, node, int(node == new and not extra), 0x2E43F0)
            q = sample(name, 0xEB87513F, f(node + 232), mirrored=bool(u(node + 192) & 0x08000000))
            assert math.dist(q[4:8], (0., 0., 0., 1.)) < 1e-5
            g.write(node + 384, tr(*(-x for x in q[8:11])))
        assert abs(f(old + 232) - .4) < 1e-5
        assert abs(f(new + 232) - .016 * tick / periods[names[1]]) < 1e-5
        pose, motion = f(new + 216), f(new + 228)
        s = max(0., 1 - .016 * tick)
        w = 1. - s**3 * (2.5 - 1.5 * s * s)
        assert abs(motion - w) < 1e-5 and abs(pose - w) < 1e-5
        execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
        root = unpack(">3f", g.read(tmp + 544, 12))
        x = (1 - w) * f(old + 384) + w * f(new + 384)
        outer = (tick - 20) * .016 / .2 if extra else 0.
        assert abs(root[0] - ((1 - outer) * x + outer * .25)) < 1e-5
        if tick in [1, 20, 21, 25, 40, 63]:
            rows.append(dict(tick=tick, pose=pose, motion=motion, old_phase=f(old + 232),
                             new_phase=f(new + 232), old_x=f(old + 384), new_x=f(new + 384),
                             root=root, outer=outer))
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("player", type=Path)
    parser.add_argument("hurt", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    player = checked(args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    checked(args.hurt, "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d")
    package = PAK(args.hurt)
    out = {}
    for case in ["left", "right", "interrupt"]:
        out[case] = run(args.elf, args.qemu, lambda g, u, e: probe(
            g, u, e, player, package, left=case != "right", interrupt=case == "interrupt"))
    print(json.dumps(out, indent=2))
