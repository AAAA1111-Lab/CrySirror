#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: original NPC posture input, obstruction gate and slot-five spring.

Uses a hash-checked local executable in isolated guest memory. Supply a
stationary actor, one primary contact, a posed shoulder and a 16 ms clock.
Run the query producer and the original selection branch with controlled
completion flags. Step the original controller and check animation-info +80
on every tick. No game data is included, and this is not an observed console
frame or an implementation of the surrounding game AI.
"""
from pathlib import Path
import argparse, json, shutil, struct
from replay_nd_message_button import run


def probe(g, u, go):
    actor, ctl, anim, info, world, clock, chain = (
        0x2180000,
        0x2260000,
        0x2267000,
        0x2269000,
        0x226B000,
        0x226C000,
        0x226D000,
    )
    move, k, skill = 0x2270000, 0x2280000, 0x2290000

    def floats(addr, *v):
        g.write(addr, struct.pack(f">{len(v)}f", *v))

    def read(addr, n=1):
        return struct.unpack(f">{n}f", g.read(addr, 4 * n))

    g.word(u(u(0xE106F4) - 32768), world)
    g.word(world + 80, clock)
    floats(clock + 20, 0.016)
    g.word(actor, 0xD677D8)
    g.word(actor + 5352, chain)
    g.word(chain + 20, ctl)
    g.word(actor + 9828, k)
    g.word(actor + 5332, move)
    g.word(actor + 292, anim)
    g.word(anim + 164, info)
    go(0x23828C, ctl)
    g.word(ctl + 4, actor)
    assert u(ctl) == 0xD69148
    go(0x2387DC, ctl)
    slot, stamp, goal = k + 16, 0x22A0000, 0x22B0000
    g.word(stamp, actor)
    g.word(stamp + 4, goal)
    g.word(actor + 56, 11)
    g.word(goal + 56, 12)
    g.word(k + 4496, stamp)
    g.word(k + 4500, 11)
    g.word(k + 4496 + 424, 0x10)
    g.word(slot, stamp + 4)
    g.word(slot + 4, 12)
    g.word(slot + 8, 0x10)
    g.word(slot + 12, 0x40000000)
    identity = (0.0, 0.0, 0.0, 1.0)
    floats(actor + 160, 0.0, 0.0, 0.0, 0.0, *identity, 1.0, 4.0, 3.0, 1.0, *identity)
    floats(slot + 80, 0.0, 0.0, 0.0, 0.0, *identity, 2.0, 8.0, 5.0, 1.0, *identity)
    floats(actor + 5376, 0.25, 1.0, 0.15, 1.0)
    go(0x2914E8, skill, actor)
    query = read(k + 4272, 8)
    assert (
        max(
            abs(a - b)
            for a, b in zip(query, (0.25, 1.25, 0.15, 1.0, 2.0, 8.0, 5.0, 1.0))
        )
        < 1e-6
    )
    assert g.read(k + 4272 + 32, 8).hex() == "0000001a01008000"

    def gate(flags, moving, distance=1.0, hit=1.0, override=0, state=0):
        g.word(move + 268, moving)
        g.word(k + 4272 + 48, flags)
        g.word(actor + 6224, override)
        g.word(skill + 12, state)
        floats(k + 4272, 0, 0, 0, 1, distance, 0, 0, 1)
        floats(k + 4272 + 52, hit)
        for r, v in ((27, skill), (28, skill), (29, actor), (31, actor)):
            g.ok(f"P{r:x}={v:016x}")
        g.ok("Z0,2954e4,4")
        try:
            go(0x295458, stop_at=0x2954E4)
        finally:
            g.ok("z0,2954e4,4")
        return bool(g.read(ctl + 141, 1)[0]), read(ctl + 144, 4)

    transitions = []

    def steps(n):
        seq = []
        for t in range(n):
            gates = []
            for code in (0x238D80, 0x238200, 0x23813C):
                go(code, ctl)
                gates.append(int(g.cmd("p3"), 16) & 0xFF)
            if not transitions or transitions[-1][-1] != gates:
                transitions.append([t, read(ctl + 144, 2), gates])
            go(0x2387DC, ctl)
            assert read(ctl + 148) == read(info + 80)
            seq.append(read(ctl + 148, 2))
        return seq

    tests = [gate(0, 0), gate(0x80000000, 0)]
    rise = steps(55)
    tests.extend([gate(0xC0000000, 0, 2.0, 1.5), gate(0xC0000000, 0, 2.0, 1.49)])
    fall = steps(20)
    tests.extend([gate(0, 0, override=1), gate(0, 0, override=1, state=4)])
    assert [v[0] for v in tests] == [False, True, True, False, True, False]
    assert [v[1][3] for v in tests] == [1.0, 17.0, 17.0, 4.0, 17.0, 4.0]
    assert [t for t, _, _ in transitions] == [0, 15, 0]
    assert [row[-1] for row in transitions] == [[0, 1, 1], [0, 1, 0], [0, 0, 1]]
    return dict(query=query, tests=tests, rise=rise, fall=fall, pre_update=transitions)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
