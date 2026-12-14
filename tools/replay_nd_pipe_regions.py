#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 isolated PPU: train rail action targets versus region entry.

Inputs: owner's EBOOT.elf, anim-player.bin, anim-train-wreck-climb.pak,
train-wreck-climb-fg-ingame10.pak. No game bytes are included. Both
locator and region are children of the same car. Work inside that rigid
frame, with the resolved clip at phase zero and full motion weight. This
does not run the script scheduler, the previous action or a console frame.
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


def probe(g, u, execute, player, package, fg, rail):
    name = f"bottom-rail-break-{rail}-drake"
    at, sid, inset = {1: (0xB390, 0xA53F5713, .050768),
                      2: (0xB010, 0xA87C71CA, .202483)}[rail]
    ap = 0x1CEB0
    assert fg.u32(ap + 36) == 0x3EB15A63 and fg.u32(at + 4) == sid
    assert fg.u32(ap + 64) == fg.u32(at + 16) == 0x19320
    assert fg.u32(0x19320 + 36) == 0x6A05E564
    assert fg.u32(at + 24) == at + 48 and fg.u32(at + 48 + 12) == 0x10006
    pages = [package.u32(44 + 12 * i) for i in range(package.u32(16))]
    items = {package.text(max(x for x in pages if x <= pos) + package.u32(pos - 28)): pos
             for pos in package.items["ANIM"]}
    periods, _, _ = original_channels(g, execute, package, [name])
    state, _, flags = unpack_from(">3I", player, 0xBC94)
    assert state == 0xC16536EE and flags == 0x1074

    layer, node, leaf = 0x2341000, 0x2342000, 0x2344000
    keys, deltas, shim, tmp = 0x2345000, 0x2346000, 0x2008000, 0x2292000
    head = layer + 808
    identity = pack(">8f", 0., 0., 0., 0., 0., 0., 0., 1.)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.))
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, identity)
    g.write(head, pack(">II", node, node))
    g.write(node, pack(">II", head, head))
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(node + 96, pack(">3I", keys, deltas, 2))
    g.word(node + 120, flags)
    g.word(node + 124, leaf)
    g.word(leaf - 4, 0xEF949D7D)
    g.word(leaf + 8, 0x2500000 + items[name] - 32)
    g.word(node + 244, tmp + 0x200)
    g.word(node + 256, tmp + 0x300)
    g.write(node + 140, pack(">f", 1. / periods[name]))
    g.word(node + 192, 0x10000000)
    g.word(node + 204, 1)
    g.write(node + 208, pack(">6f", *([0., 1., 1.] * 2)))
    # SPW translation is xyz, not xyzw. Preserve the rotation exactly.
    g.write(node + 32, fg.b[ap:ap + 12] + bytes(4) + fg.b[ap + 16:ap + 32])
    g.write(node + 64, identity)
    g.write(tmp + 512, identity)
    # Force resource ready in scratch RAM. 2D60F8 -> 2D5C80 -> 2E1778
    # still samples the supplied clip and evaluates the actual target.
    g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))
    execute(0x2E27D0, node)
    execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
    root = unpack(">3f", g.read(tmp + 544, 12))

    region, shape, level, point = 0x2350000, 0x2351000, 0x2352000, 0x2353000
    g.write(region, fg.b[at:at + 48])
    g.word(region + 12, 0)
    g.word(region + 16, 0)  # parent-local test, no world transform
    g.word(region + 24, shape)
    g.word(region + 28, 0)  # no tag callbacks in this isolated test
    g.write(shape, fg.b[at + 48:at + 48 + 16 + 112 * 6])
    g.word(shape, 0)
    # Supply allocator storage, not plane coefficients. 110CD0 computes
    # the six planes from the original face matrices in simulated RAM.
    g.write(0x910094, pack(">II", 0x3C600236, 0x4E800020))
    execute(0x110CD0, region, level)
    planes = [unpack(">4f", g.read(shape + 80 + 112 * i, 16)) for i in range(6)]
    gaps = [-sum(a * b for a, b in zip(q, (*root, 1.))) for q in planes]
    assert gaps.index(min(gaps)) == 5 and abs(gaps[5] - inset) < 1e-5
    normal = planes[5][:3]
    assert abs(math.hypot(*normal) - 1.) < 1e-6

    # New contact threshold = 0; the retained-contact margin is not used.
    g.write(shim, pack(">II", 0xC0290000, 0x48000000 | ((0x114D60 - shim - 4) & 0x3FFFFFC)))
    g.write(tmp, pack(">f", 0.))
    samples = []
    for distance in (0., gaps[5] - .0001, gaps[5] + .0001):
        xyz = [a + distance * b for a, b in zip(root, normal)]
        g.write(point, pack(">4f", *xyz, 1.))
        g.ok(f"P9={tmp:016x}")
        execute(shim, region, point)
        samples.append(dict(distance_m=distance, inside=bool(int(g.cmd("p3"), 16) & 255)))
    assert [x["inside"] for x in samples] == [True, True, False]
    return dict(clip=name, target_car_local=root, face_6=planes[5],
                target_inset_m=gaps[5], checks=samples)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("elf", "player", "climb", "fg"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    player = checked(args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    checked(args.climb, "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79")
    checked(args.fg, "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc")
    package, fg = PAK(args.climb), PAK(args.fg)
    rows = [run(args.elf, args.qemu, lambda g, u, execute: probe(
        g, u, execute, player, package, fg, rail)) for rail in (1, 2)]
    print(json.dumps(rows, indent=2))
