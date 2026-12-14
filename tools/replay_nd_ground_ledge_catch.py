#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 targeted ascent: approach, receiver, selector and mixer.

Use owner files: EBOOT.elf anim-player.bin anim-proto-hurt.pak proto.pak.
The trajectory samples and the catch request run in one fixture with
supplied start/end frames, foot results and an already active midjump.
Separate probes cover ordinary entry, the launch clocks, aim, selectors
and both raw-channel transitions at partial and terminal outgoing keys. The
additional flight probe moves the two parents independently; the
orientation query and world contacts are deliberately out of scope.
This is not an observation of controller timing, masks, moving contacts,
animation remapping, final collision response or IK on a live PS3.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from
from audit_nd_particle_post import PAK
from replay_nd_npc_ground_adjust import sid
from replay_nd_message_button import run
from replay_nd_bar_hand_landing import original_channels, load_proto
from replay_nd_shimmy_stop import checked


def verify(g, u, execute, p, b, check_launch=False):
    ability, owner, hero, model, layer, inst, air, vt, opd, code, mem = [
        0x2100000 + i * 0x10000 for i in range(11)
    ]

    def words(p, *args):
        g.write(p, pack(">" + str(len(args)) + "I", *args))

    def reg(n):
        return int(g.cmd(f"p{n:x}"), 16)

    blr = 0x4E800020
    for tbl in (0xD813B8, 0xD81488):
        assert tuple(u(u(tbl + i)) for i in [0, 0x10, 0xA8, 0xB0, 0xB4]) == (
            0x6CA598,
            0x6D46F0,
            0x6D4B40,
            0x6DAAAC,
            0x6CFC70,
        )
    # supplied owner, model, main layer and target
    ident = pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1)
    g.word(ability, 0xD813B8)
    g.write(ability + 32, bytes(16) + ident * 2)
    g.word(ability + 188, air)
    g.write(ability + 288, b"\1")
    g.word(owner + 172, hero)
    g.word(hero + 292, model)
    g.word(model + 168, inst)
    g.word(model + 152, 1)
    g.word(model + 8, layer)
    g.word(layer + 4, 2)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, b"\1")
    # Use D81108 +10 after 6CE0DC. Ignore only the actor parent callback +CC.
    g.word(hero, vt)
    g.word(vt + 204, opd)
    words(opd, code, 0xE17D38)
    words(code, blr)
    # Suppress query initialization, prior action cancellation and
    # control flags, supply scratch allocation and feet cast fractions.
    for pc in [0x6C3314, 0x5792D8, 0x98AAC, 0xD7410, 0xD78B0]:
        words(pc, 0x38600000, blr)
    words(0x910630, 0x3D20021A, 0x1C630010, 0x7C691A14, blr)
    words(0x6C5258, 0x3D20021A, 0xC0290080, blr)
    rt, timer, first, last = [mem + i * 0x1000 for i in range(1, 5)]
    g.word(u(u(0xE106F4) - 0x8000), rt)
    g.word(rt + 80, timer)
    execute(0x6CE0DC, air)
    assert u(air) == 0xD81108

    def point(at, v):
        g.write(at, bytes(16) + ident + pack(">4f", *v, 1) + ident[16:])

    def scalar(at):
        return unpack(">f", g.read(at, 4))[0]

    if check_launch:
        # 6D46F0→6D4B40: normal entry only. Suppress the optional
        # initial-phase override, cleanup side effects and dispatcher;
        # execute the real receiver directly against a supplied main head.
        g.ok("Z0,d720c,4")
        g.ok("Z0,6ca3a0,4")
        head = mem + 0x5500
        g.word(layer + 808, head)
        words(head, layer + 808, layer + 808)
        g.word(model + 164, mem + 0x7000)
        words(0x7E8748, 0x38600000, blr)
        words(0x84A540, blr)
        count = 0
        for d in (1.0, 1.499, 1.5, 2.0):
            for prev, v in [
                ("idle", (0, 0, 0)),
                ("perch", (0, 0, 0)),
                ("perch-point", (0, 0, 0)),
                ("run", (0, 0, 3)),
                ("run", (0, 0, 0)),
                ("idle", (0, 0, 2)),
                ("idle", (0, 0, 2.01)),
                ("idle", (0, 3, 0)),
                ("idle", (-3, 0, 0)),
                ("climb-short-run", (0, 0, 0)),
                ("climb-short-close-run", (0, 0, 0)),
            ]:
                g.word(head + 112, sid(prev))
                g.word(layer + 772, 0)
                g.write(ability + 160, pack(">4f", 0.0, 0.0, 0.0, 1.0))
                point(ability + 32, (0.0, 2.9, d))
                point(hero + 144, (0.0, 0.0, 0.0))
                g.write(hero + 576, pack(">4f", *v, 0.0))
                execute(0x6D46F0, ability, owner, stop_at=0xD720C)
                node = u(reg(5) + 36)
                assert u(u(u(node))) == 0x4FCE28
                g.ok(f"P40={reg(67):016x}")
                g.cmd("c")
                assert reg(64) == 0x6CA3A0, hex(reg(64))
                execute(0x4FCE28, node, hero)
                state, phase, pose, motion, kind = unpack(">I3fI", g.read(layer + 408, 20))
                fast = math.hypot(*v) > 2.0 or prev.startswith("climb-short")
                suffix = "-close" if d < 1.5 else ""
                expected = ("run-" if fast else "idle-") + "climb-ledge-grab" + suffix
                assert u(ability + 300) == sid("climb-ledge-grab-mid-jump" + suffix)
                assert state == sid(expected) and kind == 1 and phase == 0
                assert abs(pose - 0.15) < 1e-6 and abs(motion - 0.15) < 1e-6
                count += 1
        g.ok("z0,6ca3a0,4")
        g.ok("z0,d720c,4")
        return count

    start = (0.0, 0.0, 0.0)
    point(first, start)
    hook = code + 0x100
    words(
        hook,
        0x7DE802A6,
        0x48000001 | ((0x6D7A54 - hook - 4) & 0x3FFFFFC),
        0x3D20021A,
        0x7C4049CE,
        0x7DE803A6,
        blr,
    )
    timing = []
    for end in [(1.0, 1.0, 0.0), (3.0, 0.9, 0.2), (1.0, 2.0, 0.0), (1.0, -2.0, 0.0)]:
        point(last, end)
        g.word(timer + 12, 300)
        execute(0x6D860C, air, first, last)
        sec = scalar(air + 76)
        timing.append((end, sec))
        assert math.isclose(
            sec, max(0.25, -0.2 * end[1], math.hypot(end[0], end[2]) / 8.9), abs_tol=1e-6
        )
        for k in [0, 20, 55, 74, 75, 76, 121]:
            g.word(timer + 12, k + 300)
            execute(hook, air)
            dest = unpack(">3f", g.read(mem, 12))
            execute(u(u(u(air) + 16)), air)
            done = reg(3) & 255
            assert done == int(k / 300 > sec), (k, sec, done)
            assert math.dist(dest, [min(1.0, k / 300 / sec) * d for d in end]) < 1e-5
    g.ok("Z0,d720c,4")
    samples = []
    for forced, hit in [(0, True), (0, False), (1, True)]:
        g.write(0xF504E2, bytes([forced]))
        g.write(mem + 128, pack(">f", 0.25 if hit else -1.0))
        g.word(inst + 36, 17)
        execute(0x6CA598, ability, owner, stop_at=0xD720C)
        node = u(reg(5) + 36)
        # Stop at D720C, then dispatch just the queued node. No string log.
        g.word(0x84A540, blr)
        assert u(u(u(node))) == 0x4FCE28
        g.word(layer + 772, 0)
        execute(u(u(u(node))), node, hero)
        assert (u(inst + 36), u(layer + 824), u(layer + 772)) == (int(forced or not hit), 1, 1)
        assert unpack(">HH", g.read(layer + 388, 4)) == (4, 8)
        state, at, pose, motion, kind = unpack(">I3fI", g.read(layer + 408, 20))
        assert state == sid("ledge-grab-climb") and at == 0 and kind == 1
        assert abs(pose - 0.3) < 1e-6 and abs(motion - 0.2) < 1e-6
        samples.append((forced, hit, u(inst + 36), pose, motion))
    g.ok("z0,d720c,4")
    assert u(u(0xD813B8 + 164)) == 0x6CC2C0
    assert u(u(0xD81108 + 40)) == 0x6D7A54
    # The same ability, this time with no active child and a live
    # midjump head. Keep translation, info publication, and expiry.
    # Bypass orientation, world contact and message side effects.

    words(0x6CC3E0, blr)
    words(0x545C38, blr)
    words(0xD720C, blr)
    actor_link = mem + 0x6100
    g.word(actor_link, hero)
    g.word(hero + 56, 33)
    words(hero + 512 + 176, actor_link, 33)
    g.write(ability + 304, ident[16:])
    g.write(timer + 20, pack(">f", 0.016))
    n = "jump-up-2-75m"
    at = 0x7E4FD0
    original_channels(g, execute, p, [n, "jump-onto-1m"])
    g.word(ability + 296, 0xB52918)
    bank = p.u32(at + 20)
    hierarchy = p.u32(p.u32(at + 8) + 4)
    tab = 0x2250000
    g.word(model + 172 + 84, bank)
    g.word(model + 172 + 88, hierarchy)
    g.word(0xED0750, 1)
    g.word(0xECEF50, bank)
    g.word(0xECEF54, tab)
    words(tab + 16, 2, sid("jump-onto-1m"), tab + 48, sid(n), tab + 52)
    words(tab + 48, 0x2500000 + 0x7E5150 - 32, 0x2500000 + at - 32)
    for name, at0 in [("jump-onto-1m", 0x7E5150), (n, at)]:
        execute(0x2E95C8, bank, hierarchy, sid(name))
        assert reg(3) == 0x2500000 + at0 - 32, (name, hex(reg(3)))
    g.word(model + 164, tab + 0x1000)
    g.word(layer + 808, layer + 0x2000)
    g.word(ability + 292, 0xB52BD0)
    handle = 0x2290000
    g.word(u(0xE10394) - 32768, handle)
    p1, p2 = 0x22A0000, 0x22A1000
    for j, frame in enumerate((p1, p2), 1):
        g.word(handle + j * 4, frame)
        g.write(frame + 72, pack(">IH", 41 + j, j))
        g.write(frame, ident)
    g.write(ability + 176, pack(">2I", handle + 4, 42))

    def it(off):
        return unpack_from(">I", b, off)[0]

    func, script, vars_, arg, rv = [0x2300000 + 0x1000 * i for i in range(5)]
    paths = []
    for slot, (ability_type, st) in enumerate(
        (
            (0xD813B8, sid("climb-ledge-grab-mid-jump")),
            (0xD81488, sid("climb-ledge-grab-mid-jump-close")),
        )
    ):
        g.word(ability, ability_type)
        execute(0x6CE0DC, ability + 432)
        g.word(ability + 188, 0)
        g.write(ability + 288, bytes(2))
        g.word(ability + 300, st)
        g.word(layer + 0x2000 + 112, st)
        # 6D46F0 calls 6CA3A0 with the initialize flag before
        # the actual midjump head. Confirm that stale player info
        # from a previous action is reset even without a child.
        g.write(tab + 0x1000 + 352, pack(">f", 1.0))
        execute(0x6CA3A0, ability, owner, 0xB52918, 1)
        assert scalar(tab + 0x1000 + 352) == 0.0
        samples_xyz = []
        g.write(p1, ident)
        g.write(p2, ident)
        start = (3.0, -2.0, 1.0)
        end = (4.0, -1.0, 1.4)
        point(ability + 32, (end[0], end[1] + 1.75, end[2] + 0.17))
        g.write(ability + 40, pack(">2I", handle + 8, 43))
        point(hero + 144, start)
        g.write(hero + 512 + 112, pack(">4f", 0.0, 0.0, 0.0, 0.0))
        g.word(timer + 12, 300)
        g.ok("Z0,6cfc70,4")
        for k in [0, 5, 10, 14, 19, 24, 29, 34, 38, 43, 48, 53, 58, 62, 67, 72, 75, 77]:
            g.word(timer + 12, k + 300)
            source = 0.025 * k
            dest = -0.015 * k
            g.write(p1, pack(">3f", source, 0.0, 0.0))
            g.write(p2, pack(">3f", 0.0, dest, 0.0))
            if k > 75:
                execute(0x6CA598, ability, owner, stop_at=0x6CFC70)
            else:
                execute(0x6CA598, ability, owner)
            execute(0x29B6C, mem + 0x6300, hero + 144)
            xyz = unpack(">3f", g.read(mem + 0x6300, 12))
            s1 = (start[0] + source, start[1], start[2])
            s2 = (end[0], end[1] + dest, end[2])
            expect = [a + min(1.0, k / 75) * (b - a) for a, b in zip(s1, s2)]
            lam = it((0x136E8, 0x137C0)[slot] + 56)
            g.write(script, b[it(lam) : it(lam) + 44])
            words(func, script, vars_)
            words(arg, 0, tab + 0x1000, inst, 0x3F000000, 0x40A00000, 0x3C83126F)
            execute(0x158288, rv, func, 6, arg)
            assert math.isclose(scalar(rv), min(1.0, k / 75), abs_tol=1e-5), (
                k,
                hex(lam),
                scalar(rv),
            )
            assert math.dist(xyz, expect) < 1e-5, (k, xyz, expect)
            if k in (0, 38, 72, 75, 77):
                samples_xyz.append((k, xyz, scalar(tab + 0x1000 + 352)))
        g.ok("z0,6cfc70,4")
        paths.append((st, samples_xyz))
    return dict(trajectory=timing, request=samples, flights=paths)


