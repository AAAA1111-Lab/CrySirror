#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Outside hanging and supported corners: isolate the BCAS20097 anchor and motion consumers.

Not a console capture. Supply a resolved straight rail, flags, phase and current
grip; collision admissibility and live edge selection are outside this test.
The original ELF computes the rail point, request, frame and channel targets.
No ELF or animation data is distributed.

With --trace ND_TRACE_GRIP.log --ticks 7453 7536 8140 8223, also pass the
supplied world normals to 378E70 under both values of setting 08FF6854.
The demonstration uses the p1 end. 5405F4 is also tested with both support
flags, including false → 5A02B4 / 52B1FC, the three DC clip + mirror leaves
and 5A3BA0 mid reference. These tests supply the foot-sweep result.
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


def support_rows(trace, ticks):
    if not ticks:
        return []

    def vec(key, line):
        src = line.split(key + "=Vec3(", 1)[1].split(")", 1)[0]
        return tuple(map(float, src.split(",")))

    rows = {}
    with trace.open() as stream:
        for line in stream:
            if not line.startswith("nd-grip tick="):
                continue
            tick = int(line.split()[1][5:])
            if tick not in ticks:
                continue
            flags = int(line.split("flags=")[1].split()[0], 16)
            rows[tick] = (flags, *[vec(k, line) for k in ("p0", "p1", "n0", "n1")])
            if len(rows) == len(ticks):
                break
    return [(tick, *rows[tick]) for tick in ticks]


def expected_axis(top, normal, correct):
    # 378CBC: flatten N1 in world space. 378E70: only tilt toward
    # the top-plane tangent on a negative top/front dot and flags.
    flat = (normal[0], 0.0, normal[2])

    def norm(v):
        return tuple(x / math.hypot(*v) for x in v)

    direction = norm(flat)
    d = sum(x * y for x, y in zip(direction, top))
    if correct and d < 0.0:
        direction = norm([x - y * d for x, y in zip(direction, top)])
    if direction[1] > 0.99:
        return (0.0, 0.0, 1.0)
    return tuple(-x for x in direction)


