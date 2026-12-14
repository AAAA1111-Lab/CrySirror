#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolate the three sources for standing torso animation.

The owner supplies the hash-checked local executable. Each probe uses a
fresh isolated PPC guest with synthetic inputs, no game asset extracts.
The actor implements only ordinary slot zero and one special-flag control;
the visual rig has one joint and a preallocated empty alias table. A clock
of 16 ms drives the original slot-six axis updates. These checks establish
the independent producers. They do not simulate visual acquisition, prove
a live player's flags or select a controller for a particular console frame.
"""
from pathlib import Path
import argparse, json, shutil, struct
from replay_nd_message_button import run


def point(g, u, go):
    def floats(at, *vals):
        g.write(at, struct.pack(">%df" % len(vals), *vals))

    def vec(at):
        return struct.unpack(">4f", g.read(at, 16))

    def read_v2():
        go(store, buf)
        return vec(buf)

    def ret():
        return int(g.cmd("p3"), 16) & 0xFFFFFFFF

    a = 0x2180000
    cache = 0x2190000
    rig = 0x21A0000
    hdr = 0x21B0000
    pose = 0x21C0000
    bone = 0x21D0000
    data = 0x21E0000
    buf = 0x21F0000
    store = 0x2210000
    player = 0x2230000
    for i, w in enumerate((0x7C4019CE, 0x4E800020)):
        g.word(store + 4 * i, w)
    # 708afc initial flags, plus 52c3f4, 3f6a0, f87d8
    g.word(a, 0xD72488)
    g.word(a + 44, 0x80240800 | 0x60000 | 0xC000 | 0x4000000)
    g.word(a + 264, cache)
    g.word(a + 316, player)
    g.word(a + 324, 2)
    g.word(a + 328, 2)
    g.word(a + 332, bone)
    g.word(a + 336, rig)
    g.word(rig, hdr)
    g.word(rig + 8, pose)
    g.word(hdr + 12, 2 << 16)
    ident = (0, 0, 0, 1)
    for i, k in enumerate((0x9C4FB3B0, 0x4F62CD9D)):
        p = bone + 48 * i
        floats(p, 0, 0, 0, 0, *ident)
        g.word(p + 32, k)
        g.write(p + 36, bytes([i]))
        go(0xF6D80, a, k)
        assert ret() == i
    floats(pose, 1, 8, 3, 1, *ident, 2, 5, 7, 1, *ident)
    g.write(data + 33, bytes([1]))
    go(0x172890, cache, 0, data)
    go(0x171F98, cache, a + 324)
    floats(player, 3, 1, 2, 1, 4, 2, 3, 1, 5, 3, 4, 1)
    g.word(player + 56, 0x04000000)
    rows = []
    for flags in (u(a + 44), u(a + 44) | 0x1000):
        g.word(a + 44, flags)
        go(0x2519D0, a, 0)
        rows.append((hex(flags), read_v2()))
    assert vec(cache) == rows[0][1] == (2.0, 5.0, 7.0, 1.0)
    assert rows[1][1] == (4.0, 2.0, 3.0, 1.0)
    return dict(registered=vec(cache), flags=rows)


def visual_root(g, u, go):
    def floats(at, *vals):
        g.write(at, struct.pack(">%df" % len(vals), *vals))

    def vec(at):
        return struct.unpack(">4f", g.read(at, 16))

    def stop(pc, at, *args):
        g.ok(f"Z0,{at:x},4")
        try:
            go(pc, *args, stop_at=at)
        finally:
            g.ok(f"z0,{at:x},4")

    a = 0x2180000
    entry = 0x2190000
    rig = 0x21A0000
    hdr = 0x21B0000
    pose = 0x21C0000
    bone = 0x21D0000
    data = 0x21E0000
    buf = 0x21F0000
    store = 0x2210000
    anim = 0x2230000
    names = 0x2240000
    g.word(a, 0xD85E48)
    g.word(a + 1196, entry)
    g.word(entry + 136, data)
    # No gameplay stat simulation: only visual registration with neutral local rotation.
    floats(entry + 172, 0.5, 0.25, -0.125)
    g.word(a + 292, anim)
    g.word(anim + 4, rig - 48)
    g.word(rig - 24, hdr)
    g.word(hdr + 48, names)
    g.word(hdr + 36, 1)
    g.word(names, 0x19D64D2A)
    g.word(a + 336, rig)
    g.word(rig, hdr)
    g.word(rig + 8, pose)
    g.word(hdr + 12, 1 << 16)
    stop(0x872FC0, 0x87311C, a)
    # The original allocator (1DD20) needs the console heap. Supply
    # exactly its one free alias on the synthetic rig, leaving the
    # original registration, selection and transform code intact.
    g.word(a + 324, 1)
    g.word(a + 332, bone)
    g.ok("P40=0000000000873124")
    g.cmd("c")
    assert int(g.cmd("p40"), 16) == 0x2000100
    assert u(a + 1140) == 0 and u(bone + 32) == 0x38BCBB1F
    rows = []
    for rot in [
        (0, 0, 0, 1),
        (0, 0.70710678, 0, 0.70710678),
        (0.70710678, 0, 0, 0.70710678),
    ]:
        floats(pose, 1, 8, 3, 1, *rot)
        go(0x86E148, buf, a)
        go(0x2A204, buf + 16)
        g.word(store, 0x7C4019CE)
        g.word(store + 4, 0x4E800020)
        go(store, buf + 32)
        rows.append(dict(root=rot, child=vec(buf + 16), forward=vec(buf + 32)))
    assert vec(bone + 16) == (0.0, 0.0, 0.0, 1.0)
    for row, expected in zip(rows, [(0, 0, 1), (1, 0, 0), (0, -1, 0)]):
        assert all(abs(a - b) < 1e-5 for a, b in zip(row["forward"][:3], expected))
    return dict(local_rotation=vec(bone + 16), samples=rows)


def axes(g, u, go):
    actor = 0x2180000
    ctrl = 0x2260000
    anim = 0x2267000
    info = 0x2269000
    world = 0x226B000
    clock = 0x226C000
    buf = 0x2270000

    def floats(addr, *v):
        g.write(addr, struct.pack(f">{len(v)}f", *v))

    def read(addr, n=1):
        return struct.unpack(f">{n}f", g.read(addr, 4 * n))

    g.word(u(u(0xE106F4) - 32768), world)
    g.word(world + 80, clock)
    floats(clock + 20, 0.016)
    g.word(actor, 0xD677D8)
    g.word(actor + 56, 1)
    g.word(ctrl + 4, actor)
    g.word(actor + 292, anim)
    g.word(anim + 164, info)
    # ABI-only thunk: load v2, v3 and v4 from input triples, then return.
    for i, ins in enumerate(
        [*(0x7C0000CE | k << 21 | (k + 2) << 11 for k in range(2, 5)), 0x4E800020]
    ):
        g.word(buf + i * 4, ins)
    z = (0.0, 0.0, 1.0)
    x = (1.0, 0.0, 0.0)

    def sample(prev_axis, goal, body, initial=(0.5, 0.5), n=1):
        go(0x20573C, ctrl)
        assert u(ctrl) == 0xD68408
        floats(info + 92, *initial)
        floats(
            buf + 16,
            *(prev_axis if prev_axis is not None else goal),
            0,
            *(goal if prev_axis is not None else body),
            0,
            *body,
            0,
        )
        for _ in range(n):
            go(buf, ctrl, buf + 16, buf + 32, buf + 48)
            go(0x205B30 if prev_axis is not None else 0x205CC8, ctrl)
        return dict(
            prev_axis=prev_axis,
            target=goal,
            body=body,
            start=initial,
            steps=n,
            phases=read(info + 92, 2),
            velocity=read(ctrl + 24, 2),
        )

    angular = []
    for target, base in [
        (z, z),
        ((1, 0, 1), z),
        ((0, 1, 1), z),
        ((-1, -1, 1), z),
        ((2, 0.1, -1), z),
        ((-2, 0.1, -1), z),
        (x, x),
        (z, x),
        ((0, 0, -1), z),
        ((0, 1, 0), z),
    ]:
        angular.append(sample(None, target, base))
    for prev_axis, goal, base in [
        (z, (1, 0, 1), z),
        ((1, 0, 1), z, z),
        ((1, 0, 1), (-1, 1, 1), z),
        ((1, -0.2, -1), (-1, 0.2, -1), z),
        ((0, 0, 1), (0.001, -0.01, 1), x),
    ]:
        angular.append(sample(prev_axis, goal, base))
        angular.append(sample(prev_axis, goal, base, (0.3, 0.7), 5))
    assert read(ctrl + 12, 3) == (7.0, 60.0, 90.0)
    assert abs(angular[1]["phases"][0] - 0.49787036) < 1e-6
    assert abs(angular[2]["phases"][1] - 0.49858021) < 1e-6
    assert abs(angular[11]["phases"][0] - 0.26751915) < 1e-6
    return dict(limits=read(ctrl + 12, 3), angular=angular)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 is required")
    print(
        json.dumps(
            {
                f.__name__: run(args.elf, args.qemu, f)
                for f in (point, visual_root, axes)
            },
            indent=2,
        )
    )
