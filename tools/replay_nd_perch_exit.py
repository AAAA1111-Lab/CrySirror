#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: separate Perch's point query from the Cross admission.
Runs original skill update with supplied Perch, ground contact, stick/lens
and query outcomes. Captures animation requests and outgoing dispatch,
not a PS3 playthrough or a claim about the result of any collision query.
"""
from pathlib import Path
from struct import pack, unpack
import argparse, json, math, shutil

from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked
from replay_nd_npc_ground_adjust import sid


def fixture(g, u, execute, auxiliary=False):
    actor, clock, game, code, buf = 0x2300000, 0x2310000, 0x2320000, 0x2008000, 0x2330000
    owner, perch, jump, posture, ctl, layer, node = [0x2340000 + i * 0x1000 for i in range(7)]

    def floats(address, *values):
        g.write(address, pack(f">{len(values)}f", *values))

    def read(address, n):
        return unpack(f">{n}f", g.read(address, n * 4))

    def emit(address, *insns):
        g.write(address, pack(f">{len(insns)}I", *insns))

    def opd(offset, pc):
        emit(buf + offset, pc, 0xE17D38)
        return buf + offset

    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    floats(clock + 20, 0.016)
    toc = u(0xE0FEF8)
    pad = u(toc - 32768) + 2196
    lens = u(toc - 32724)
    g.write(u(toc - 32656), bytes(1))
    g.write(0xF503FC + 229, bytes(1))
    buttons = u(u(0xE1065C) - 32512) + 0x928
    assert pad == buttons - 0x94 and lens == 0xEDF300
    identity = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    floats(lens, *identity)
    floats(actor + 160, *identity, *identity)
    # 57D1E4/1F4 -> 663554 -> 663480; 5287D4/7E4 -> 6EF528.
    pv = u(u(0xE1065C) - 32464)
    jv = u(u(0xE106D8) - 32584)
    assert [u(u(pv + k)) for k in [0x10, 0x20, 0x24, 0x28]] == [
        0x6629C4,
        0x662AD0,
        0x6620EC,
        0x662260,
    ]
    assert [u(u(jv + k)) for k in [0x10, 0x5C, 0x90]] == [0x6F2EFC, 0x6EEBE8, 0x6F2934]
    g.word(owner, 0xD7EDE8)
    g.word(owner + 4, actor)
    g.word(actor + 6668, perch)
    g.word(perch, pv)
    g.word(perch + 172, actor)
    g.word(actor + 6432, jump)
    g.word(jump, jv)
    g.word(jump + 172, actor)
    g.word(actor + 6428, posture)
    g.word(posture, buf + 0x400)
    g.word(actor, buf + 0x800)
    g.word(actor + 292, ctl)
    g.word(ctl + 8, layer)
    g.word(ctl + 152, 1)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.word(layer + 808, node)
    # Mark callbacks in scratch. No geometry, camera ownership changes,
    # external posture controllers, debug geometry, or anim jobs.
    def mark(pc, offset, result=0):
        emit(
            pc,
            0x3D800233,
            0x39600001,
            0x916C0000 | offset,
            0x398C0040 + offset * 4,
            0x7C4061CE,
            0x38600000 | result,
            0x4E800020,
        )

    for pc in (0x3566F8, 0x91A330, 0x51E430):
        emit(pc, 0x4E800020)
    g.word(u(u(0xE1065C) - 32532), buf + 0x600)
    g.word(buf + 0x600, buf + 0x620)
    g.word(buf + 0x628, opd(0x200, code))
    emit(code, 0x4E800020)
    emit(0x6626D8, 0x3D800233, 0x908C0000, 0x4E800020)
    info = buf + 0x2200
    if auxiliary:
        g.word(ctl + 164, info)
    else:
        mark(0x6629C4, 4)
    edge = buf + 0x1000
    g.word(edge, 0xD813B8)
    floats(edge + 48, *identity, 1.0, 2.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0)
    # Intercept just the global geometry exchange at 6EF5A8.
    # Both callers get the same supplied ledge. The actual +3C/+0C
    # pointability / locator lookup and 6F2A78 admission still run.
    emit(0x6EF5A8, 0x3D800233, 0x398C0080, 0x7C4061CE, 0x4E800020)
    g.ok("Z0,6ef5a8,4")
    emit(0xD7410, 0x4E800020)
    emit(0x576AE0, 0x38600000, 0x4E800020)
    for index, slot in enumerate((0x1AC, 0x1F8, 0x220)):
        pc = code + 0x100 + 32 * index
        g.word(buf + 0x800 + slot, opd(0x210 + 8 * index, pc))
        mark(pc, 8 + 4 * index)
    for k in (0x10, 0x1C):
        g.word(buf + 0x400 + k, opd(0x240, code))
    assert u(u(0xD813B8 + 16)) == 0x6D46F0
    mark(0x6D46F0, 20)
    g.word(actor + 6408, posture)
    g.word(buf + 0x400 + 0xB4, opd(0x240, code))

    def sample(index, state, x, y, point, mask, supported):
        g.write(buf, bytes(176))
        g.write(actor + 768, bytes([supported]))
        g.word(actor + 7044, 0)
        g.word(jump + 184, 0)
        g.word(node + 112, sid(state))
        g.word(clock + 12, 1000 + index * 16)
        g.word(buttons, mask)
        floats(pad + 72, x, -y, 0, 0)
        calls = {}
        try:
            execute(u(u(0xD7EDE8 + 12)), owner)
        except RuntimeError:
            while int(g.cmd("p40"), 16) == 0x6EF5A8:
                source = int(g.cmd("p43"), 16)
                assert source in (0x6F2994, 0x6F2B1C)
                ptr = int(g.cmd("p3"), 16)
                assert u(ptr + 16) == jump
                g.word(ptr + 20, edge if point else 0)
                g.ok("z0,6ef5a8,4")
                g.ok(f"Z0,{source:x},4")
                g.cmd("c")
                assert int(g.cmd("p40"), 16) == source
                calls[source] = read(buf + 128, 3)
                g.ok(f"z0,{source:x},4")
                g.ok("Z0,6ef5a8,4")
                g.cmd("c")
            assert int(g.cmd("p40"), 16) == 0x2000100, (
                state,
                x,
                y,
                point,
                mask,
                supported,
                calls,
                [hex(int(g.cmd(k), 16)) for k in ("p40", "p43", "p3", "p4", "p5")],
            )
        return calls

    out = []
    if auxiliary:
        # Entry 664378..6643B4: direction and both velocities zero,
        # side at .5. The supported, no-Cross path keeps executing
        # 6629C4 -> 662808, even after the target disappears.
        def damp(c, v, t, w):
            x = 0.016 * w
            d = 1 / (1 + x + 0.48 * x * x + 0.235 * x * x * x)
            delta = c - t
            q = 0.016 * (v + w * delta)
            return t + (delta + q) * d, (v - w * q) * d

        for yaw in (0.0, 0.8, -1.7, 2.21, math.pi):
            floats(actor + 176, 0.0, math.sin(yaw * 0.5), 0.0, math.cos(yaw * 0.5))
            floats(actor + 160, 0.25, -0.12, 0.03, 1.0)
            floats(perch + 304, 0.0, 0.0, 0.0, 0.0, 0.0)
            cur = [0.0, 0.0, 0.0]
            vel = [0.0, 0.0, 0.0]
            side, rate = 0.5, 0.0
            floats(perch + 176, 0.0, 0.0, 0.0, 0.0)
            floats(perch + 208, 0.5)
            for k in range(46):
                point = k < 32
                v = (1.0, 2.0, 1.0) if k < 12 else (-0.4, -0.25, 0.8)
                if k < 12:
                    target = v
                else:
                    target = (
                        math.cos(yaw) * v[0] + math.sin(yaw) * v[2],
                        v[1],
                        -math.sin(yaw) * v[0] + math.cos(yaw) * v[2],
                    )
                floats(edge + 80, target[0] + 0.25, target[1] - 0.12, target[2] + 0.03, 1.0)
                calls = sample(len(out), "perch", 0.0, 1.0, point, 0, 1)
                assert 0x6F2994 in calls and 0x6F2B1C not in calls
                if point:
                    rel = (
                        math.cos(yaw) * target[0] - math.sin(yaw) * target[2],
                        target[1],
                        math.sin(yaw) * target[0] + math.cos(yaw) * target[2],
                    )
                    norm = math.sqrt(sum(x * x for x in rel))
                    loc = [x / norm for x in rel]
                goal = read(perch + 192, 3)
                assert math.dist(goal, loc) < 2e-5, (k, yaw, goal, loc)
                for i in range(3):
                    cur[i], vel[i] = damp(cur[i], vel[i], loc[i], 10)
                xx = cur[0] / math.hypot(cur[0], cur[2])
                side, rate = damp(side, rate, float(xx < 0), 20)
                weights = [side, abs(xx), float(cur[1] < 0), abs(cur[1])]
                actual = read(info + 616, 4)
                assert math.dist(weights, actual) < 4e-5, (k, yaw, weights, actual, loc, cur)
                out.append((yaw, k, actual))
        return dict(cases=len(out), examples=[out[i] for i in (0, 11, 12, 31, 45)])
    for state in ("perch", "perch-point"):
        for x, y in [
            (0.0, 0.0),
            (0.0, 1.0),
            (2**-0.5, -(2**-0.5)),
            (-0.6, -0.8),
            (-1.0, 0.0),
            (0.4, 0.916515),
            (0.0, -1.0),
        ]:
            for point in (0, 1):
                for mask, supported in [(0, 1), (0x20, 1), (0x20, 0)]:
                    admit = bool(mask and supported and point)
                    calls = sample(len(out), state, x, y, point, mask, supported)
                    m = unpack(">5I", g.read(buf, 20))
                    active = bool(x or y)
                    expected = [
                        sid("perch-point" if point and active else "perch") if supported else 0,
                        int(supported and not admit),
                        0,
                        int(admit),
                        int(not supported),
                    ]
                    assert list(m) == expected, (
                        m,
                        expected,
                        state,
                        x,
                        y,
                        point,
                        mask,
                        supported,
                        calls,
                    )
                    assert bool(u(buf + 20)) == admit
                    assert (0x6F2994 in calls) == bool(supported and active)
                    assert (0x6F2B1C in calls) == bool(supported and mask)
                    for v in calls.values():
                        dx, _, dz = read(actor + 7844, 3)
                        mix = 1.0 if dz >= 0.8 else math.acos(0.8) / math.acos(max(-1.0, dz))
                        assert math.dist(v, (mix * dx, 0.5, 1.0 + mix * (dz - 1.0))) < 1e-5, (
                            v,
                            dx,
                            dz,
                        )
                    out.append((state, x, y, point, mask, supported, hex(m[0]), calls, m[1:]))
    return dict(cases=len(out), examples=out[12:18])


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    checked(args.elf, "dc31f822fc68e31f1afc2b99f77b389faacbdb5c7066fa203373cb877d43c8dd")
    result = run(args.elf, args.qemu, fixture)
    result["pointing"] = run(args.elf, args.qemu, lambda g, u, e: fixture(g, u, e, True))
    print(json.dumps(result, indent=2))