def frames(g, u, execute, b, rows):
    """5A6D90 rail projection; 5405F4 request; 539590's active-frame path."""

    def word(k):
        return unpack_from(">I", b, k)[0]

    def put(r, x):
        g.ok(f"P{r:x}={x:016x}")

    def fetch(at, n=8):
        return unpack(">" + str(n) + "f", g.read(at, 4 * n))

    def tr(*args):
        return pack(">8f", *args)

    def emit(addr, *code):
        g.write(addr, pack(f">{len(code)}I", *code))

    def close(a, b):
        assert math.dist(a, b) < 2e-5, (a, b)

    sp, entry, base = 0x2020000, 0x2008000, 0x2450000
    query, result, local, delta, out = (base + x for x in (0x100, 0x200, 0x500, 0x600, 0x800))
    edge, st, layer, node, custom = (base + x * 4096 for x in range(1, 6))
    ident = tr(0, 0, 0, 0, 0, 0, 0, 1)
    toc = u(0xE17D38 - 30592)
    assert u(toc - 32768) == 0xF40700
    g.write(0xF40700, bytes(16) + ident * 2)
    g.write(0xF504DC, b"\1")
    # Load the original distance into f26, as at 5A5E38, then run from
    # the branch after neighbor selection. Spill the return vector at r9.
    emit(entry, u(0x5A5E38), 0x48000000 | ((0x5A6D90 - entry - 4) & 0x3FFFFFC))
    emit(entry + 16, 0x7C4049CE, 0x60000000)
    stops = (0x5A6EB8, entry + 20, 0x539A14, 0x539B48)
    for pc in stops:
        g.ok(f"Z0,{pc:x},4")
    g.write(edge, pack(">12f", 1, 2, 3, -1, 2, 3, 0, 1, 0, 0, 0, -1))
    g.write(edge + 60, pack(">H", 5))
    for hanging in [0, 1]:
        g.write(0xF504FC, bytes([hanging]))
        for forward in [0, 1]:
            g.write(sp + 192, pack(">III", edge, 0, 0))
            g.word(sp + 3392, forward)
            put(16, sp + 192)
            put(30, toc)
            execute(entry, stop_at=0x5A6EB8)
            put(9, out)
            put(64, entry + 16)
            g.cmd("c")
            assert int(g.cmd("p40"), 16) == entry + 20 and u(sp + 492) == edge
            close(fetch(out, 3), ((1 if forward else -1) * (0.7 if hanging else 0.5), 2, 3))

    # 671DD8 registers 08FF6854 at F503FC+E0 with initial byte 1.
    # Exercise both values. A supplied rail is NOT proof that retail
    # would use this rail, especially one shorter than the inset.
    axes = []
    for tick, flags, p0, p1, n0, n1 in rows:
        g.write(edge, pack(">12f", *p0, *p1, *n0, *n1))
        g.write(edge + 60, pack(">H", flags))
        for enabled in [0, 1]:
            g.write(0xF504DC, bytes([enabled]))
            g.write(0xF504FC, b"\1")
            g.write(sp + 192, pack(">III", edge, 0, 0))
            g.word(sp + 3392, 0)
            put(16, sp + 192)
            put(30, toc)
            execute(entry, stop_at=0x5A6EB8)
            point = fetch(sp + 1648, 3)
            x, y, z, w = rotation = fetch(sp + 1664, 4)
            forward = (2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y))
            close(forward, expected_axis(n0, n1, enabled and flags & 0x2000))
            length = math.dist(p0, p1)
            close(point, [a + 0.3 * (b_ - a) / length for a, b_ in zip(p1, p0)])
            axes.append(
                dict(
                    tick=tick,
                    setting=enabled,
                    flags=hex(flags),
                    length=length,
                    point=point,
                    rotation=rotation,
                    forward=forward,
                )
            )
    g.write(edge, pack(">12f", 1, 2, 3, -1, 2, 3, 0, 1, 0, 0, 0, -1))
    g.write(edge + 60, pack(">H", 5))

    # 527EB8 supplies the linked current state's custom object. Use the
    # actual bytes at anim-player state+64. Bypass unrelated event emission.
    emit(0x527EB8, 0x3C600245, 0x38635000, 0x4E800020)
    emit(0x53603C, 0x4E800020)
    g.word(layer + 808, node)
    g.word(query, edge)
    records = []
    for state, left, direction, request in (
        (0x17900, 1, 1, 0x4A901F95),
        (0x17870, 0, -1, 0x355F7872),
    ):
        g.write(base, bytes(16) + ident * 2)
        for hanging in (0, 1):
            for inside in (0, 1):
                g.word(result, 0)
                execute(0x5405F4, base, query, left, hanging, inside, result)
                success = int(g.cmd("p3"), 16) & 255
                ref = u(result)
                if not (inside or hanging):
                    assert not success and not ref
                else:
                    expected = (
                        (0x021D142B if left else 0x7DD273CC)
                        if inside
                        else (0x4A901F95 if left else 0x355F7872)
                    )
                    assert success and ref and u(ref + 84) == expected
        execute(0x5405F4, base, query, left, 1, 0, result)
        req = u(result)
        assert u(req + 84) == request and u(req + 88) == 2
        g.word(st + 32, req)
        execute(0x58CCB8, st + 304)
        execute(0x29B6C, local, st + 304)
        execute(0x535F88, delta, req, local)
        execute(0x292F4, st + 224, result + 16)
        execute(0x29940, st + 224, delta)
        close(fetch(delta, 3), (0.3 * direction, 0, 0.3))
        close(fetch(delta + 16, 4), (0, -direction * 2**-0.5, 0, 2**-0.5))
        # A non-ideal receiving pose distinguishes direct rotation lerp
        # from 539E54's heading correction. Both sides are measured.
        g.write(st + 48, bytes(16) + ident + tr(direction * 0.4, 0.1, 0.6, 0, 0, 0, 0, 1))
        g.write(st + 417, b"\1")
        key = word(state + 4)
        g.word(st + 400, key)
        custom_at = word(state + 64)
        assert word(custom_at + 276) == word(custom_at + 280) == 0x909302B6
        g.write(custom, b[custom_at : custom_at + 284])
        g.word(st + 408, 0xBF800000)
        for phase in [0.0, 0.5, 0.7, 0.75, 0.85, 0.95, 1.0]:
            g.word(node + 112, key)
            g.write(node + 232, pack(">f", phase))
            for reg, val in [(22, layer), (25, st), (30, u(0xE10588)), (31, st)]:
                put(reg, val)
            execute(0x5398B0, stop_at=0x539A14)
            holder = int(g.cmd("p4"), 16)
            execute(0x29B6C, out, holder)
            close(fetch(st + 408, 1), (0.7,))
            t = max(0.0, min(1.0, (phase - 0.7) / 0.3))
            t = t * t * (3.0 - 2.0 * t)
            pos = (direction * (0.3 + 0.1 * t), 0.1 * t, 0.3 + 0.3 * t)
            yaw = -direction * math.pi / 2 + math.atan2(pos[0], pos[2]) - direction * math.pi / 4
            close(fetch(out, 3), pos)
            close(fetch(out + 16, 4), (0, math.sin(yaw / 2), 0, math.cos(yaw / 2)))
            records.append(
                dict(state=hex(key), phase=phase, point=fetch(out, 3), rotation=fetch(out + 16, 4))
            )
        g.word(node + 112, word(state + 0x48 + 4))
        for reg, val in [(22, layer), (25, st), (30, u(0xE10588)), (31, st)]:
            put(reg, val)
        execute(0x5398B0, stop_at=0x539B48)
        assert int(g.cmd("p4"), 16) == st + 48
    for pc in stops:
        g.ok(f"z0,{pc:x},4")
    return records, axes