def approach(g, u, execute, p):
    pages = [p.u32(44 + i * 12) for i in range(p.u32(16))]
    items = {
        p.text(max(x for x in pages if x <= at) + p.u32(at - 28)): at for at in p.items["ANIM"]
    }
    env, hero, model, tab, grip, out = [0x2160000 + i * 0x10000 for i in range(6)]
    g.word(env + 172, hero)
    g.word(hero + 292, model)
    n = "jump-up-2-75m"
    result = []
    periods = original_channels(g, execute, p, [n])[0]
    g.write(grip, pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1))
    at = items[n]
    bank = p.u32(at + 20)
    hierarchy = p.u32(p.u32(at + 8) + 4)
    g.word(model + 172 + 84, bank)
    g.word(model + 172 + 88, hierarchy)
    g.word(0xED0750, 1)
    g.word(0xECEF50, bank)
    g.word(0xECEF54, tab)
    g.word(tab + 16, 1)
    g.word(tab + 20, sid(n))
    g.word(tab + 24, tab + 32)
    g.word(tab + 32, 0x2500000 + at - 32)
    execute(0x2E95C8, bank, hierarchy, sid(n))
    assert int(g.cmd("p3"), 16) == 0x2500000 + at - 32
    assert at == 0x7E4FD0 and abs(periods[n] - 0.6) < 1e-6
    assert g.read(0xB52BD0, 14) == b"jump-up-2-75m\0"
    for mirror in (0, 1):
        execute(0x6F1DF8, env, 0xB52BD0, grip, out, mirror)

        assert int(g.cmd("p3"), 16) == 1
        point = unpack(">3f", g.read(out, 12))
        assert math.dist(point, (0, -1.75, -0.17)) < 1e-6
        result.append(point)
    return result


