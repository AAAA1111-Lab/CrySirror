#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""First BCAS20097 train rail handoff, isolated from game boot.

Reads owner-installed script/ANIM/rail records and runs original PPU
request, mixer and synchronous mode-4 receiver. Independently supplied
loading, parent pose, animator node list and broad-candidate controls are
not a stock console frame or a full game. No content is distributed.
"""
import argparse
import json
from hashlib import sha256
import math
import shutil
from struct import pack, unpack, unpack_from
from pathlib import Path
from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels
from replay_nd_message_button import run
from audit_nd_campaign_tasks import sid


def qmul(a, b):
    x, y, z, w = a
    X, Y, Z, W = b
    return (
        w * X + x * W + y * Z - z * Y,
        w * Y - x * Z + y * W + z * X,
        w * Z + x * Y - y * X + z * W,
        w * W - x * X - y * Y - z * Z,
    )


def invq(q):
    return (-q[0], -q[1], -q[2], q[3])


def rot(q, p):
    return qmul(qmul(q, (*p, 0.0)), invq(q))[:3]


def plus(a, b):
    return tuple(x + y for x, y in zip(a, b))


def minus(a, b):
    return tuple(x - y for x, y in zip(a, b))


def mm(a, b):
    return plus(a[0], rot(a[1], b[0])), qmul(a[1], b[1])


def inv(a):
    return rot(invq(a[1]), tuple(-x for x in a[0])), invq(a[1])


def tr(t):
    return pack(">8f", *t[0], 0.0, *t[1])


def root(t):
    return (t[:3], t[4:8])


I = ((0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 1.0))


def items(pkg):
    pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
    return {
        pkg.text(max(x for x in pages if x <= pos) + pkg.u32(pos - 28)): pos
        for pos in pkg.items["ANIM"]
    }


def release_edge(g, u, execute, seconds, fade):
    """Actual 7C19B0/7C0A30/7C35F0 then guarded 66F364 → 6816C0."""
    actor, hp, outer, action, anim, layer, graph, node, req, receiver = (
        0x2310000,
        0x2320000,
        0x2380000,
        0x2381000,
        0x2384000,
        0x2385000,
        0x2383000,
        0x2386000,
        0x2387000,
        0x2388000,
    )
    # Already loaded player/graph and this one real action. Unrelated
    # initial animation dispatch and the external wait callback are
    # isolated; only the stock busy gate and cleanup dispatch are tested.
    g.word(actor + 348, hp)
    g.word(actor + 56, 89)
    g.word(action, 0xD7F188)
    g.word(action + 4, outer + 128)
    g.word(outer + 128, actor)
    g.word(action + 8, 89)
    g.word(action + 12, 0x7339D08C)
    g.word(actor + 292, anim)
    g.word(anim + 152, 1)
    g.word(anim + 8, layer)
    g.word(anim + 164, graph)
    g.word(layer + 4, 2)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, b"\1")
    g.word(layer + 808, node)
    for record in (req, action + 48):
        g.word(record, sid("bottom-rail-break-1-drake"))
        g.word(record + 36, 4)
        g.write(record + 8, pack(">f", 1.0))
        g.write(record + 12, pack(">f", fade))
        g.write(record + 20, pack(">f", fade))
        g.write(record + 176, pack(">f", seconds))
        g.word(record + 168, sid("bottom-rail-break-1-drake"))
    for pc in (0x84A540, 0x7BFB30, 0x527BB8, 0x7BF5D8, 0x7C3468):
        g.word(pc, 0x4E800020)
    g.write(0x66FD00, pack(">II", 0x38600001, 0x4E800020))
    g.write(action + 228, b"\1")
    g.word(action + 240, 0x80000000)
    execute(0x7C19B0, action, req)
    assert int(g.cmd("p3"), 16) & 255
    g.write(action + 228, bytes(1))
    rows = []
    g.ok("Z0,66f364,4")
    for i in (63, 64, 65):
        g.write(node + 232, pack(">f", i * 0.016 / seconds))
        execute(0x7C0A30, action)
        assert int(g.cmd("p3"), 16) == int(i < 65)
        execute(0x7C35F0, action, 0)
        execute(0x7C35F0, action, 1, stop_at=0x66F364 if i == 65 else 0x2000100)
        rows.append(dict(clock=i * 0.016, busy=i < 65, dispatch_mode4=i == 65))
    g.ok("z0,66f364,4")
    g.word(actor, 0xD72488)
    g.word(actor + 6436, receiver)
    g.word(receiver, 0xD7F328)
    g.word(receiver + 172, actor)
    g.word(hp, hp + 8)
    g.word(hp + 20, hp + 64)
    g.word(hp + 64, hp + 80)
    for pc in (hp + 80, 0x708EF0, 0x708F84):
        g.write(pc, pack(">II", 0x38600000, 0x4E800020))
    g.ok("Z0,6816c0,4")
    execute(0x66F364, action, stop_at=0x6816C0)
    assert int(g.cmd("p3"), 16) == receiver
    # Capture the actual FP argument at its receiver before executing
    # that callee's frame setup. The raw f1 read is unavailable on this
    # GDB remote; the stfs only replaces the first instruction in RAM.
    g.ok("z0,6816c0,4")
    original = u(0x6816C0)
    g.word(0x6816C0, 0xD021007C)
    g.ok("Z0,6816c4,4")
    execute(0x66F364, action, stop_at=0x6816C4)
    sp = int(g.cmd("p1"), 16)
    passed = unpack(">f", g.read(sp + 124, 4))[0]
    assert passed == fade
    g.ok("z0,6816c4,4")
    g.word(0x6816C0, original)
    rows[-1]["fade_argument"] = passed
    return rows


def probe(g, u, execute, player, rail, hurt, fg):
    names = ["bottom-rail-break-1-drake", "hurt-wall-pipe-climb", "hurt-wall-pipe-idle"]
    bases = [0x2500000, 0x3500000, 0x3500000]
    splits = ((rail, names[:1], bases[0]), (hurt, names[1:], bases[1]))
    period = {}
    samplers = {}
    pointers = {}
    for p, n, b in splits:
        d, s, _ = original_channels(g, execute, p, n, base=b)
        period.update(d)
        samplers.update((name, s) for name in n)
        pointers.update((name, items(p)[name] + b - 32) for name in n)

    def channels(n, t):
        return [(v[8:11], v[4:8]) for v in (samplers[n](n, s, t) for s in (0x76655CC5, 0xEB87513F))]

    def f(addr):
        return unpack(">f", g.read(addr, 4))[0]

    L, N, O, keys, tmp = [0x2340000 + i * 0x1000 for i in range(5)]
    shim = 0x2008000
    head, free = L + 808, L + 800
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(L + 4, L + 0x800)
    g.write(L + 0x800 + 72, pack(">f", 1.0))
    g.word(L + 12, 0x7339D08C)
    g.write(L + 48, b"\1")
    g.write(L + 160, tr(I))
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, tr(I))
    g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))

    def node(a, n, st, ref, start):
        flags = unpack_from(">I", player, st + 12)[0]
        g.write(a + 16, tr(ref))
        g.write(a + 32, tr(ref))
        g.write(a + 64, tr(I))
        g.write(a + 96, pack(">3I", keys, a + 0x500, 2))
        g.word(a + 120, flags)
        g.word(a + 124, a + 0x700)
        g.word(a + 0x6FC, 0xEF949D7D)
        g.word(a + 0x708, pointers[n])
        g.word(a + 244, tmp + 0x200)
        g.word(a + 256, tmp + 0x300)
        g.write(a + 140, pack(">f", 1.0 / period[n] if period[n] else 0.0))
        g.word(a + 192, 0x10000000)
        g.word(a + 204, 1)
        g.write(a + 208, pack(">7f", 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, start))
        execute(0x2E27D0, a)

    def world(n, st, ref, phase):
        node(N, n, st, ref, phase)
        g.write(head, pack(">II", N, N))
        g.write(N, pack(">II", head, head))
        execute(0x2D6408, L, L, tmp + 512, tmp + 544, 0)
        return root(unpack(">8f", g.read(tmp + 544, 32)))

    ap = 0x1CEB0
    ref = root(unpack(">8f", fg.b[ap : ap + 32]))

    def dual(old, new):
        oldn, olds, oldref, start = old
        newn, news, newref, entry = new
        node(O, oldn, olds, oldref(0), start)
        node(N, newn, news, newref(0), entry)
        g.write(free, pack(">IIII", free, free, N, O))
        g.write(N, pack(">II", O, head))
        g.write(O, pack(">II", head, N))
        g.write(N + 208, pack(">6f", *([0.30, 0.30, 0.0] * 2)))
        g.write(O + 208, pack(">6f", *([0.0, 0.30, 1.0] * 2)))
        rows = []
        for i in range(20):
            oldphase = min(1.0, start + i * 0.016 / period[oldn])
            newphase = min(1.0, entry + i * 0.016 / period[newn]) if period[newn] else 0.0
            for a, phase, fr in [(O, oldphase, oldref(i)), (N, newphase, newref(i))]:
                g.write(a + 32, tr(fr))
                g.write(a + 232, pack(">f", phase))
                g.write(tmp, pack(">f", 0.016 if i else 0.0))
                g.ok(f"P9={tmp:016x}")
                g.write(
                    shim, pack(">II", 0xC0290000, 0x48000000 | ((0x2E2A5C - shim - 4) & 0x3FFFFFC))
                )
                execute(shim, a, 0)
            execute(0x2E5010, L)
            w = f(N + 228)
            pose = f(N + 216)
            assert abs(w - min(1.0, i * 0.016 / 0.30)) < 1e-5 and abs(w - pose) < 1e-6
            assert (u(head + 4) == O) == (i < 19)
            execute(0x2D6408, L, L, tmp + 512, tmp + 544, 0)
            mixed = root(unpack(">8f", g.read(tmp + 544, 32)))
            parts = [
                mm(x, inv(channels(n, t)[1]))
                for n, x, t in [(oldn, oldref(i), oldphase), (newn, newref(i), newphase)]
            ]
            delta = math.dist(
                mixed[0], plus(parts[0][0], tuple(w * v for v in minus(parts[1][0], parts[0][0])))
            )

            assert delta < 2e-5

            def slerp(a, b, t):
                dot = sum(x * y for x, y in zip(a, b))
                if dot < 0:
                    b = tuple(-x for x in b)
                    dot = -dot
                angle = math.acos(min(1.0, dot))
                if angle < 1e-7:
                    return a
                return tuple(
                    (math.sin((1 - t) * angle) * x + math.sin(t * angle) * y) / math.sin(angle)
                    for x, y in zip(a, b)
                )

            q = slerp(parts[0][1], parts[1][1], w)
            angle = 2 * math.acos(
                min(
                    1.0,
                    abs(sum(x * y for x, y in zip(q, mixed[1])))
                    / (math.hypot(*q) * math.hypot(*mixed[1])),
                )
            )
            assert angle < 1e-3, angle
            rows.append(
                dict(
                    tick=i, pose=pose, motion=w, root=mixed, error_m=delta, rotation_error_rad=angle
                )
            )
        return rows

    def acquire(anchor, A):
        from replay_nd_pipe_lease import ROWS

        actor, skill, pool, meta, vertices, mgr, sh = [
            0x2400000,
            0x2410000,
            0x2420000,
            0x2430000,
            0x2440000,
            0x2450000,
            0x2009000,
        ]
        table = u(u(0xE10680) - 32424)
        g.write(table, pack(">Q", 2))
        g.word(table + 8, pool)
        g.word(table + 84, 0)

        def r(n):
            return int(g.cmd(f"p{n:x}"), 16) & 0xFFFFFFFF

        def ret(pc, n):
            g.write(pc, pack(">3I", 0x3C600000 | (n >> 16), 0x60630000 | (n & 65535), 0x4E800020))

        paths = []
        for i, (key, off) in enumerate(ROWS[:2]):
            record = meta + 128 * i
            slot = pool + i * 224
            lat = fg.u32(off + 28)
            g.write(record, fg.b[off : off + 48])
            g.word(record + 28, vertices + 256 * i)
            g.write(vertices + 256 * i, fg.b[lat : lat + 16 * fg.u32(off + 24)])
            g.word(slot, record)
            g.word(slot + 24, record)
            g.write(slot + 16 + 144, tr(A[i]))
            paths.append(slot + 16)
        args = 0x2470000

        def activate(key, on):
            g.word(args, key)
            g.word(args + 4, on)
            execute(0x1661B8, args + 16, 2, args)
            assert u(args + 16) == 1

        g.write(actor + 144 + 16, tr(I))
        g.write(actor + 144 + 48, tr(anchor))
        g.word(actor + 1308, sid("walk-hurt"))
        g.word(actor + 292, mgr)
        g.word(skill, 0xD7F328)
        g.word(skill + 172, actor)
        g.write(skill + 272 + 16, tr(I))
        g.write(skill + 272 + 48, tr(I))
        ret(0x2D3C88, pointers[names[2]])
        # Ignore the diagnostic recorder on the mode4 query. Actual AP sampler,
        # transform, candidate distances, acceptance, and binding still execute.
        g.word(0x68185C, 0x48000000 | ((sh - 0x68185C) & 0x3FFFFFC))
        g.write(
            sh, pack(">3I", 0x380000D0, 0x7FC100CE, 0x48000000 | ((0x681968 - sh - 8) & 0x3FFFFFC))
        )
        activate(ROWS[0][0], 0)
        activate(ROWS[1][0], 1)
        execute(0x397E8, table, ROWS[1][0], 0)
        assert r(3) == paths[1]
        # Provide just the scoped spatial query's result. 3ADE0's broader
        # world cell/candidate emission is not the purpose of this probe.
        def candidate(c):
            if not c:
                ret(0x3ADE0, 0)
            else:
                g.write(
                    0x3ADE0,
                    pack(
                        ">5I",
                        0x3C600000 | (c >> 16),
                        0x60630000 | (c & 65535),
                        0x90680000,
                        0x38600001,
                        0x4E800020,
                    ),
                )

        def atpoint():
            sp = r(1)
            return root(unpack(">8f", g.read(sp + 208, 32)))

        # Cold BSS best-so-far registers are not the action's range limit.
        # Supply one nonrestrictive initial comparison bound; untouched
        # native 2.0m candidate eligibility remains in force.
        g.write(u(u(0xE10680) - 32376), pack(">4f", 4.0, 4.0, 4.0, 4.0))
        # First compare exact real raw AP transform to the controller actor.
        g.ok("Z0,6819dc,4")
        candidate(paths[1])
        execute(0x6816C0, skill, stop_at=0x6819DC)
        requested = atpoint()
        assert math.dist(requested[0], mm(anchor, channels(names[2], 0.0)[1])[0]) < 3e-6
        g.ok("z0,6819dc,4")
        # Observe native returned closest point and the success binding.
        g.word(0x6819E0, 0x48000000 | ((sh + 32 - 0x6819E0) & 0x3FFFFFC))
        g.write(
            sh + 32,
            pack(">3I", 0x380000B0, 0x7C4101CE, 0x48000000 | ((0x6819E4 - sh - 40) & 0x3FFFFFC)),
        )
        g.ok("Z0,6819e4,4")
        execute(0x6816C0, skill, stop_at=0x6819E4)
        projected = unpack(">4f", g.read(r(1) + 176, 16))[:3]
        assert 0.06 < math.dist(requested[0], projected) < 0.08
        g.ok("z0,6819e4,4")
        g.ok("Z0,2978c,4")
        execute(0x6816C0, skill, stop_at=0x2978C)
        assert (u(skill + 236), u(skill + 240)) == (1, meta + 128)
        g.ok("z0,2978c,4")
        # Once already bound, disabling further acquisitions is not a release.
        activate(ROWS[1][0], 0)
        execute(0x397E8, table, ROWS[1][0], 0)
        assert r(3) == 0
        candidate(0)
        execute(0x6816C0, skill)
        assert r(3) == 0 and (u(skill + 236), u(skill + 240)) == (1, meta + 128)
        return projected, requested[0]

    def path_data(at):
        offset, n = fg.u32(at + 28), fg.u32(at + 24)
        return [unpack(">4f", fg.b[offset + 16 * i : offset + 16 + 16 * i])[:3] for i in range(n)]

    def at_distance(pts, d):
        for a, b in zip(pts, pts[1:]):
            length = math.dist(a, b)
            if d <= length:
                return plus(a, tuple(v * d / length for v in minus(b, a)))
            d -= length
        raise AssertionError(d)

    def facing(pts):
        dx, _, dz = minus(pts[1], pts[0])
        ang = math.atan2(dx, dz)
        return (0.0, math.sin(ang * 0.5), 0.0, math.cos(ang * 0.5))

    # Original fixed pose resource and both SPLN records are expressible in
    # level axes. The parent motion increments below are explicit controls.
    car = root(unpack(">8f", fg.b[0x19320:0x19340]))
    locator = mm(car, ref)
    old_path = path_data(0x1E744)
    new_path = path_data(0x1E714)
    old_ap = at_distance(old_path, 5.87)
    old_q = facing(old_path)
    assert abs(period[names[0]] - 20 / 15) < 1e-7
    scripted = world(names[0], 0xBC90, locator, 1.04 / period[names[0]])
    host_align, host_ap = channels(names[0], 0.0)
    difference = []
    for sec in (0.0, 0.016, 0.160, 0.288, 0.304, 1.024, 1.04, 1.056, 1.328, 20 / 15):
        phase = sec / period[names[0]]
        align, _ = channels(names[0], phase)
        host = mm(mm(locator, inv(mm(host_align, host_ap))), align)
        native = world(names[0], 0xBC90, locator, phase)
        err = math.dist(host[0], native[0])
        assert err < 5e-6
        difference.append(err)
    frame_old = lambda i: (plus(old_ap, (0.04 * i, -0.02 * i, 0.03 * i)), old_q)
    frame_script = lambda i: mm(((0.015 * i, 0.001 * i, 0.02 * i), I[1]), locator)
    entering = dual(
        (names[1], 0xA778, frame_old, 0.72 / 1.8), (names[0], 0xBC90, frame_script, 0.0)
    )
    # Shift only the replacement rail's parent by a known rigid control:
    # the real authored actor is near an interior point of segment 1.
    _, idle_ap = channels(names[2], 0.0)
    target = mm(scripted, idle_ap)[0]
    receiver_delta = minus(
        minus(target, (0.062, 0.0, -0.035)),
        at_distance(
            new_path,
            math.dist(new_path[0], new_path[1]) + 0.45 * math.dist(new_path[1], new_path[2]),
        ),
    )
    picked, requested = acquire(scripted, (I, (receiver_delta, I[1])))
    frame_new = lambda i: (plus(picked, (0.02 * i, 0.012 * i, 0.0)), facing(new_path))
    leaving = dual(
        (names[0], 0xBC90, frame_script, 1.04 / period[names[0]]),
        (names[2], 0xA6E8, frame_new, 0.0),
    )
    return dict(
        clip_duration=period[names[0]],
        raw_host_error_m=max(difference),
        old_id="f850ab99",
        new_id="a4bd48ba",
        locator=locator,
        actor=scripted,
        requested_grip=requested,
        selected_grip=picked,
        receiver_delta=receiver_delta,
        new_facing=facing(new_path),
        old_authored_grip=old_ap,
        old_facing=old_q,
        entering=entering,
        leaving=leaving,
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for f in ("elf", "player", "climb", "hurt", "foreground", "script"):
        p.add_argument(f, type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    a = p.parse_args()
    assert a.qemu
    hashes = [
        ("player", "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"),
        ("climb", "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79"),
        ("hurt", "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d"),
        ("foreground", "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc"),
        ("script", "8cc46d4f264862218930028b848135c52e8976c0f4a02ef96169f9c6deaa7c67"),
    ]
    for path, h in hashes:
        assert sha256(getattr(a, path).read_bytes()).hexdigest() == h, path
    script = a.script.read_bytes()
    assert unpack_from(">2I", script, 0x31928) == (sid("spline-activate"), 0xF850AB99)
    assert unpack_from(">2I", script, 0x31954) == (sid("spline-activate"), 0xA4BD48BA)
    assert unpack_from(">5I", script, 0x319A4) == (
        sid("animate"),
        sid("rail-bend-dummy-1"),
        sid("rail-break-parent"),
        0x072AF1AC,
        0x3EB15A63,
    )
    assert unpack_from(">6I", script, 0x31A30) == (
        sid("wait-animate"),
        sid("player"),
        sid("bottom-rail-break-1-drake"),
        0x072AF1AC,
        0x3EB15A63,
        0x3E99999A,
    )
    assert unpack_from(">I", script, 0x319F8)[0] == 0x0C0A0400
    result = run(
        a.elf,
        a.qemu,
        lambda g, u, e: probe(
            g, u, e, a.player.read_bytes(), PAK(a.climb), PAK(a.hurt), PAK(a.foreground)
        ),
    )
    result["request_order"] = run(
        a.elf,
        a.qemu,
        lambda g, u, e: release_edge(
            g, u, e, result["clip_duration"], unpack_from(">f", script, 0x31A44)[0]
        ),
    )
    print(json.dumps(result, indent=2))