def probe(g, u, execute, b, proto):
    def word(at):
        return unpack_from(">I", b, at)[0]

    names = (
        "ledge-hang-corner-out-90-begin",
        "ledge-hang-corner-out-90^idle",
        "ledge-hang-idle-base-legs",
    )
    base = 0x2500000
    pages = [proto.u32(44 + i * 12) for i in range(proto.u32(16))]
    items = {
        proto.text(max(x for x in pages if x <= at) + proto.u32(at - 28)): base + at - 32
        for at in proto.items["ANIM"]
    }
    periods, sample, _ = original_channels(g, execute, proto, names, base=base)
    results = []
    info, node, branch, a, z, out = (0x2200000 + i * 0x1000 for i in range(6))
    # Seed the real default player info consumed by each state's original
    # blend lambda, after clip resolution and before final animation IK.
    start = word(0x1310 + 40)
    assert start == 0x6FF8 and word(start + 24) == 1
    g.write(info, b[start : start + 648])
    g.word(node + 124, branch)
    g.word(node + 244, info)
    # Skip the graph/database resolver only. The children are already
    # linked to the selected leaves; angles, injuries and helper state
    # are not inferred here. 2E01E8 still evaluates the real lambda.
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    layer = 0x2341000
    keys, deltas, tmp = 0x2345000, 0x2346000, 0x2292000
    head = layer + 808
    identity = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.0))
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, identity)
    g.write(head, pack(">II", node, node))
    g.write(node, pack(">II", head, head))
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(node + 96, pack(">3I", keys, deltas, 2))
    g.word(node + 204, 1)
    g.write(node + 208, pack(">6f", *([0.0, 1.0, 1.0] * 2)))
    g.write(node + 64, identity)
    g.write(tmp + 512, identity)
    g.write(node + 32, pack(">8f", 2.0, 3.0, 5.0, 0.0, 0.0, 2**-0.5, 0.0, 2**-0.5))

    for state in (0x17870, 0x178B8, 0x17900, 0x17948):
        pair = (names[(state - 0x17870) // 72 % 2], names[2])
        root, mirror = word(state + 16), state >= 0x17900
        assert word(state + 12) == 0x46 and word(root - 4) == 0xB249AC72
        g.write(branch - 4, b[root - 4 : root + 20])
        g.word(branch, a)
        g.word(branch + 4, z)
        lam = word(root + 12)
        code, constants = word(lam), word(lam + 4)
        assert b[code + 20] == 0
        g.word(branch + 12, branch + 80)
        g.write(branch + 80, pack(">2I", branch + 104, branch + 160))
        g.write(branch + 104, b[code : code + 24])
        g.write(branch + 160, b[constants : constants + 8])
        for addr, name in zip((a, z), pair):
            src = word(root + (4 if addr == z else 0))
            assert word(src) == sid(name)
            assert word(src + 12) == 0
            g.write(addr - 4, b[src - 4 : src + 20])
            g.word(addr + 8, items[name])
        g.word(node + 192, 0x10000000 | (int(mirror) << 27))
        g.word(node + 120, word(state + 12))
        g.write(node + 140, pack(">f", 1.0 / periods[pair[0]]))

        for phase in (0.0, 0.25, 0.5, 0.75, 1.0):
            g.write(node + 232, pack(">f", phase))
            ap = sample(pair[0], 0xEB87513F, phase, mirrored=mirror)
            g.write(out, bytes(32))
            execute(0x2D5C80, node + 0x800, node, out)
            target = unpack(">8f", g.read(out, 32))
            execute(0x2E27D0, node)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            full = unpack(">8f", g.read(tmp + 544, 32))
            # The sampled local AP should compose back onto the supplied
            # action reference. Actual holder yaw +90°, t=(2,3,5).
            g.write(tmp + 1024, pack(">8f", *ap[8:11], 0.0, *ap[4:8]))

            def compose(at):
                execute(0x1CF54, tmp + 1152, at, tmp + 1024)
                return unpack(">8f", g.read(tmp + 1152, 32))

            rel = compose(out)
            world = compose(tmp + 544)

            def error(tr, pt, q):
                return max(
                    math.dist(tr[:3], pt),
                    min(math.dist(tr[4:], q), math.dist(tr[4:], [-x for x in q])),
                )

            e1 = error(rel, (0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 1.0))
            e2 = error(world, (2.0, 3.0, 5.0), (0.0, 2**-0.5, 0.0, 2**-0.5))
            assert max(e1, e2) < 1e-4, (hex(state), phase, rel, world, e1, e2)
            results.append(
                dict(
                    state=hex(state),
                    clip=pair[0],
                    mirrored=mirror,
                    phase=phase,
                    zero_frame=target[:3],
                    offset_frame=full[:3],
                    error=max(e1, e2),
                )
            )
    return results


def interrupted_settle(g, u, execute, player, proto):
    """Owner-supplied AP entries; controlled support and initial phase.
    Resolve each selected tree leaf first. Only 2E06E0 (database lookup)
    is bypassed. Hold supplied phases fixed and move a single AP by one
    unit to discriminate retaining versus rewriting older references.
    Use actual weight clocks, clip channels and AP composition routines.
    """
    names = ("ledge-hang-corner-out-90^idle", "ledge-hang-idle-base", "ledge-hang-strafe-r-short")
    base = 0x2500000
    periods, sample, _ = original_channels(g, execute, proto, names, base=base)
    pages = [proto.u32(44 + i * 12) for i in range(proto.u32(16))]
    refs = {
        proto.text(max(x for x in pages if x <= at) + proto.u32(at - 28)): base + at - 32
        for at in proto.items["ANIM"]
    }
    layer, old, idle, step = (0x2340000 + 0x1000 * i for i in range(4))
    info, keys, tmp, code = 0x2210000, 0x2345000, 0x2292000, 0x2008000
    head, free = layer + 808, layer + 800
    ident = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)

    def word(a):
        return unpack_from(">I", player, a)[0]

    def get(a):
        return unpack(">f", g.read(a, 4))[0]

    def pos(a):
        return unpack(">3f", g.read(a, 12))

    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.0))
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(free, pack(">4I", free, free, step, old))
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, ident)
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    start = word(0x1310 + 40)
    g.write(info, player[start : start + 648])
    # +C1C98 is automatic, +6865C follows on the next tick.
    assert word(0xC1C98 + 4) == 0x200 and word(0x6865C + 4) == 0x80
    assert word(0xC1C98 + 12) == word(0x9890 + 4) and word(0x6865C + 12) == word(0x99B0 + 4)
    for j, (node, prev, nxt, state, ease, phase, requested, tx) in enumerate(
        (
            (old, idle, head, 0x17948, 1, 1.0, 0, 1.0),
            (idle, step, old, 0x9890, 4, unpack_from(">f", player, 0xC1C98 + 32)[0], 0xC1C98, 1.0),
            (step, head, idle, 0x99B0, 2, 0.25, 0x6865C, 2.0),
        )
    ):
        name = names[j]
        fade = unpack_from(">f", player, requested + 24)[0] if requested else 1.0
        leaf = node + 0x400
        src = player.index(pack(">2I", 0xEF949D7D, sid(name))) + 4
        assert not word(src + 12)
        g.write(leaf - 4, player[src - 4 : src + 20])
        g.word(leaf + 8, refs[name])
        g.write(node, pack(">II", nxt, prev))
        g.word(node + 120, word(state + 12))
        g.word(node + 124, leaf)
        g.write(node + 140, pack(">f", 1.0 / periods[name]))
        g.word(node + 192, 0x10000000 | (int(node != idle) << 27))
        g.word(node + 204, ease)
        g.word(node + 244, info)
        clock = [0.0 if node == old else fade, fade, float(node == old)]
        g.write(node + 208, pack(">7f", *clock, *clock, phase))
        g.write(node + 32, pack(">8f", tx, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0))
        g.write(node + 64, ident)
        g.write(node + 96, pack(">3I", keys, 0x2346000 + j * 0x400, 2))
        execute(0x2E27D0, node)
    # Distinct incoming AP makes it possible to tell which node moved.
    def vec_of(node):
        execute(0x2D5C80, node + 0x800, node, tmp + 192)
        return tuple(x + y for x, y in zip(pos(tmp + 192), pos(node + 32)))

    a, b, c = [vec_of(n) for n in (old, idle, step)]
    assert math.dist(a, (0.95706117, -2.18645215, -0.64399552)) < 1e-5, a
    g.write(tmp, pack(">f", 0.016))
    g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC)))
    rows = []
    for i in range(1, 14):
        hold = 0
        for n in (step, idle, old):
            g.ok(f"P9={tmp:016x}")
            execute(code, n, 0, hold, 0)
            hold = int(g.cmd("p3"), 16)
        t = min(i * 0.016 / 0.2, 1.0)
        s = 1.0 - i * 0.016 / 0.4
        w = s**3 * (2.5 - 1.5 * s * s)
        outer = t * t * (3.0 - 2.0 * t)
        assert abs(get(idle + 228) - (1.0 - w)) < 1e-5 and abs(get(step + 228) - outer) < 1e-5
        execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
        actual = pos(tmp + 544)
        expected = tuple(
            (x * w + y * (1 - w)) * (1 - outer) + z * outer for x, y, z in zip(a, b, c)
        )
        assert math.dist(actual, expected) < 1e-5, (i, expected, actual, (a, b, c))
        if i in (1, 5, 10, 13):
            rows.append(
                dict(
                    tick=i,
                    corner_weight=w * (1 - outer),
                    action=actual,
                    err=math.dist(actual, expected),
                )
            )
    return rows


