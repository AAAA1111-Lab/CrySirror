#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 up-sector jumps: bracket, four selector rows, pose and clock.
Run on the user's files only. These are isolated original functions with
supplied rail contacts, identity departure, resolved ANIM bank and channels.
Neither candidate search nor a live console route is being reproduced here.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from
from replay_nd_bar_hand_landing import original_channels, load_proto
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
from replay_nd_shimmy_stop import checked


def check_mid_gate(g, u, execute, b):
    # One linked local auto edge, enabled update and no queued
    # override. 2E7FC8 calls 2E6C58 *before* this tick's phase
    # update, not just at phase 1. Stop before installing the target.
    # Skip when rejected just before the first 2E3048 instead.
    def w(i):
        return unpack_from(">I", b, i)[0]

    machine, node, group, e, cond, bounds, goal, info = [0x2350000 + i * 0x1000 for i in range(8)]
    src = 0x9E30
    edge = 0x6C0EC
    state = w(src + 48)
    assert any(w(state + 4) + i * 36 == edge for i in range(w(state)))
    assert w(edge) == 0x11E3B022 and w(edge + 12) == w(0x9E78 + 4) and w(edge + 4) == 0x80
    condition = w(edge + 8)
    arg = w(condition)
    assert w(condition + 4) == 1 and w(condition + 8) == 0 and w(arg) == 2
    g.word(machine + 808, node)
    g.word(machine + 812, node)
    g.word(machine + 792, info)
    g.write(machine + 828, b"\1")
    g.word(node, machine + 808)
    g.word(node + 4, machine + 808)
    g.write(node + 108, b[src : src + 72])
    g.word(node + 108 + 44, 0)
    g.word(node + 108 + 48, group)
    g.write(group, pack(">2I", 1, e))
    g.write(e, b[edge : edge + 36])
    g.word(e + 8, cond)
    g.word(e + 16, goal)
    g.write(goal, b[0x9E78 : 0x9E78 + 72])
    g.write(cond, b[condition : condition + 16])
    g.word(cond, bounds)
    g.write(bounds, b[arg : arg + 16])
    g.ok("Z0,2e6eb8,4")
    g.ok("Z0,2e8080,4")
    for t in (0.0, 0.875, 0.899, 0.9, 0.92, 0.97, 1.0):
        g.write(node + 232, pack(">f", t))
        execute(0x2E3A50, node, w(edge), info)
        val = int(g.cmd("p3"), 16)
        assert val == (e if t >= 0.9 else 0), (t, val)
        execute(0x2E7FC8, machine, 0, 0, stop_at=0x2E6EB8 if val else 0x2E8080)
        if val:
            assert int(g.cmd("p4"), 16) == goal
            assert int(g.cmd("pa"), 16) == 2

    g.ok("z0,2e6eb8,4")
    g.ok("z0,2e8080,4")


