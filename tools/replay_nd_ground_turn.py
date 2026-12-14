#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 Move, supplied +224 command, installed run custom and gait rows.

Exercise 63F1E0 → 63D748 up to the actual run request, or stop at the
entrance to 63CAD0. Exercise 638FD4's direction selection independently.
This is not a retail gameplay trace, a test of movement mode production,
or proof of which outgoing clip plays when the turn branch is eligible.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack_from

from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid


def fixture(g, u, execute, data):
    def word(p):
        return unpack_from(">I", data, p)[0]

    def write(p, *insn):
        g.write(p, pack(f">{len(insn)}I", *insn))

    def provide(pc, n):
        # Supply only an outside dependency's return in isolated memory.
        write(pc, 0x3C600000 | (n >> 16), 0x60630000 | (n & 65535), 0x4E800020)

    def floats(p, *values):
        g.write(p, pack(f">{len(values)}f", *values))

    def command(angle):
        theta = math.radians(angle)
        floats(move + 224, math.sin(theta), 0, math.cos(theta), 0)

    actor, move, clock, game = 0x2300000, 0x2310000, 0x2320000, 0x2330000
    table, motion, code, custom = 0x2340000, 0x2350000, 0x2010000, 0x2360000
    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    g.word(clock + 12, 1000)
    floats(clock + 20, 0.016)
    g.word(move, 0xD7D448)
    g.word(move + 172, actor)
    g.word(actor + 6388, move)
    # Supply identity transforms, not an artificial dot-product result.
    floats(actor + 160, *([0, 0, 0, 0, 0, 0, 0, 1] * 2))
    assert word(0x9188 + 4) == sid("run") and word(0x1F2B0 + 236) == 1
    assert u(u(0xE10634) - 32004) == 0xBF19999A
    g.write(custom, data[0x1F2B0:0x1F2B0 + 240])
    start, count = word(0xFC4), word(0xFC8)
    g.word(table, motion)
    g.word(table + 4, count)
    g.write(motion, data[start:start + 108 * count])
    offsets = {word(p + 64): p for p in range(start, start + 108 * count, 108)}
    # Outside boundaries: lookup, current state, custom-record access,
    # side selector, diagnostic name, marker removal and allocation.
    provide(0x1581BC, table)
    provide(0x638BC0, sid("run"))
    provide(0x527EB8, custom)
    provide(0x527BFC, 0)
    provide(0x84A540, 0)
    provide(0xD78B0, 0)
    provide(0x910630, 0x23B0000)
    write(code, 0xC02B0000, 0x48000000 | ((0x63F1E0 - code - 4) & 0x3FFFFFC))
    floats(code + 100, 1)
    names = ["walk-hurt", "run-hurt", "walk", "run", "run-fast-hurt", "walk-fast-hurt"]
    turns, selectors = [], []
    for pc in [0x63CAD0, 0x4FED6C, 0x63D748]:
        g.ok(f"Z0,{pc:x},4")
    for name in names:
        p = offsets[sid(name)]
        g.word(actor + 1296 + 12, sid(name))
        for degrees in [0., 90., 125., 128., 134.99, 135., 135.01, 180., -135.]:
            command(degrees)
            g.ok(f"Pb={code + 100:016x}")
            expected = 0x63CAD0 if word(p + 80) and math.cos(math.radians(degrees)) < -0.6 else 0x63D748
            execute(code, move, stop_at=expected)
            if expected == 0x63D748:
                g.ok("z0,63d748,4")
                g.cmd("c")
                assert int(g.cmd("p40"), 16) == 0x4FED6C
                assert int(g.cmd("p4"), 16) & 0xFFFFFFFF == sid("run")
                g.ok("Z0,63d748,4")
            turns.append([name, hex(p), word(p + 80), degrees, hex(expected)])
    # Separate 8-way selector. Do not conflate these IDs with the
    # destination actually requested by the no-turn path.
    names_by_id = {sid("idle-run-" + d): d for d in ["b", "br", "bl", "r", "l", "f", "fr", "fl"]}
    for mirror in [0, 1]:
        provide(0x527BFC, mirror)
        for name in names:
            g.word(actor + 1296 + 12, sid(name))
            for degrees in [0., 22., 23., 45., 67., 68., 90., 112., 113., 125., 128.,
                            134.99, 135., 135.01, 157., 158., 180., -135., -90., -45.]:
                command(degrees)
                execute(0x638FD4, move)
                choice = names_by_id[int(g.cmd("p3"), 16) & 0xFFFFFFFF]
                side = "r" if (degrees < 0) != bool(mirror) else "l"
                sector = int((abs(degrees) + 22.5) / 45)
                assert choice == ["f", "f" + side, side, "b" + side, "b"][sector]
                selectors.append([name, mirror, degrees, choice])
    return {"turn": turns, "selector": selectors}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("player", type=Path, help="local decoded anim-player.bin")
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    player = args.player.read_bytes()
    assert hashlib.sha256(player).hexdigest() == "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"
    print(json.dumps(run(args.elf, args.qemu, lambda *a: fixture(*a, player))))