def select(g, u, execute, b):
    def word(k):
        return unpack_from(">I", b, k)[0]

    inst, info, fn, code, cs, argv, rv, node, arr = (0x2480000 + j * 0x10000 for j in range(9))

    def invoke(lam, n, *params):
        # Relocate just the current selector, constants, and its child array.
        # Child entries remain indices into the host copy of the same module.
        g.write(code, b[word(lam) : word(lam) + 148])
        g.write(cs, b[word(lam + 4) : word(lam + 4) + 80])
        g.write(fn, pack(">2I", code, cs))
        g.write(node, b[n : n + 24])
        g.word(node + 4, arr)
        g.write(arr, b[word(n + 4) : word(n + 4) + 48])
        g.write(argv, pack(">" + str(1 + len(params)) + "I", node, *params))
        execute(0x158288, rv, fn, 1 + len(params), argv)
        return u(rv)

    def clip(st):
        t = word(st + 16)
        visited = []
        while word(t - 4) == 0x1C3F471C:
            visited.append(hex(t))
            t = invoke(word(t + 12), t, info, inst)
            assert len(visited) <= 12
        assert word(t - 4) == 0xEF949D7D, (hex(t), visited)
        return word(t)

    result = []
    assert word(0x13808 + 16) == 0x43C9C
    for m in (11, 14):
        for f in (0, 1, 2):
            g.word(inst + 48, m)
            g.word(inst + 52, 0)
            g.word(inst + 36, f)
            leaf = clip(0x13808)
            assert leaf == sid("jump-up-2-75m^ledge-hang" if f == 1 else "jump-up-2-75m-hurt")
            result.append((m, f, hex(leaf)))
    return result


