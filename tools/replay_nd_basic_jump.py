#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolated BasicJump phase gate, direction and flight.

Use local EBOOT.elf, dc1/anim-player.bin and actor27/proto.pak. Run both
auto predicates and original request selectors (stop before changing
the head), then the real alignment keys + 4FE68C, and the unassisted
task + 6C7448. The task, heading, mirror, phase, multiplier and clocks
are supplied, not a game capture or a test of scheduler/world collision.
No original code, textures, geometry or animation files are written.
"""
from pathlib import Path
from struct import pack, unpack, unpack_from
import argparse, json, math, shutil
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked
from replay_nd_bar_hand_landing import original_channels
from audit_nd_particle_post import PAK


def predicate(g, u, execute, b, src, edge):
    def w(i):
        return unpack_from(">I", b, i)[0]

    machine, node, group, e, cond, bounds, goal, info = [
        0x2100000 + i * 0x1000 for i in range(8)
    ]
    state = w(src + 48)
    assert any(w(state + 4) + i * 36 == edge for i in range(w(state)))
    assert (
        w(edge) == 0x11E3B022 and w(edge + 12) == w(0x12BF0 + 4) and w(edge + 4) == 0x80
    )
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
    g.write(goal, b[0x12BF0 : 0x12BF0 + 72])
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


def fixture(g, u, execute, b, bank):
    for src, edge in ((0x12B18, 0xA6C74), (0x12BA8, 0xA6E8C)):
        predicate(g, u, execute, b, src, edge)
    a, c, x, h, k = range(0x2300000, 0x2350000, 65536)

    def word(i, v):
        g.ok(f"P{i:x}={v:016x}")

    def vec(a, *f):
        g.write(a, pack(f">{len(f)}f", *f))

    def read(a, n=3):
        return unpack(f">{n}f", g.read(a, 4 * n))

    def q(y):
        return (0.0, math.sin(y / 2), 0.0, math.cos(y / 2))

    g.word(u(u(0xE106F4) - 32768), h)
    g.word(h + 80, k)
    g.word(c + 172, a)
    g.word(x, 0xD71FD8)
    g.write(x + 4, b"\1")
    g.word(k + 12, 1000)
    vec(k + 20, 0.016)
    n = "run^jump-long"
    periods, sample, _ = original_channels(g, execute, bank, [n], base=0x3600000)
    g.ok("Z0,5464d4,4")
    error = 0.0
    dt = 0.016
    count = 0
    for yl, yr in [(0, 0), (0, 2.48), (-1.71, 2.48), (2.48, -1.71)]:
        vec(a + 160, 0.0, 0.0, 0.0, 0.0, *q(yl), 0.0, 0.0, 0.0, 0.0, *q(0.0))
        vec(x + 16, *q(yr))
        for mir in (True, False):
            t = periods[n]
            raw = [
                sample(n, 0x76655CC5, min(1.0, i * 0.016 / t), mirrored=mir)[8:11]
                for i in range(math.ceil(t / 0.016) + 1)
            ]
            for step, (r1, r2) in enumerate(zip(raw, raw[1:])):
                dx, dy, dz = [v - u for u, v in zip(r1, r2)]
                d = (
                    math.sin(yl) * dz + math.cos(yl) * dx,
                    dy,
                    math.cos(yl) * dz - math.sin(yl) * dx,
                )
                vec(a + 592, *d, 0.0)
                execute(0x4FE68C, x, a, stop_at=0x5464D4)
                assert int(g.cmd("p3"), 16) == a + 512
                expected = (
                    math.sin(yr) * dz + math.cos(yr) * dx,
                    dy,
                    math.cos(yr) * dz - math.sin(yr) * dx,
                )
                error = max(error, math.dist(expected, [dt * v for v in read(a + 576)]))
                count += 1
    assert count == 120 and error < 2e-6
    g.word(x, 0xD80A68)
    g.word(x + 112, 0xD82DD8)
    g.ok("Z0,6c7eac,4")
    for b, v in (
        (0xD80A68 + 140, 0x6C74D0),
        (0xD80A68 + 132, 0x6C7448),
        (0xD82DD8 + 8, 0x6EFB34),
        (0xD82DD8 + 36, 0x6F0800),
    ):
        assert u(u(b)) == v
    flight_error = 0.0
    flights = 0
    samples = []
    for dt in (0.016, 5.0 / 300.0):
        for m in (0.9, 1.0, 0.65):
            for yaw in (0.0, -1.71, 2.48):
                for ticks in (0, 5, 80, 200, 305, 420):
                    d = (math.sin(yaw), 0.0, math.cos(yaw))
                    vec(x + 48, 2.0, 10.0, 9.0, 1.0, *d, 0.0)
                    g.word(k + 12, 1000)
                    vec(k + 20, dt)
                    vec(0xF504F4, m)
                    execute(0x6C74D0, x)
                    for r, v in [(24, x), (25, x), (27, x), (28, c)]:
                        word(r, v)
                    execute(0x6C7E94, stop_at=0x6C7EAC)
                    assert u(x + 176) == 1000 and read(x + 144) == (2.0, 10.0, 9.0)
                    g.word(k + 12, 1000 + ticks)
                    execute(0x6C7ED4, stop_at=0x5464D4)
                    assert int(g.cmd("p3"), 16) == a + 512
                    measured = read(a + 576)
                    expected = (
                        5 * m * d[0],
                        2.75 * m - 10.0 * (ticks / 300.0 - dt / 2),
                        5 * m * d[2],
                    )
                    flight_error = max(flight_error, math.dist(measured, expected))
                    if dt == 0.016 and yaw == 0.0 and m in (0.9, 1.0) and ticks <= 200:
                        samples.append((m, ticks, measured))
                    flights += 1
    assert flights == 108 and flight_error < 1.0e-4, (flights, flight_error)
    return dict(
        gate_checks=14,
        align_steps=count,
        max_align_error_m=error,
        flight_steps=flights,
        max_flight_error_m_s=flight_error,
        at_16ms=samples,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("elf", "player", "proto"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    b = checked(
        args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"
    )
    bank = PAK(args.proto)
    print(
        json.dumps(
            run(args.elf, args.qemu, lambda g, u, e: fixture(g, u, e, b, bank)),
            indent=2,
        )
    )
