#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the BCAS20097 braced/free-hang AP blend using owner-supplied files.

Isolated 2D5C80 and 2E4318 with resolved child selections, not a live PS3 capture.
Original blend lambdas, channel sampling, AP inversion and mirror handling;
no game code or assets are shipped. The holder frame is the identity.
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
from replay_nd_npc_ground_adjust import sid
from replay_nd_shimmy_stop import checked


def probe(g, u, execute, b, proto, hurt):
    def word(at):
        return unpack_from(">I", b, at)[0]

    clips = {}
    idle = ("ledge-grab-idle-hurt", "ledge-hang-idle-base")
    move = ("ledge-grab-shuffle-r-hurt", "ledge-hang-strafe-r-short")
    stride = ("ledge-grab-strafe-r-hurt", "ledge-hang-strafe-r-med-hurt")
    periods = {}
    for pkg, which, base in ((proto, 1, 0x2500000), (hurt, 0, 0x3500000)):
        names = (idle[which], move[which]) + (() if which else stride)
        pages = [pkg.u32(44 + i * 12) for i in range(pkg.u32(16))]
        items = {pkg.text(max(x for x in pages if x <= at) + pkg.u32(at - 28)): at
                 for at in pkg.items["ANIM"]}
        clock, sample, _ = original_channels(g, execute, pkg, names, base=base)
        periods.update(clock)
        for name in names:
            clips[name] = (base + items[name] - 32, sample)

    info, node, branch, a, z, out = (0x2200000 + i * 0x1000 for i in range(6))
    # 2D4074 copies the actor's initial info record (+40) into the
    # allocation at graph+164. The grab branch checks +24, shimmies
    # have branch[9]&1 and bypass that gate. Include both as controls.
    start = word(0x1310 + 40)
    assert start == 0x6FF8 and word(start + 24) == 1
    g.write(info, b[start:start + 648])
    g.word(node + 124, branch)
    g.word(node + 244, info)
    # Skip the graph/database resolver only. The children are already
    # linked to the selected leaves; angles, injuries and helper state
    # are not inferred here. 2E01E8 still evaluates the real lambda.
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    rows = []
    for state, pair in ((0x9890, idle), (0x9968, move), (0x99B0, move)):
        root, mirror = word(state + 16), state == 0x99B0
        assert word(state + 12) == 0x44 and word(root - 4) == 0xB249AC72
        g.write(branch - 4, b[root - 4:root + 20])
        g.word(branch, a)
        g.word(branch + 4, z)
        lam = word(root + 12)
        code, constants = word(lam), word(lam + 4)
        assert b[code + 32] == 0
        g.word(branch + 12, branch + 80)
        g.write(branch + 80, pack(">2I", branch + 104, branch + 160))
        g.write(branch + 104, b[code:code + 36])
        g.write(branch + 160, b[constants:constants + 8])
        for addr, name in zip((a, z), pair):
            src = b.index(pack(">2I", 0xEF949D7D, sid(name))) + 4
            assert word(src + 12) == 0
            g.write(addr - 4, b[src - 4:src + 20])
            g.word(addr + 8, clips[name][0])
        g.word(node + 192, int(mirror) << 27)
        for phase in ((0.,) if pair == idle else (0., .25, .5, .75)):
            g.write(node + 232, pack(">f", phase))
            aps = [clips[n][1](n, 0xEB87513F, phase, mirrored=mirror) for n in pair]
            assert all(math.dist(v[4:8], (0., 0., 0., 1.)) < 1e-6 for v in aps)
            for gate in (0, 1):
                g.word(info + 24, gate)
                for weight in (0., .47390342, .9519489, 1.):
                    g.write(info + 80, pack(">f", weight))
                    g.write(out, bytes(32))
                    execute(0x2D5C80, node + 0x800, node, out)
                    target = unpack(">3f", g.read(out, 12))
                    t = weight if gate or b[root + 9] & 1 else 0.
                    expected = [-(x + (y - x) * t) for x, y in zip(aps[0][8:11], aps[1][8:11])]
                    assert math.dist(target, expected) < 1e-6, (root, phase, gate, weight, target, expected)
                    rows.append(dict(state=hex(state), phase=phase, gate=gate, weight=weight, target=target))

    # Apply the original nested strength and support lambdas,
    # with the four walk-hurt selections from the owner packages.
    def blend(addr, src, left, right):
        assert word(src - 4) == 0xB249AC72
        g.write(addr - 4, b[src - 4 : src + 20])
        g.word(addr, left)
        g.word(addr + 4, right)
        lam = word(src + 12)
        code, constants = word(lam), word(lam + 4)
        g.word(addr + 12, addr + 80)
        g.write(addr + 80, pack(">2I", addr + 104, addr + 160))
        assert b[code + 28] == 0 or b[code + 32] == 0
        g.write(addr + 104, b[code : code + 36])
        g.write(addr + 160, b[constants : constants + 8])

    leaves = [0x2207000 + i * 0x1000 for i in range(4)]
    names = [move[0], stride[0], move[1], stride[1]]
    for addr, n in zip(leaves, names):
        src = b.index(pack(">2I", 0xEF949D7D, sid(n))) + 4
        assert not word(src + 12)
        g.write(addr - 4, b[src - 4 : src + 20])
        g.word(addr + 8, clips[n][0])

    keys, dest, tmp, shim = 0x2345000, 0x2346000, 0x2292000, 0x2008000
    layer = 0x2341000
    head = layer + 808
    tr = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    g.word(node + 256, tmp + 0x300)
    g.word(node + 120, 0x44)
    g.word(node + 204, 1)
    g.write(node + 208, pack(">6f", *([0.0, 1.0, 1.0] * 2)))
    g.write(node + 32, tr)
    g.write(node + 64, tr)
    g.write(node + 96, pack(">3I", keys, dest, 2))
    g.write(keys, pack(">2I", 0x76655CC5, 0xEB87513F))
    g.write(head, pack(">II", node, node))
    g.write(node, pack(">II", head, head))
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    # No event callbacks or dynamic resource reads in this isolated test.
    g.word(0x2E0FF0, 0x4E800020)
    g.write(shim, pack(">II", 0xC0290000, 0x48000000 | ((0x2E4318 - shim - 4) & 0x3FFFFFC)))
    g.write(tmp, pack(">f", 0.016))

    def get(at):
        return unpack(">f", g.read(at, 4))[0]

    def vec(at):
        return list(unpack(">3f", g.read(at, 12)))

    def call(pc, *args):
        execute(pc, *args)
        return int(g.cmd("p3"), 16)

    g.word(info + 24, 1)
    for state in (0x9968, 0x99B0):
        root, mirror = word(state + 16), state == 0x99B0
        blend(branch, root, a, z)
        blend(a, word(root), *leaves[:2])
        blend(z, word(root + 4), *leaves[2:])
        g.word(node + 192, 0x10000000 | int(mirror) << 27)
        lam = word(state + 56)
        code = word(lam)
        assert (
            word(code + 28) == 0x15070000
            and word(word(lam + 4)) == sid("from-ups")
            and u(0xDA6CA8) == 0xDE7780
        )
        # Resolve the single native to its BCAS20097 descriptor in scratch RAM.
        g.write(tmp + 0x400, pack(">2I", tmp + 0x410, tmp + 0x4A0))
        g.write(tmp + 0x410, b[code : code + 72])
        g.word(tmp + 0x410 + 28, 0x3F070000)
        g.word(tmp + 0x4A0, u(0xDA6CA8))
        g.word(node + 164, tmp + 0x400)
        for phase in (0.0, 0.125, 0.25, 0.50, 0.75):
            for hang in (0.0, 0.47390342, 1.0):
                rate = (1 - hang) / periods[stride[0]] + hang / periods[stride[1]]
                g.write(info + 80, pack(">f", hang))
                g.write(info + 88, pack(">f", rate))
                for strength in (0.0, 0.179, 0.43, 0.571, 1.0):
                    g.write(info + 76, pack(">f", strength))
                    g.write(out, bytes(32))
                    g.write(node + 232, pack(">f", phase))
                    # The graph's pre-update AP and the two deltas
                    # must follow the same four live weights.
                    execute(0x2D5C80, node + 0x800, node, out)
                    target = vec(out)
                    execute(0x2E27D0, node)
                    g.ok(f"P9={tmp:016x}")
                    execute(shim, node, 0, 1, 0)
                    actual = get(node + 232)
                    assert abs(actual - phase - rate * 0.016) < 1e-6, (actual, phase, rate)
                    assert call(0x2E4804, layer) == node
                    execute(0x2E2840, out, node, 0x76655CC5)
                    execute(0x2E2840, out + 32, node, 0xEB87513F)
                    execute(0x1CF54, out + 64, out, out + 32)
                    d = vec(out + 64)
                    assert math.dist(d, [a + b for a, b in zip(vec(out), vec(out + 32))]) < 1e-6
                    live = (
                        (1 - hang) * (1 - strength),
                        (1 - hang) * strength,
                        hang * (1 - strength),
                        hang * strength,
                    )

                    def marker(key, t):
                        samples = [clips[n][1](n, key, t, mirrored=mirror) for n in names]
                        assert all(math.dist(v[4:8], (0.0, 0.0, 0.0, 1.0)) < 1e-6 for v in samples)
                        return [
                            sum(w * x for w, x in zip(live, axis))
                            for axis in zip(*(v[8:11] for v in samples))
                        ]

                    assert math.dist(target, [-v for v in marker(0xEB87513F, phase)]) < 1e-6
                    for key, loc in [(0x76655CC5, out), (0xEB87513F, out + 32)]:
                        expected = [n - o for n, o in zip(marker(key, actual), marker(key, phase))]
                        assert math.dist(expected, vec(loc)) < 1e-6
                    rows.append(
                        dict(
                            state=hex(state),
                            phase=phase,
                            hang=hang,
                            strength=strength,
                            next=actual,
                            target=target,
                            align=vec(out),
                            ap=vec(out + 32),
                            combined=d,
                        )
                    )
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for param in ("elf", "player", "proto", "hurt"):
        parser.add_argument(param, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    player = checked(args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    checked(args.hurt, "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d")
    checked(args.proto, "d3cbb55449bbd9a6557139bb853f386c2de33e6b65379392321634903578acfe")
    data = run(args.elf, args.qemu, lambda g, u, e: probe(g, u, e, player, PAK(args.proto), PAK(args.hurt)))
    print(json.dumps(data, indent=2))