def mix(g, u, execute, player, proto, hurt, aim):
    refs = {}
    periods = {}
    flights = ["jump-onto-1m", "jump-onto-1m-close"]
    catches = ["jump-up-2-75m-hurt", "jump-up-2-75m^ledge-hang"]
    for pkg, selection, base in [
        (proto, flights + [catches[1]], 0x2500000),
        (hurt, [catches[0]], 0x3300000),
    ]:
        periods.update(original_channels(g, execute, pkg, selection, base=base)[0])
        pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
        for at in pkg.items["ANIM"]:
            sym = pkg.text(max(x for x in pages if x <= at) + pkg.u32(at - 28))
            refs[sym] = base + at - 32

    def word(k):
        return unpack_from(">I", player, k)[0]

    def xyz(k):
        return unpack(">3f", g.read(k, 12))

    info, keys, tmp, code = 0x2210000, 0x2345000, 0x2292000, 0x2008000
    layer, old, new, middle = 0x2340000, 0x2341000, 0x2342000, 0x2343000
    head = layer + 808
    ident = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.0))
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, ident)
    # As in P187, bypass bank validation for the supplied resolved leaves.
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    g.write(info, player[word(0x1310 + 40) : word(0x1310 + 40) + 648])
    g.write(tmp, pack(">f", 0.016))
    # Midjump has no AP. Bypass animation events in this isolated
    # fixture, not the 2E4318 clock or 2E1778 align sampler.
    g.word(0x2E0FF0, 0x4E800020)

    # BCAS20097 46578C → 2D3E2C → 2E7218 → 2E40C8. The first
    # (main) player layer sets r8=1 and allocates per-node info.
    assert u(0x46578C) == 0x39000001
    g.word(layer + 780, 648)
    g.word(layer + 792, info)
    g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E7FC8 - code - 4) & 0x3FFFFFC)))
    g.ok("Z0,2e81c0,4")

    def step():
        g.ok(f"P9={tmp:016x}")
        execute(code, layer, 0, 0, stop_at=0x2E81C0)

    result = []
    assert periods[flights[0]] == periods[flights[1]] == 0.2
    for last in (72, 75):
        for fi, outgoing in enumerate(flights):
            for incoming in catches:
                assert word(0x13808 + 12) == 4 and word((0x136E8 if fi == 0 else 0x137C0) + 12) == 0
                g.write(layer + 800, pack(">4I", layer + 800, layer + 800, new, old))
                for i, (node, name) in enumerate(((old, outgoing), (new, incoming))):
                    g.write(node, bytes(512))
                    g.write(node, pack(">II", head if not i else old, new if not i else head))
                    leaf = node + 0x400
                    g.word(leaf - 4, 0xEF949D7D)
                    g.word(leaf, sid(name))
                    g.word(leaf + 8, refs[name])
                    g.word(leaf + 12, 0)
                    g.word(node + 120, 4 * i)
                    g.word(node + 124, leaf)
                    g.write(node + 140, pack(">f", 1.0 / periods[name]))
                    g.word(node + 192, 0x10000000 if i else 0x18000000)
                    g.word(node + 204, 1)
                    g.word(node + 244, info)
                    g.word(node + 256, tmp + 0x300)
                    g.write(
                        node + 208,
                        pack(">7f", 0.3 * i, 0.3, 1.0 - i, 0.2 * i, 0.2, 1.0 - i, 1.0 - i),
                    )
                    g.write(node + 32, ident)
                    g.write(node + 64, ident)
                    g.write(node + 96, pack(">3I", keys, 0x2346000 + 0x400 * i, 2))
                    execute(0x2E27D0, node)
                func = tmp + 0x900
                lam = word((0x136E8 if fi == 0 else 0x137C0) + 56)
                at = word(lam)
                g.write(func, pack(">II", func + 16, func + 128))
                g.write(func + 16, player[at : at + 44])
                g.word(old + 164, func)
                g.write(old + 232, pack(">f", 0.0))

                # Use the actual flight clock, finishing at .96 or 1. The next
                # tick publishes 1 in live info but 2E7FC8→2E3048 only
                # refreshes the new head. The previous +248 stays frozen.
                for node, where in [(old, tmp + 0x1100), (new, tmp + 0x1500)]:
                    g.word(node + 248, where)
                    g.word(node + 252, 648)
                g.write(head, pack(">II", old, old))
                g.word(old + 4, head)
                for k in (0, 5, 10, 14, 19, 24, 29, 34, 38, 43, 48, 53, 58, 62, 67, last):
                    g.write(info + 352, pack(">f", k / 75))
                    step()
                    out = unpack(">f", g.read(old + 232, 4))[0]
                    assert abs(out - k / 75) < 1e-6, (k, out, xyz(u(old + 100)))
                g.write(head, pack(">II", new, old))
                g.word(old + 4, new)
                g.write(info + 352, pack(">f", 1.0))
                prev = list(aim)
                samples = []
                for n in range(1, 21):
                    g.write(tmp + 512, pack(">8f", *prev, 0, 0, 0, 0, 1))
                    step()
                    if u(head + 4) == old:
                        phase = unpack(">f", g.read(old + 232, 4))[0]
                        delta = xyz(u(old + 100))
                        assert (
                            abs(phase - last / 75) < 1e-6 and math.dist(delta, (0, 0, 0)) < 1e-6
                        ), (phase, delta)
                    assert (
                        abs(unpack(">f", g.read(new + 232, 4))[0] - n * 0.016 / periods[incoming])
                        < 1e-5
                    )
                    execute(0x2D5C80, new + 0x800, new, tmp + 192)
                    goal = xyz(tmp + 192)
                    execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
                    here = xyz(tmp + 544)
                    a = unpack(">f", g.read(new + 216, 4))[0]
                    w = unpack(">f", g.read(new + 228, 4))[0]
                    expect = [v + (z - v) * min(1, n * 0.016 / 0.2) for v, z in zip(prev, goal)]
                    assert (u(head + 4) == old) == (n < 19)
                    if n in (1, 2, 12, 13, 18, 19):
                        samples.append((n, here))
                    assert (
                        math.dist(here, expect) < 1e-5
                        and abs(a - min(1, n * 0.016 / 0.3)) < 1e-5
                        and abs(w - min(1, n * 0.016 / 0.2)) < 1e-5
                    ), (n, here, prev, goal, expect)
                    prev = here

                if last == 75:
                    result.append((outgoing, incoming, samples))
    g.ok("z0,2e81c0,4")
    return result


