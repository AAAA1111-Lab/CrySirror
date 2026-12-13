#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097, stationary overlap and motion requests of player controller 544E18.

Trace both body queries constructed by the original, then run the
original solver with isolated synthetic wall contacts (including t=0).
Uses the owner's hash-checked executable in offline memory; no game,
backend collision filtering, Havok, GPU or PS3 world state is emulated.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack
from replay_nd_message_button import run

DONE = 0x2000100


def check(g, u, execute):
    actor, controller, handle, origin = 0x2300000, 0x2300200, 0x2301000, 0x2302000
    trampoline, store, tmp = 0x2008000, 0x2008020, 0x2360000

    def reg(i):
        return int(g.cmd(f"p{i:x}"), 16)

    def put(i, v):
        g.ok(f"P{i:x}={v:016x}")

    def sample(i=None):
        # QEMU's remote register file lacks direct FPR/VMX access here.
        pc, r11 = reg(64), reg(11)
        g.word(store, 0xD02B0000 if i is None else 0x7C0001CE | (i << 21) | (11 << 11))
        put(11, tmp)
        put(64, store)
        g.cmd("s")
        put(11, r11)
        put(64, pc)
        return unpack(">f", g.read(tmp, 4))[0] if i is None else unpack(">3f", g.read(tmp, 12))

    def supply(fraction):
        g.write(origin + 32, pack(">f", fraction))
        put(3, origin + 32)
        put(64, trampoline + 64)

    # lvx v2 (feet); lvx v3 (travel); b 544E18. Float boundary: lfs f1; blr.
    g.write(
        trampoline,
        pack(
            ">III",
            0x7C0000CE | (2 << 21) | (11 << 11),
            0x7C0000CE | (3 << 21) | (12 << 11),
            0x48000000 | ((0x544E18 - trampoline - 8) & 0x3FFFFFC),
        ),
    )
    g.write(trampoline + 64, pack(">II", 0xC0230000, 0x4E800020))
    g.word(handle, actor)
    g.word(actor + 56, 42)
    g.write(actor + 144 + 48, pack(">8f", 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0))
    # Foot and commanded displacement from the last grounded update
    # before a missed grab. Normal is a separately supplied test input,
    # not a claim about retail world collisions.
    foot = (13.950732, -6.312716, 0.67876166)
    step = (0.024244, 0.0, -0.023954)
    wall = (-0.25099334, 0.03998807, 0.9671625)
    g.write(origin, pack(">8f", *foot, 1.0, *step, 0.0))
    assert g.read(u(u(0xE10590) - 32768) + 164, 1) == b"\0"

    def start(radius):
        g.write(controller, bytes(288))
        g.write(controller + 176, pack(">II", handle, 42))
        g.write(controller + 228, pack(">3f", radius, 0.0, 0.0))
        g.write(controller + 256, b"\1")
        put(11, origin)
        put(12, origin + 16)
        execute(trampoline, controller, 0, 0, 0, 0, 0, 1, 0, stop_at=0x543A58)
        assert reg(67) == 0x545164

    def close(a, b):
        assert math.dist(a, b) < 4e-6, (a, b)

    # Stop at the request constructors. The asynchronous backend is
    # deliberately absent. Leave the entire caller and vector math intact.
    query = (0x3AB994, 0x3AA938, 0x3A983C, 0x3A7E18, 0x3AB7D8, 0x3AAD98, 0x3A5294)
    for pc in (0x543A58, *query):
        g.ok(f"Z0,{pc:x},4")
    requests = []
    for radius in (0.5, 0.4):
        for moving in (False, True):
            start(radius)
            if moving:
                supply(-1.0)
                g.cmd("c")
                assert reg(64) == 0x543A58 and reg(67) == 0x5452B8
            g.ok("z0,543a58,4")
            g.cmd("c")
            g.ok("Z0,543a58,4")
            rows = []
            for _ in range(16):
                pc = reg(64)
                assert pc in query
                if pc == 0x3AAD98:
                    break
                if pc == 0x3A983C:
                    assert reg(4) == len(rows)
                    rows.append(dict(start=sample(2), delta=sample(3)))
                if pc == 0x3A7E18:
                    rows[reg(4)]["radius"] = sample()
                if pc == 0x3AB7D8:
                    rows[reg(4)]["filter"] = reg(5)
                put(64, reg(67))
                g.cmd("c")
            assert len(rows) == 2 and reg(64) == 0x3AAD98
            for height, row in zip((radius, 1.8 - radius), rows):
                close(row["start"], (foot[0], foot[1] + height, foot[2]))
                close(row["delta"], step if moving else (0.0, 0.0, 0.0))
                assert abs(row["radius"] - radius) < 1e-6 and row["filter"] == (
                    218 if moving else 26
                )
            requests.append(dict(input_radius=radius, moving=moving, queries=rows))
    for pc in query:
        g.ok(f"z0,{pc:x},4")
    # Keep 544E18, stub 543A58 and the debug drawing. Skip the first
    # debug virtual draw including its r2 restore, because no renderer
    # was entered. All mutations are to the temporary VM only.
    for pc in (0x91A330, 0xADCC8):
        g.ok(f"Z0,{pc:x},4")
    solved = []
    projection = (step[0] * wall[0] + step[2] * wall[2]) / (wall[0] ** 2 + wall[2] ** 2)
    for fraction in (-1.0, 0.0, 0.25, 0.75):
        start(0.5)
        calls = []
        for _ in range(24):
            pc = reg(64)
            if pc == DONE:
                break
            if pc == 0x543A58:
                t = fraction if len(calls) == 1 else -1.0
                p, d = sample(2), sample(3)
                calls.append(dict(start=p, delta=d, fraction=t))
                if t >= 0.0:
                    g.write(reg(8), pack(">4f", *(a + b * t for a, b in zip(p, d)), 1.0))
                    g.write(reg(9), pack(">4f", *wall, 0.0))
                    g.word(reg(9) + 32, 0x24)
                supply(t)
            elif pc == 0x91A330:
                assert reg(67) == 0x5454EC
                put(64, 0x54552C)
            elif pc == 0xADCC8:
                put(64, reg(67))
            else:
                raise AssertionError(hex(pc))
            g.cmd("c")
        assert reg(64) == DONE and len(calls) == (2 if fraction < 0.0 else 3)
        value = sample(2)
        expected = tuple(
            d - (1.0 - fraction) * projection * n if i != 1 and fraction >= 0.0 else d
            for i, (d, n) in enumerate(zip(step, wall))
        )
        close(value, expected)
        solved.append(dict(casts=calls, displacement=value))
    return dict(
        scope="isolated 544E18; supplied casts, not retail world", requests=requests, solved=solved
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("elf", type=Path)
    cli.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = cli.parse_args()
    if not args.qemu:
        cli.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf, args.qemu, check), indent=2))
