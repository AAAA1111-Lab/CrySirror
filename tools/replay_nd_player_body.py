#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097, stationary overlap and motion requests of player controller 544E18.

Trace both body queries, then run the original solver with isolated
contacts (including t=0). Distinguish a supplied single-normal response
from running both moving slots through the actual 543A58 selector.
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


def check(g, u, execute, controls=()):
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

    def start(radius, walking=True):
        g.write(controller, bytes(288))
        g.write(controller + 176, pack(">II", handle, 42))
        g.write(controller + 228, pack(">3f", radius, 0.0, 0.0))
        g.write(controller + 256, bytes([walking]))
        put(11, origin)
        put(12, origin + 16)
        execute(trampoline, controller, 0, 0, 0, 0, 0, int(walking), 0, stop_at=0x543A58)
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

    def movement(delta, hits):
        g.write(origin, pack(">8f", *foot, 1.0, *delta, 0.0))
        start(0.5)
        calls = []
        for _ in range(24):
            pc = reg(64)
            if pc == DONE:
                break
            if pc == 0x543A58:
                wall, t, pat = (
                    hits[len(calls) - 1] if 0 < len(calls) <= len(hits) else (None, -1.0, 0)
                )
                p, d = sample(2), sample(3)
                calls.append(dict(start=p, delta=d, fraction=t))
                if t >= 0.0:
                    # The supplied lower-sphere contact is one r9 record.
                    # r8 can still point at 545204's scratch fallback axis.
                    contact = [a + b * t - 0.5 * n for a, b, n in zip(p, d, wall)]
                    g.write(reg(9) + 16, pack(">4f", *contact, 1.0))
                    g.write(reg(9), pack(">4f", *wall, 0.0))
                    g.word(reg(9) + 32, pat)
                supply(t)
            elif pc == 0x91A330:
                assert reg(67) == 0x5454EC
                put(64, 0x54552C)
            elif pc == 0xADCC8:
                put(64, reg(67))
            else:
                raise AssertionError(hex(pc))
            g.cmd("c")
        assert reg(64) == DONE
        return dict(casts=calls, displacement=sample(2))

    solved = []
    projection = (step[0] * wall[0] + step[2] * wall[2]) / (wall[0] ** 2 + wall[2] ** 2)
    for fraction in (-1.0, 0.0, 0.25, 0.75):
        answer = movement(step, [(wall, fraction, 0x24)])
        assert len(answer["casts"]) == (2 if fraction < 0 else 3)
        expected = tuple(
            d - (1.0 - fraction) * projection * n if i != 1 and fraction >= 0.0 else d
            for i, (d, n) in enumerate(zip(step, wall))
        )
        close(answer["displacement"], expected)
        solved.append(answer)
    # 545640..545914: a steep, positive wall never generates height;
    # an accepted ramp projects and renormalizes the remaining distance.
    # Test the .4 boundary, downward faces, NoStand and Stairs.
    slopes = []
    for ny, pat in [(0.39, 19), (0.4, 19), (0.82, 19), (-0.82, 19), (0.82, 128), (0.39, 4096)]:
        n = (-math.sqrt(1.0 - ny * ny), ny, 0.0)
        row = movement(step, [(n, 0.25, pat)])
        ramp = (not (pat & 128) and abs(ny) >= 0.4) or pat & 4096
        dot = sum(x * y for x, y in zip(n, step))
        v = [x - dot * y for x, y in zip(step, n)]
        if ramp:
            v = [x * math.hypot(*step) / math.hypot(*v) for x in v]
        elif v[1] > 0:
            v = [0.0, 0.0, step[2]]
        close(row["displacement"], [0.25 * x + 0.75 * y for x, y in zip(step, v)])
        slopes.append(dict(ny=ny, pat=pat, **row))
    lateral = (0.290007395, 0.0, 0.957024404)
    sloped = (0.59730366, 0.78267376, -0.17507176)
    for hits, expect in [
        ([(lateral, 0.0, 19), (sloped, 0.25, 19)], (-0.022192955, 0.012948513, 0.006823301)),
        ([(sloped, 0.25, 19), (lateral, 0.0, 19)], (-0.022398949, 0.012551785, 0.004127741)),
    ]:
        row = movement((-0.0295, 0.0, -0.0017), hits)
        close(row["displacement"], expect)
        slopes.append(dict(hits=hits, **row))
    g.write(origin, pack(">8f", *foot, 1.0, *step, 0.0))
    # Run the real stationary selector 543A58 and its consumer 544E18.
    # Replace only the asynchronous backend, external accessors, drawing
    # and the next (moving) sweep. Each of two slots receives at most
    # five original 48-byte start records. Use a Move owner throughout.
    db, slots, contacts, code = 0x23C0000, 0x23C1000, 0x23C2000, 0x2008200
    g.write(code, pack(">II", 0x38600001, 0x4E800020))
    g.write(db + 0x100, pack(">II", code, 0xE17D38))
    for k in (48, 80):
        g.word(db + k, db + 0x100)
    st = 0x23CE000
    g.word(actor + 64, st)
    g.word(st, st + 0x100)
    g.word(st + 0x108, st + 0x200)
    g.word(st + 0x20C, 0xE1939F43)  # Move
    g.word(u(u(0xE105A8) - 8181 * 4), handle)
    g.word(u(u(0xE105A8) - 8181 * 4) + 4, 42)

    def feed(o, pairs):
        assert len(pairs) == 2 and max(map(len, pairs)) <= 5
        g.word(o, db)
        g.word(o + 28, 2)
        g.word(o + 64, slots)
        for i, pair in enumerate(pairs):
            sub = slots + i * 64
            out = contacts + i * 0x200
            g.word(sub + 52, out)
            g.word(sub + 60, len(pair))
            for n, res in enumerate(pair):
                g.write(out + 48 * n, pack(">8f4I", 0.0, 0.0, 0.0, 1.0, *res, 0, 0, 0, 0))

    hooks = (0x3ACB28, 0x3A8280, 0x3A98C0, 0x3A9C18, 0x3A9230, 0x3A74F0, 0xEB930, 0x98AC8)
    for pc in (*query, *hooks):
        g.ok(f"Z0,{pc:x},4")

    def invoke(radius, pairs, moving=None, *, walking=True):
        supplied = False
        start(radius, walking=walking)
        log = []
        initial = unpack(">3f", g.read(origin, 12))
        g.ok("z0,543a58,4")
        g.cmd("c")
        g.ok("Z0,543a58,4")
        for _ in range(160):
            pc = reg(64)
            log.append(hex(pc))
            if pc == 0x543A58:
                assert reg(67) == 0x5452B8
                # The moving query originates above the corrected feet.
                sweep = sample(2)
                if not supplied:
                    close(sample(3), unpack(">3f", g.read(origin + 16, 12)))
                if moving is not None and not supplied:
                    # Supply one record per moving slot to the async
                    # backend, not to the final 544E18 caller. Retain
                    # both 543A58 outputs: r9 and the center at *(sp+112).
                    pairs = moving
                    supplied = True
                    g.ok("z0,543a58,4")
                    g.cmd("c")
                    g.ok("Z0,543a58,4")
                    continue
                supply(-1)
            elif pc == 0x91A330:
                assert reg(67) == 0x5454EC
                put(64, 0x54552C)
            elif pc == DONE:
                out = sample(2)
                if supplied:
                    return out
                close(
                    sweep,
                    tuple(
                        x + y - z + (radius if i == 1 else 0.0)
                        for i, (x, y, z) in enumerate(
                            zip(initial, out, unpack(">3f", g.read(origin + 16, 12)))
                        )
                    ),
                )
                return out
            elif pc in (*query, *hooks, 0xADCC8):
                if pc == 0x3ACB28:
                    feed(reg(3), pairs)
                if pc == 0x3A8280:
                    g.word(reg(3), 0x13)
                if pc == 0x3A98C0:
                    g.write(reg(3), bytes(8))
                if pc == 0x98AC8:
                    put(3, 0)
                if pc == 0x3A9C18:
                    put(3, 0)
                put(64, reg(67))
            else:
                raise AssertionError((log, hex(reg(67)), hex(reg(3))))
            g.cmd("c")
        raise AssertionError(log)

    up = (0.6, 0.8, 0.0, -0.25)
    floor = (0.0, 1.0, 0.0, -0.25)
    down = (0.6, -0.8, 0.0, -0.25)
    side = (0.0, 0.0, -1.0, -0.30)
    cases = [
        (([up], []), (0.15, 0.2, 0.0)),
        (([floor], []), (0.0, 0.25, 0.0)),
        (([up, floor], []), (0.15, 0.2, 0.0)),
        (([floor, up], []), (0.0, 0.25, 0.0)),
        (([down], []), (0.15, 0.0, 0.0)),
        (([], [up]), (0.15, 0.2, 0.0)),
        (([up], [side]), (0.0, 0.0, -0.30)),
    ]
    base = invoke(0.5, ([], []))
    for pair, expected in cases:
        close(tuple(a - b for a, b in zip(invoke(0.5, pair), base)), expected)
    results = []
    for idx, radius, pre, delta, pair in controls:
        g.write(origin, pack(">8f", *pre, 1.0, *delta, 0.0))
        base = invoke(radius, ([], []))
        value = invoke(radius, pair)
        diff = tuple(a - b for a, b in zip(value, base))
        results.append(dict(id=idx, correction=diff))
    # 544270..544310, 5457F0..54586C. Unlike movement() above,
    # these controls also execute the native choice between lower and
    # upper moving slots, including its second output. Supply a miss
    # only after the first hit. Use orthogonal walls so the chosen
    # slot is observable independently of the contact fraction.
    dual = []
    g.write(origin, pack(">8f", *foot, 1.0, *step, 0.0))
    for lo, hi, slot in [
        (0.0, 0.0, 1), (0.25, 0.25, 1), (0.25, 0.75, 0),
        (0.75, 0.25, 1), (0.25, None, 0), (None, 0.25, 1),
    ]:
        slots_in = (
            [] if lo is None else [(-1.0, 0.0, 0.0, lo)],
            [] if hi is None else [(0.0, 0.0, 1.0, hi)],
        )
        actual = invoke(0.5, ([], []), slots_in)
        expected = list(step)
        if slot == 0:
            expected[0] = step[0] * lo - 0.001
        else:
            expected[2] = step[2] * hi + 0.001
        close(actual, expected)
        dual.append(dict(lower=lo, upper=hi, winner=slot, displacement=actual))
    # 5462C8 does not request Move's horizontal projection. Keep
    # identical start records for Move/Fall, varying only owner SID.
    velocity = (0., -.1079, 0.)
    g.write(origin, pack(">8f", *foot, 1., *velocity, 0.))
    signed = ([(1., 0., 0., -.22223)], [])
    air = {}
    for sid, key, dx in [(0xE1939F43, "move", .22223), (0x80D3CABD, "fall", 0.)]:
        g.word(st + 0x20C, sid)
        actual = invoke(.5, signed, walking=False)
        close(actual, (dx, velocity[1], 0.))
        air[key] = actual
    # With the Fall owner, a moving hit still affects the result.
    # Keep the same length on the tangent even below the .4 threshold.
    for ny in (.35849, .89):
        nz = math.sqrt(1. - ny * ny)
        moving = ([(0., ny, nz, .3)], [])
        actual = invoke(.5, signed, moving, walking=False)
        left = -velocity[1] * .7
        close(actual, (0., velocity[1]*.3 + .001*ny - left*nz, .001*nz + left*ny))
        air[str(ny)] = actual
    g.word(st + 0x20C, 0xE1939F43)
    g.write(origin, pack(">8f", *foot, 1., *step, 0.))
    # Finally stop at 5432C8's downward cast. This is not a
    # raycast or another stationary correction. Supply a notional
    # first contact (then a miss) and inspect both the requested
    # next cast and the returned displacement.
    for pc in (*query, *hooks, 0xADCC8, 0x543A58, 0x91A330):
        g.ok(f"z0,{pc:x},4")
    g.word(trampoline + 8, 0x48000000 | ((0x5432C8 - trampoline - 8) & 0x3FFFFFC))
    g.word(0x6C3314, 0x4E800020)
    g.word(0x98AAC, 0x4E800020)
    hooks = (0x6C5258, DONE)
    for pc in hooks:
        g.ok(f"Z0,{pc:x},4")

    def down(r, step):
        g.write(controller, bytes(288))
        g.write(controller + 176, pack(">II", handle, 42))
        g.write(controller + 228, pack(">3f", r, 0.0, 0.0))
        g.write(controller + 256, b"\x01")
        put(11, origin)
        put(12, origin + 16)
        g.write(origin, pack(">8f", *foot, 1.0, 0.0, 0.0, 0.0, 0.0))
        execute(trampoline, controller, 0, 0, 0, 0, 0, 1, 0, stop_at=0x6C5258)
        queries = []
        for _ in range(6):
            if reg(64) == DONE:
                return queries, sample(2)
            assert reg(64) == 0x6C5258, hex(reg(64))
            xyz = lambda adr: unpack(">3f", g.read(adr, 12))
            queries.append([sample(), xyz(reg(3)), xyz(reg(4)), u(reg(7)), reg(8), reg(9), reg(10)])
            out = reg(6)
            g.write(out, bytes(96))
            if len(queries) == 1 and step:
                n, d = step
                g.write(out, pack(">3f", *n))
                g.word(out + 32, 19)
                supply(d)
            else:
                supply(-1.0)
            g.cmd("c")
        raise ValueError(queries)

    ground = []
    for r in (0.5, 0.4):
        for test, dy in [
            (None, 0.0),
            (((0.0, 1.0, 0.0), 0.0), 0.0),
            (((0.0, 1.0, 0.0), 0.25), -0.15),
            (((0.8, 0.6, 0.0), 0.1), -0.06),
            (((math.sqrt(0.84), 0.4, 0.0), 0.1), 0.0),
        ]:
            casts, delta = down(r, test)
            a = casts[0]
            assert abs(a[0] - r) < 1e-6 and a[3] == 26
            close(a[1], (foot[0], foot[1] + r, foot[2]))
            close(a[2], (0.0, -0.6, 0.0))
            close(delta, (0.0, dy, 0.0))
            if test and test[0][1] == 0.4:
                assert len(casts) == 2
                close(casts[1][2], (0.54 * 0.4 * math.sqrt(0.84), -0.54 * 0.84, 0.0))
            else:
                assert len(casts) == 1
            ground.append(dict(radius=r, hit=test, casts=casts, delta=delta))
    return dict(
        dual_moving_slots=dual,
        fall_controller=air,
        downward=ground,
        scope="isolated 544E18; supplied casts, not retail world",
        requests=requests,
        solved=solved,
        tangents=slopes,
        stationary_controls=len(cases),
        supplied=results,
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("elf", type=Path)
    cli.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = cli.parse_args()
    if not args.qemu:
        cli.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf, args.qemu, check), indent=2))