def launch_clock(g, u, execute, b, pkg, src, edge, dst, clip, dt):
    """An isolated, already installed outgoing head; real phase, auto edge,
    successor installation and both fade channels. No collision, events,
    motion remapping, or controller scheduling in this fixture."""

    def w(i):
        return unpack_from(">I", b, i)[0]

    def scalar(i):
        return unpack(">f", g.read(i, 4))[0]

    machine, node, group, e, cond, bounds, goal, info = [0x2350000 + i * 0x1000 for i in range(8)]
    free = 0x2360100
    tab, model, tmp, code, keys = [0x2250000 + j * 0x1000 for j in range(5)]
    incoming = clip.split("^")[1]
    names = [clip, incoming]
    periods = original_channels(g, execute, pkg, names)[0]
    pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
    items = {
        pkg.text(max(p for p in pages if p <= i) + pkg.u32(i - 28)): i for i in pkg.items["ANIM"]
    }
    bank = pkg.u32(items[clip] + 20)
    hierarchy = pkg.u32(pkg.u32(items[clip] + 8) + 4)
    g.word(model + 84, bank)
    g.word(model + 88, hierarchy)
    g.word(0xED0750, 1)
    g.word(0xECEF50, bank)
    g.word(0xECEF54, tab)
    # Each selected state names a single clip. Point the test bank
    # at the next requested clip, not a synthesized period or layer weight.
    def relocate(where, state, name):
        i = items[name]
        assert pkg.u32(i + 20) == bank and pkg.u32(pkg.u32(i + 8) + 4) == hierarchy
        g.write(tab + 16, pack(">4I", 1, sid(name), tab + 48, 0))
        g.word(tab + 48, 0x2500000 + i - 32)
        body = w(state + 16)
        assert w(body - 4) == 0xEF949D7D and w(body) == sid(name)
        addr = where + 0x400
        g.write(where, b[state : state + 72])
        g.write(addr - 4, b[body - 4 : body + 24])
        g.word(addr + 4, sid(name))
        g.word(addr + 8, 0x2500000 + i - 32)
        g.word(where + 16, addr)
        g.word(where + 44, 0)
        g.word(where + 48, group if state == src else goal + 0x200)
        g.word(where + 64, 0)
        for j, off in enumerate((56, 60, 68)):
            lam = w(state + off)
            if not lam:
                continue
            s = where + 0x500 + j * 0x100
            g.word(where + off, s)
            g.write(s, pack(">II", s + 16, s + 128))
            g.write(s + 16, b[w(lam) : w(lam) + 48])
            g.write(s + 128, b[w(lam + 4) : w(lam + 4) + 8])

    state = w(src + 48)
    assert w(state) == 1 and w(state + 4) == edge
    assert w(edge) == sid("auto") and w(edge + 12) == w(dst + 4) and w(edge + 4) == 0x80
    condition = w(edge + 8)
    arg = w(condition)
    assert w(condition + 4) == 1 and w(condition + 8) == 0 and w(arg) == 2
    g.write(group, pack(">2I", 1, e))
    g.write(e, b[edge : edge + 36])
    g.word(e + 8, cond)
    g.word(e + 16, goal)
    g.write(cond, b[condition : condition + 16])
    g.word(cond, bounds)
    g.write(bounds, b[arg : arg + 16])
    # One playing node and one free node, per-node snapshots, unmodified
    # main-layer auto enabled. Suppress only animation-event dispatch.
    g.word(machine + 8, model)
    g.word(machine + 780, 648)
    g.word(machine + 792, info)
    g.word(machine + 796, tmp + 16)
    g.write(machine + 800, pack(">4I", free, free, node, node))
    g.write(machine + 828, b"\1")
    ident = pack(">8f", 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    for x, head in ((node, machine + 808), (free, machine + 800)):
        g.write(x, pack(">II", head, head))
        g.write(x + 32, ident)
        g.write(x + 64, ident)
        g.write(x + 96, pack(">3I", keys, x + 0xE00, 2))
        g.word(x + 180, x + 0x900)
        g.word(x + 196, model)
        g.word(x + 244, info)
        g.word(x + 248, x + 0xA00)
        g.word(x + 252, 648)
        g.word(x + 256, tmp + 16)
    relocate(node + 108, src, clip)
    execute(0x2E265C, model, node + 108, info, tmp + 16)
    assert u(node + 132) == sid(clip)
    execute(0x2E06E0, model, node + 108)
    rate = scalar(node + 140)
    assert abs(1 / rate - periods[clip]) < 1e-6
    # Check the original predicate independently of tick accumulation.
    for t in (0.899, 0.9, 1.0):
        g.write(node + 232, pack(">f", t))
        execute(0x2E3A50, node, w(edge), info)
        assert int(g.cmd("p3"), 16) == (e if t >= 0.9 else 0)
    g.write(node + 232, pack(">f", 0.0))
    g.write(node + 208, pack(">6f", *([0.0, 1.0, 1.0] * 2)))
    execute(0x2E2410, node + 108, info, tmp + 16)
    g.word(node + 192, 0x10000000 | ((int(g.cmd("p3"), 16) & 1) << 27))
    g.word(node + 204, 1)
    assert u(node + 192) & 0x08000000 == 0
    execute(0x2E27D0, node)
    relocate(goal, dst, incoming)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(0x2E0FF0, 0x4E800020)
    g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E7FC8 - code - 4) & 0x3FFFFFC)))
    g.write(tmp, pack(">f", dt))
    g.ok("Z0,2e81c0,4")

    def step():
        g.ok(f"P9={tmp:016x}")
        execute(code, machine, 0, 0, stop_at=0x2E81C0)

    for k in range(20):
        phase = scalar(node + 232)
        assert abs(phase - dt * k * rate) < 1e-5
        step()
        if u(machine + 808) == free:
            break
    else:
        raise AssertionError(clip)
    expected = {0.016: (14, 10), 1 / 60: (13, 9), 1 / 30: (6, 4)}
    assert k == expected[dt][int(clip.startswith("run"))]
    assert u(free + 112) == w(dst + 4) and u(free + 132) == sid(incoming) and u(free + 204) == 2
    assert u(free + 192) & 0x08000000
    # At 30 Hz the last update crosses 1 from below .9 and the
    # successor doesn't participate in that update's weight tick.
    weights = []
    for i in range(7):
        if i:
            g.write(info + 352, pack(">f", i / 16))
            step()
        t = min(1.0, dt * (i + int(phase >= 0.9)) / 0.1)
        want = t * t * (3 - 2 * t)
        assert abs(scalar(free + 216) - want) < 1e-5 and abs(scalar(free + 228) - want) < 1e-5
        assert scalar(free + 232) == i / 16 and scalar(node + 232) == 1.0
        weights.append(scalar(free + 216))
    g.ok("z0,2e81c0,4")
    return clip, dt, k, phase, weights


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for key in ("elf", "player", "hurt", "proto"):
        ap.add_argument(key, type=Path)
    ap.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = ap.parse_args()
    if not args.qemu:
        ap.error("qemu-system-ppc64 not found")
    player = checked(
        args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"
    )
    checked(args.hurt, "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d")
    proto = load_proto(args.proto)

    def check(fn, *args2):
        return run(args.elf, args.qemu, lambda g, u, e: fn(g, u, e, *args2))

    result = check(verify, proto, player)
    result["aim"] = check(approach, proto)
    result["clips"] = check(select, player)
    result["transitions"] = check(mix, player, proto, PAK(args.hurt), result["aim"][0])
    result["launch_requests"] = check(verify, proto, player, True)
    result["launch_clocks"] = [
        check(launch_clock, player, proto, src, edge, dst, clip, dt)
        for src, edge, dst, clip in [
            (0x13658, 0xAABF4, 0x136E8, "idle^jump-onto-1m"),
            (0x136A0, 0xAAC5C, 0x136E8, "run^jump-onto-1m"),
            (0x13730, 0xAAE8C, 0x137C0, "idle^jump-onto-1m-close"),
            (0x13778, 0xAAEF4, 0x137C0, "run^jump-onto-1m-close"),
        ]
        for dt in (0.016, 1 / 60, 1 / 30)
    ]
    print(json.dumps(result, indent=2))