def probe(g, u, execute, b, pkg, contacts):
    check_mid_gate(g, u, execute, b)
    hero, target, props, model, cell, node, info, inst, argv, rv, fn, code, cs = (
        0x2100000 + j * 0x10000 for j in range(13)
    )
    bank_base = 0x2500000
    assert u(u(0xD72488 + 0x1A4)) == 0x52CB1C and u(u(0xD74738 + 0x30)) == 0x598B58
    assert [u(u(0xD748F8 + j)) for j in (8, 16)] == [0x5A48DC, 0x5A3BA0]
    ident = pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1)
    g.word(hero, 0xD72488)
    g.write(0xF40700, bytes(16) + ident * 2)

    def word(i):
        return unpack_from(">I", b, i)[0]

    t = word(16)
    ex = {word(i): word(i + 4) for i in range(t + 8, t + 8 + 8 * word(t + 4), 8)}

    def invoke(addr, *params):
        g.write(code, b[word(addr) : word(addr) + 112])
        g.write(cs, b[word(addr + 4) : word(addr + 4) + 24])
        g.write(fn, pack(">II", code, cs))
        g.write(argv, pack(">" + str(len(params)) + "I", *params))
        execute(0x158288, rv, fn, len(params), argv)
        return u(rv)

    g.word(code + 0x100, 0x7C4018CE)
    g.word(code + 0x104, 0x48000000 | ((0x598A00 - code - 0x104) & 0x3FFFFFC))
    names = [
        "ledge-jump-" + n + s
        for n in ("up-short", "up-long", "up-right-short", "up-right-long")
        for s in ("", "--mid", "--end")
    ]
    periods, sample, _ = original_channels(g, execute, pkg, names, base=bank_base)
    pages = [pkg.u32(44 + i * 12) for i in range(pkg.u32(16))]
    items = {
        pkg.text(max(x for x in pages if x <= at) + pkg.u32(at - 28)): at
        for at in pkg.items["ANIM"]
    }
    # Player handle, model and twelve one-entry resource tables for 575744 /
    # F3704 / 2D2A60 / 2E95C8, used without replacing the rate primitive.
    g.word(0xF40424, cell)
    g.word(0xF40428, 7)
    g.word(cell, hero)
    g.word(hero + 56, 7)
    g.word(hero + 292, model)
    g.word(0xED0750, len(names))
    for i, n in enumerate(names):
        tab = 0x21D0000 + i * 0x100
        at = items[n]
        bank = pkg.u32(at + 20)
        hierarchy = pkg.u32(pkg.u32(at + 8) + 4)
        if i:
            assert u(model + 172 + 84) == bank and u(model + 172 + 88) == hierarchy
        g.word(model + 172 + 84, bank)
        g.word(model + 172 + 88, hierarchy)
        g.word(0xECEF50 + 12 * i, bank)
        g.word(0xECEF50 + 12 * i + 4, tab)
        g.word(tab + 16, 1)
        g.word(tab + 20, sid(n))
        g.word(tab + 24, tab + 32)
        g.word(tab + 32, bank_base + at - 32)
        execute(0x2E95C8, bank, hierarchy, sid(n))
        assert int(g.cmd("p3"), 16) == bank_base + at - 32
    # Original graph active. The selected children have already been linked
    # below; skip only the runtime resource resolver and event side effects.
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    g.word(0x2E0FF0, 0x4E800020)
    branch, left, right, tmp, out, shim = [0x2240000 + j * 0x1000 for j in range(6)]
    leaf = [0x2250000 + j * 0x1000 for j in range(4)]
    g.write(info, b[word(0x1310 + 40) : word(0x1310 + 40) + 648])
    g.word(node + 244, info)
    g.word(node + 256, inst)
    g.word(node + 120, 0x44)
    g.word(node + 204, 1)
    g.write(node + 208, pack(">6f", *([0.0, 1.0, 1.0] * 2)))
    g.write(node + 32, ident)
    g.write(node + 64, ident)
    layer = 0x2260000
    head = layer + 808
    g.write(head, pack(">II", node, node))
    g.write(node, pack(">II", head, head))
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.write(shim, pack(">II", 0xC0290000, 0x48000000 | ((0x2E4318 - shim - 4) & 0x3FFFFFC)))
    g.write(tmp, pack(">f", 0.016))

    def blend(addr, src, a, z):
        assert word(src - 4) == 0xB249AC72
        g.write(addr - 4, b[src - 4 : src + 20])
        g.word(addr, a)
        g.word(addr + 4, z)
        lam = word(src + 12)
        at = word(lam)
        stat = word(lam + 4)
        assert b[at + 32] == 0
        g.word(addr + 12, addr + 80)
        g.write(addr + 80, pack(">2I", addr + 104, addr + 160))
        g.write(addr + 104, b[at : at + 36])
        g.write(addr + 160, b[stat : stat + 8])

    def update(state):
        # +21D7C/+21DE4: link the three statics to the original two
        # natives and the original module's own +10B8 lerp function.
        lam = word(state + 56)
        at = word(lam)
        assert [word(word(lam + 4) + i * 4) for i in range(3)] == [
            sid(n) for n in ("from-ups", "lerp", "player-lerp-anim-update-rate")
        ]
        assert ex[sid("lerp")] == 0x10B8
        assert u(u(0xDA6CA8)) == 0x2DB580 and u(u(0xDA6CF8)) == 0x2DB638
        g.write(tmp + 0x400, pack(">2I", tmp + 0x410, tmp + 0x550))
        g.write(tmp + 0x410, b[at : at + 244])
        for i, ptr in enumerate([u(0xDA6CA8), tmp + 0x600, u(0xDA6CF8)]):
            k = tmp + 0x410 + 28 + i * 4
            assert u(k) == 0x15070000 + (i << 16) + (i << 8)
            g.word(k, 0x3F070000 + (i << 16) + (i << 8))
            g.word(tmp + 0x550 + 4 * i, ptr)
        assert u(tmp + 0x410 + 112) == 0x150A0200
        g.word(tmp + 0x410 + 112, 0x3F0A0200)
        g.word(tmp + 0x600, tmp + 0x610)
        g.word(tmp + 0x604, tmp + 0x650)
        g.write(tmp + 0x610, b[word(0x10B8) : word(0x10B8) + 44])
        g.word(node + 164, tmp + 0x400)

    # Replay 5A3BA0's mid branch starting at its sampled-state gate.
    # No body transform in this fixture. Both input frames share identity
    # facing here; replay_nd_ledge_corner separately checks turned axes.
    act, controller = 0x2270000, 0x2280000
    g.word(controller + 808, node)
    g.ok("Z0,5a3fc0,4")

    def mid(prediction, destination, t):
        g.write(node + 232, pack(">f", t))
        for addr, point in ((act + 32, prediction), (act + 112, destination)):
            g.write(addr, bytes(16) + ident + pack(">8f", *point, 1, 0, 0, 0, 1))
        for reg, v in ((25, act), (27, controller), (30, u(0xE105B8))):
            g.ok(f"P{reg:x}={v:016x}")
        execute(0x5A3DA8, stop_at=0x5A3FC0)
        sp = 0x2020000
        assert int(g.cmd("p4"), 16) == sp + 528
        frame = unpack(">8f", g.read(sp + 624, 32))
        h = t * (2 - t) if destination[1] > prediction[1] else t * t
        expected = [a + (b - a) * q for a, b, q in zip(prediction, destination, (t, h, t))]
        assert math.dist(frame[:3], expected) < 1e-5, (frame, expected)
        return frame[:3]

    for stop in (0x5A4E2C, 0x5A4F4C):
        g.ok(f"Z0,{stop:x},4")
    rows = []
    for label, (x, y, z), movement in contacts:
        g.write(target, pack(">4f", x, y, z, 1) + ident[16:])
        assert abs(x) < y and z >= -math.hypot(x, y)
        execute(code + 0x100, target)
        assert int(g.cmd("p3"), 16) == 1
        execute(0x52CB1C, hero, target, props, 1)
        groups = []
        vec = []
        for j in range(4):
            ids = unpack(">3I", g.read(props + j * 64, 12))
            group = [g.read(p, 64).split(b"\0")[0].decode() for p in ids]
            assert group == names[3 * j : 3 * j + 3], group
            groups.append(group)
            vec.append(unpack(">3f", g.read(props + j * 64 + 32, 12)))
        mask, reach, direction = unpack(">I2f", g.read(props + 288, 12))
        predicted = unpack(">3f", g.read(props + 256, 12))
        w = [
            (1 - direction) * (1 - reach),
            (1 - direction) * reach,
            direction * (1 - reach),
            direction * reach,
        ]
        assert (
            math.dist(predicted, [sum(c * wi for c, wi in zip(col, w)) for col in zip(*vec)]) < 1e-6
        )
        # 52CB1C takes two acos distances on the normalized XY
        # projection, not atan2 rounded to one sample. Near the
        # vertical axis the PPU's reciprocal estimate matters.
        radius = math.hypot(x, y)
        a = math.acos(y / radius)
        c = math.acos(min(1.0, (abs(x) + y) / radius / math.sqrt(2)))
        assert abs(reach - min(max((radius - 1.0) / 1.5, 0.0), 1.0)) < 1e-6
        assert abs(direction - a / (a + c)) < 0.0005, (direction, a / (a + c))
        assert mask == (0 if x < 0 else 7)
        assert (
            math.dist(vec[0], (0.0, 1.0, 0.0)) < 1e-6 and math.dist(vec[1], (0.0, 2.5, 0.0)) < 1e-6
        )
        side = 1 if mask else -1
        assert (
            math.dist(vec[2], (side * 0.707, 0.707, 0.0)) < 1e-6
            and math.dist(vec[3], (side * 1.785, 1.667, 0.0)) < 1e-6
        )
        g.word(inst + 48, movement)
        for j, group in enumerate(groups):
            for k, name in enumerate(group):
                clip = invoke(ex[sid(name)], info, inst)
                assert clip == sid(name)
                g.word(inst + 240 + j * 12 + k * 4, clip)
                if j == 0:
                    g.word(inst + 208 + k * 4, clip)
                if j == 1 and k == 2 and reach > 0.5:
                    g.word(inst + 216, clip)
                g.word(inst + 220 + k * 4, mask & (1 << k))
        # After the final selector call, execute the actual +232/+236
        # stores and the threshold selecting slot 0 vs slot 1 for end.
        g.write(0x2020000 + 1060, pack(">ff", reach, direction))
        g.ok(f"P1d={inst+208:016x}")
        g.ok(f"P1e={u(0xE105B8):016x}")
        execute(0x5A4E08, clip, stop_at=0x5A4E2C if reach > 0.5 else 0x5A4F4C)
        assert unpack(">ff", g.read(inst + 232, 8)) == (direction, reach)
        result = dict(
            label=label,
            offset=(x, y, z),
            mask=mask,
            reach=reach,
            direction=direction,
            prediction=predicted,
            phases=[],
        )
        for phase, state in enumerate((0x9DE8, 0x9E30, 0x9E78)):
            root = word(state + 16)
            mirror = invoke(word(state + 60), 0, info, inst)
            if phase == 2:
                leaves = [word(root)]
                which = [groups[int(reach > 0.5)][phase]]
                weights = [1.0]
                g.word(node + 124, leaf[0])
                g.word(node + 164, 0)
            else:
                leaves = [word(word(root + a) + b) for a in (0, 4) for b in (0, 4)]
                which = [group[phase] for group in groups]
                weights = w
                blend(branch, root, left, right)
                blend(left, word(root), *leaf[:2])
                blend(right, word(root + 4), *leaf[2:])
                g.word(node + 124, branch)
                update(state)
            selected = [invoke(word(k + 20), 0, info, inst) for k in leaves]
            assert selected == [sid(n) for n in which]
            assert mirror == mask & (1 << phase)
            g.word(node + 192, 0x10000000 | (int(bool(mirror)) << 27))
            for at, src, n in zip(leaf, leaves, which):
                assert word(src - 4) == 0xEF949D7D
                g.write(at - 4, b[src - 4 : src + 24])
                g.word(at, sid(n))
                g.word(at + 8, bank_base + items[n] - 32)
                g.word(at + 20, 0)
            rate = sum(v / periods[n] for v, n in zip(weights, which))
            aps = []
            refs = []
            for t in (0.0, 0.125, 0.5, 0.875, 1.0):
                g.write(node + 232, pack(">f", t))
                raw = [sample(n, 0xEB87513F, t, mirrored=bool(mirror)) for n in which]
                execute(0x2D5C80, node + 0x800, node, out)
                target_ap = unpack(">3f", g.read(out, 12))
                expected = [
                    -sum(c * wi for c, wi in zip(col, weights))
                    for col in zip(*(v[8:11] for v in raw))
                ]
                assert math.dist(target_ap, expected) < 3e-6, (
                    t,
                    target_ap,
                    expected,
                    [unpack(">f", g.read(i + 16, 4))[0] for i in (branch, left, right)],
                    reach,
                    direction,
                )
                aps.append(target_ap)
                if phase == 1:
                    refs.append(mid(predicted, (x, y, z), t))
                if phase != 2 and t < 0.6:
                    execute(0x2E27D0, node)
                    g.ok(f"P9={tmp:016x}")
                    execute(shim, node, 0, 1, 0)
                    next_phase = unpack(">f", g.read(node + 232, 4))[0]
                    assert abs(next_phase - t - rate * 0.016) < 1e-6, (t, next_phase, rate)
            if phase == 1:
                # +6C0EC has no 04 hold. The older mid clock advances
                # even after end has become the head. Feed the same
                # weighted lambda with the predecessor flag on 2E4318.
                for t in (0.90, 0.94, 0.97):
                    g.write(node + 232, pack(">f", t))
                    execute(0x2E27D0, node)
                    g.ok(f"P9={tmp:016x}")
                    execute(shim, node, 0, 0, 0)
                    phase_out = unpack(">f", g.read(node + 232, 4))[0]
                    assert abs(phase_out - min(1.0, t + rate * 0.016)) < 1e-6, (t, rate, phase_out)
            result["phases"].append(dict(names=which, ups=rate, ap=aps, mid_refs=refs))
        rows.append(result)
    for stop in (0x5A3FC0, 0x5A4E2C, 0x5A4F4C):
        g.ok(f"z0,{stop:x},4")
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for n in ("elf", "graph", "proto"):
        parser.add_argument(n, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    contacts = [
        ("host-11676", (0.054721832, 1.5048304, -0.08416557), 14),
        ("host-11941", (0.60758114, 2.0333204, -0.35800362), 14),
        ("host-19510", (0.039857864, 1.6736193, 0.03985691), 14),
        ("host-19725", (0.28373146, 0.9939213, 0.08676243), 14),
        ("up", (0.0, 1.4, 0.0), 11),
        ("left", (-0.2, 1.4, 0.1), 11),
        ("right", (0.2, 1.4, -0.1), 11),
        ("long", (0.0, 2.0, 0.0), 14),
    ]
    player = checked(args.graph, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    proto = load_proto(args.proto)
    print(
        json.dumps(
            run(args.elf, args.qemu, lambda g, u, e: probe(g, u, e, player, proto, contacts)),
            indent=2,
        )
    )
