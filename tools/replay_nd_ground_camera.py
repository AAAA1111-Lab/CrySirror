#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: camera-relative ground stick, including the cut latch.

Supply only a local, hash-checked, unmodified ELF. Invoke the original stick
and planar projection steps with controlled lens, pad, clock and actor bases.
The clock jump cases isolate age from frame length. No statement about live
script activation, camera update order, post-projection turn or travel.
"""
import argparse, json, math, shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run


def fixture(g, u, execute, *, pre_motion=False):
    actor, clock, game, entry, args = 0x2300000, 0x2310000, 0x2320000, 0x2008000, 0x2330000
    controls = actor + 7168

    def floats(p, *xs):
        g.write(p, pack(f">{len(xs)}f", *xs))

    def read(p, n=1):
        return unpack(f">{n}f", g.read(p, n * 4))

    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    floats(clock + 20, 0.016)
    toc = u(0xE0FEF8)
    pad = u(toc - 32768) + 2196
    lens = u(toc - 32724)
    compensate = u(toc - 32656)
    # The same destination is used at 35B554..64 (manager+100)
    # and 35CB38..60 (copy of the active camera, not the aim camera).
    assert pad == u(u(0xE0FF74) - 25812)
    assert lens == u(u(0xE10304) - 32520) == 0xEDF300
    assert compensate == 0xEAF414
    assert [read(toc - i)[0] for i in (32696, 32644)] == [500.0, 0.5]
    assert abs(read(toc - 32652)[0] - 0.8) < 1e-6
    # 64C518..550: lfs f1,inner(r11); lfs f2,outer(r11); b E1BE0.
    inner, outer = (read(u(0xE10648) - i)[0] for i in (32620, 32628))
    assert abs(inner - 0.3) < 1e-6 and outer == 1.0
    floats(args, inner, outer)
    g.write(
        entry, pack(">3I", 0xC02B0000, 0xC04B0004, 0x48000000 | ((0xE1BE0 - entry - 8) & 0x3FFFFFC))
    )

    def sample(yaw, pitch, x, forward, elapsed):
        y, p = map(lambda a: math.radians(a) / 2, (yaw, pitch))
        cy, sy, cp, sp = math.cos(y), math.sin(y), math.cos(p), math.sin(p)
        floats(lens, 0, 0, 0, 1, cy * sp, cp * sy, -sy * sp, cy * cp)
        # CellPad Y is negative up, adapter Y is positive up.
        floats(pad + 72, x, -forward, 0, 0)
        g.word(clock + 12, 1000 + elapsed)
        g.ok(f"Pb={args:016x}")
        execute(entry, controls)
        execute(0x57A9AC, actor, controls)
        world = read(actor + 7844, 3)
        return u(controls) - 1000, world, read(actor + 7816)[0]

    if pre_motion:
        # 64BF90..98: r25 and r26 both hold the same owner. Resume
        # where 64C5D8 consumes +7816 / +7844; stop at the call to the
        # separate surface test, before any collision-based adjustment.
        owner = 0x2340000
        motion = owner + 80
        g.word(owner + 4, actor)
        g.word(motion + 48, actor)
        g.write(actor + 1296 + 172, bytes(1))  # 644A8C: no extra steering
        g.ok("Z0,64b8f8,4")
        # Time is in game-clock ticks, not frames. Include a full-strength
        # direction change, then an analog drop below half squared radius.
        sequence = [
            (0, 0, 0, 0),
            (5, 0, 1, 0),
            (10, 0, 1, 0),
            (14, 0, 1, 0),
            (15, 0, 1, 1),
            (20, 1, 0, 1),
            (25, 0, 1, 1),
            (30, 0, 0.72, 0),
            (44, 0, 0.72, 0),
            (45, 0, 0.72, 0.36),
        ]
        rows = {}
        for enabled in (0, 1):
            floats(actor + 6916, 1, 0, 0, 0, 1, 0, 0, 0, 1)
            g.write(compensate, bytes([enabled]))
            g.word(controls + 4, 0)
            g.word(motion + 32, 0)
            floats(motion + 16, 0, 0, 0, 0)
            floats(motion + 4, 0)
            evidence = []
            for t, x, f, expected in sequence:
                _, world, strength = sample(0, 0, x, f, t)
                for reg in (25, 26):
                    g.ok(f"P{reg:x}={owner:016x}")
                execute(0x64C5D8, stop_at=0x64B8F8)
                stamp = u(motion + 32) - 1000
                value = read(motion + 4)[0]
                axis = read(motion + 16, 3)
                assert stamp == (30 if t >= 30 else 0)
                assert abs(value - expected) < 1e-6
                if value > 0:
                    assert math.dist(axis, [v / strength for v in world]) < 1e-6
                evidence.append([t, stamp, round(value, 6), *[round(v, 6) for v in axis]])
            rows[enabled] = evidence
        assert rows[0] == rows[1]
        print(json.dumps(rows, sort_keys=True))
        return

    tests = {
        "turn_and_release": [
            (0, 0, 0, 1, 0, 0),
            (4, 0, 0, 1, 5, 5),
            (9, 0, 0, 1, 10, 10),
            (24, 0, 0, 1, 14, 10),
            (25, 0, 1, 0, 19, 19),
            (51, 0, 1, 0, 24, 19),
            (90, 0, 0, -1, 29, 29),
        ],
        "rate_and_direction": [
            (0, 0, 0, 1, 0, 0),
            (7.9, 0, 0, 1, 5, 5),
            (16, 0, 0, 1, 10, 5),
            (22, 0, 0.59, 0.807, 15, 5),
            (23, 0, 0.61, 0.792, 20, 20),
        ],
        "pitch_age_and_radius": [
            (0, 0, 0, 1, 0, 0),
            (1, 20, 0, 1, 5, 0),
            (2, 20, 0, 1, 900, 0),
            (3, 20, 0, 1, 901, 901),
            (4, 20, 1, 0, 905, 905),
            (5, 45, 1, 0, 910, 905),
            (22, 55, 0, 1, 915, 915),
            (30, 30, 0, 0.49, 920, 920),
            (43, 10, 0, 0.79, 925, 920),
            (67, 0, 0, 0.49, 930, 930),
        ],
    }
    rows = {}
    for name, track in tests.items():
        for enabled in (0, 1):
            # 57A9AC projects into both actor axes then back. Rotating
            # both in the horizontal plane must not rotate the request.
            for axes in [(1, 0, 0, 0, 1, 0, 0, 0, 1), (0, 0, -1, 0, 1, 0, 1, 0, 0)]:
                floats(actor + 6916, *axes)
                g.write(compensate, bytes([enabled]))
                g.word(controls + 4, 0)
                evidence = []
                for yaw, pitch, x, forward, t, held in track:
                    stamp, world, strength = sample(yaw, pitch, x, forward, t)
                    expected_stamp = held if enabled else t
                    assert stamp == expected_stamp, (name, t, stamp, expected_stamp)
                    expected_yaw = next(r[0] for r in track if r[4] == expected_stamp)
                    a = math.radians(expected_yaw) - math.atan2(x, forward)
                    length = min(1, max(0, (math.hypot(x, forward) - inner) / (outer - inner)))
                    expected = length * math.sin(a), 0, length * math.cos(a)
                    assert abs(strength - length) < 2e-5
                    assert math.dist(world, expected) < 2e-5, (name, t, world, expected)
                    evidence.append([t, stamp, *[round(v, 6) for v in world]])
                key = f"{name}_{enabled}"
                assert rows.setdefault(key, evidence) == evidence
    print(json.dumps(rows, sort_keys=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument(
        "--pre-motion", action="store_true", help="probe the separate onset gate before surface contact"
    )
    opts = parser.parse_args()
    run(opts.elf, opts.qemu, lambda *args: fixture(*args, pre_motion=opts.pre_motion))