def supported_corners(g, u, execute, b):
    """Ordinary outside, both supports, after neighbor and 58DBC0.
    Supply frames and movement selectors. No rail search or character physics.
    """

    def put(reg, value):
        g.ok(f"P{reg:x}={value:016x}")

    def word(off):
        return unpack_from(">I", b, off)[0]

    sp = 0x2020000
    hero, target, props, act, ctrl, node, info, inst, argv, rv, fn, code, cs = (
        0x2450000 + j * 0x10000 for j in range(13)
    )
    assert u(u(0xD72488 + 0x1A0)) == 0x52B1FC and u(u(0xD74738 + 0x9C)) == 0x596D50
    ident = pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1)
    g.word(hero, 0xD72488)
    g.write(0xF40700, bytes(16) + ident * 2)
    table = word(16)
    exports = dict(
        (word(i), word(i + 4)) for i in range(table + 8, table + 8 + 8 * word(table + 4), 8)
    )

    def invoke(addr, *params):
        g.write(code, b[word(addr) : word(addr) + 112])
        g.write(cs, b[word(addr + 4) : word(addr + 4) + 24])
        g.write(fn, pack(">2I", code, cs))
        g.write(argv, pack(">" + str(len(params)) + "I", *params))
        execute(0x158288, rv, fn, len(params), argv)
        return u(rv)

    g.ok("Z0,5a02e4,4")
    selections = []
    for left, side in [(1, 1), (0, -1)]:
        g.write(sp + 4348, bytes([left]))
        put(14, 0)
        execute(0x5A02B4, stop_at=0x5A02E4)
        mask = int(g.cmd("p1f"), 16)
        assert mask == (8 if left else 16)
        g.write(target, pack(">4f", 0.5 * side, 0, 0.5, 1) + ident[16:])
        execute(0x52B1FC, hero, target, props, mask)
        ids = unpack(">5I", g.read(props, 20))
        names = [g.read(p, 64).split(b"\0")[0].decode() for p in ids[:3]]
        assert names == [
            "ledge-grab-handheld^corner-90-out" + part for part in ("", "--mid", "--end")
        ]
        assert ids[3:] == (7 if left else 0, mask)
        prediction = unpack(">8f", g.read(props + 32, 32))
        assert math.dist(prediction[:3], [0.5 * side, 0, 0.5]) < 1e-5
        assert math.dist(prediction[4:], [0, -side * math.sqrt(0.5), 0, math.sqrt(0.5)]) < 1e-5
        leaves = []
        for movement in [0, 11, 14]:
            g.word(inst + 48, movement)
            for i, name in enumerate(names):
                # 5A524C -> 58D5F4 calls 158288 with (info, instance).
                # Use already resolved entries. The actual clip and mirror
                # lambdas are on the selected state's tree and state+60.
                value = invoke(exports[sid(name)], info, inst)
                g.word(inst + 208 + i * 4, value)
                g.word(inst + 220 + i * 4, ids[3] & (1 << i))
                state = 0x9EC0 + 72 * i
                assert word(state + 4) == sid(
                    ("ledge-corner-begin", "ledge-corner-mid", "ledge-corner-end")[i]
                )
                clip = invoke(word(word(state + 16) + 20), 0, info, inst)
                mirror = invoke(word(state + 60), 0, info, inst)
                assert (
                    clip == sid(name + ("-hurt" if movement in (11, 14) else ""))
                    and mirror == left << i
                )
                leaves.append(dict(movement=movement, clip=hex(clip), mirror=mirror))
        selections.append(
            dict(left=left, mask=mask, names=names, prediction=prediction, leaves=leaves)
        )

    # 5A3BA0: enter after the state check, stop at the actual reference
    # write. No parents on either input for this isolated interpolation.
    g.word(ctrl + 808, node)
    g.ok("Z0,5a3fc0,4")
    frames = []
    for height in (2, -2):
        for t in (0.0, 0.125, 0.25, 0.5, 0.75, 0.875, 1.0):
            g.write(node + 232, pack(">f", t))
            g.write(act + 32, bytes(16) + ident * 2)
            g.write(
                act + 112,
                bytes(16)
                + ident
                + pack(">8f", 1, height, 3, 1, 0, math.sqrt(0.5), 0, math.sqrt(0.5)),
            )
            put(25, act)
            put(27, ctrl)
            put(30, u(0xE105B8))
            execute(0x5A3DA8, stop_at=0x5A3FC0)
            assert int(g.cmd("p4"), 16) == sp + 528
            pose = unpack(">8f", g.read(sp + 624, 32))
            progress = 1 - (1 - t) ** 2 if height > 0 else t * t
            assert math.dist(pose[:3], (t, height * progress, 3 * t)) < 1e-5
            assert (
                math.dist(pose[4:], (0, math.sin(math.pi * t / 4), 0, math.cos(math.pi * t / 4)))
                < 1e-5
            )
            frames.append(dict(height=height, phase=t, pose=pose))
    return dict(resolved=selections, mid_reference=frames)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for param in ("elf", "player", "proto"):
        parser.add_argument(param, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument("--trace", type=Path)
    parser.add_argument("--ticks", type=int, nargs="+")
    args = parser.parse_args()
    if bool(args.trace) != bool(args.ticks):
        parser.error("--trace and --ticks must be supplied together")
    rows = support_rows(args.trace, args.ticks)
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    player = checked(
        args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"
    )
    checked(args.proto, "d3cbb55449bbd9a6557139bb853f386c2de33e6b65379392321634903578acfe")
    supported = run(args.elf, args.qemu, lambda g, u, e: supported_corners(g, u, e, player))
    data = run(args.elf, args.qemu, lambda g, u, e: probe(g, u, e, player, PAK(args.proto)))
    refs, axes = run(args.elf, args.qemu, lambda g, u, e: frames(g, u, e, player, rows))
    handoff = run(
        args.elf, args.qemu, lambda g, u, e: interrupted_settle(g, u, e, player, PAK(args.proto))
    )
    print(
        json.dumps(
            dict(
                receiver=refs,
                pose=data,
                axes=axes,
                interrupted_settle=handoff,
                supported_corners=supported,
            ),
            indent=2,
        )
    )
