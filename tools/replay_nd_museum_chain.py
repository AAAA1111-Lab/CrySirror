#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 ground pair: a second edge, conditioned on the +A1C SP row.

Usage: replay_nd_museum_chain.py EBOOT.elf PRIVATE_FIXTURES [MATCHED_RUN.LOG]
With the optional host run, inject only its pre-switch transforms into the
+12 edge case and compare the native recomputed locator to the host one.
Start immediately after the existing retail sync witness. Supply an alive
receiver, its consumed pending bit, points and a released button. Inject one
optional rising Square at decoded input +204. Use the regular 5CA984 branch,
calling +1A0, +74 (as in replay_nd_museum_sync), +1A4, +1AC, +1CC directly.
Parent interruptions, button mapping, first contact and RNG state are not
reconstructed. Seed an isolated copy with the original 90A920 class constructor just
before the new selection, checking the ordered pool and
follow-on locator, and stop at 68D404 before the queued command.
The measured row is a witness, not a guarantee of a particular random roll.
"""
import sys, shutil, json, struct, re, ast, math
from pathlib import Path
from replay_nd_museum_sync import probe as setup, run


def probe(g, u, go, edge, continuation=None, previous=None):
    third = previous is not None and len(previous[1]) == 4
    second = previous is not None and not third
    setup(g, u, go, "guard6" if third else "guard9" if second else "guard5")
    picked = 0xF40E30
    hero, ctrl, pad = 0x2120000, 0x2452000, 0x2450000
    body = u(u(picked + 304))
    action = u(picked + 428)
    assert action == (0x78009B0 if third else 0x7800A1C) and u(picked + 352) == 2

    def f(at):
        return struct.unpack(">f", g.read(at, 4))[0]

    def stop(pc, at, *args):
        g.ok(f"Z0,{at:x},4")
        try:
            go(pc, *args, stop_at=at)
        finally:
            g.ok(f"z0,{at:x},4")

    g.word(picked + 464, 1)
    g.word(picked + 468, 3)
    g.word(picked + 440, 0x41F00000)
    g.word(picked + 540, 0)
    g.word(picked + 548, 0)
    g.write(picked + 456, bytes(1))
    g.word(u(body + 348) + 44, 80)
    go(0x575744)
    assert int(g.cmd("p3"), 16) == hero
    stop(0x68E2D8, 0x68E354, picked, hero, u(picked + 500))
    assert f(picked + 348) == 1.5
    go(0x90A920, 1, 0xFFFF)
    rng = u(u(0xE10AE4) - 8180 * 4)
    assert struct.unpack(">5i", g.read(rng, 20)) == (
        -1,
        -29943830,
        1627457073,
        -369497596,
        -2068589997,
    )
    if previous is not None:
        # Replay the next *conditional* encounter. The previous isolated
        # execution contributes all five RNG words and mutable row costs.
        saved, costs = previous
        g.write(rng, saved)
        for row, cost in costs.items():
            g.word(row + 48, cost)
    timing, code = 0x2440000, 0x2008000
    result = dict(
        edge=edge, thresholds=[f(action + k) for k in [32, 52, 56]], queued=None, advance=None
    )
    for i in range(1, 34):
        old = f(picked + 344)
        g.word(pad + 204, 0x40 if i == edge else 0)
        go(0x5CE4A0, picked, pad, hero)
        if i == edge:
            result["previous_phase"] = old
        if u(picked + 548):
            assert u(picked + 548) == 4 and u(picked + 464) == 2
            if not result["queued"]:
                result["queued"] = i
        else:
            assert u(picked + 464) == 1
        g.ok(f"P9={timing:016x}")
        stop(code, 0x690AC8, picked, hero, ctrl)
        go(0x5CC1E8, picked, hero)
        go(0x5C9738, picked, hero)
        if result["queued"] and f(picked + 344) > f(action + 32):
            phase = f(picked + 344)
            stop(0x5D1E60, 0x5C903C, picked, hero, ctrl, pad)
            n = int(g.cmd("p15"), 16)
            base = int(g.cmd("p1"), 16) + 112
            # 5C8A80: +48 denies the +23E0 or +2524 receiver; ten remain.
            assert n == 10 and u(u(action + 72)) == 1
            assert u(u(u(action + 72) + 4)) == (0x7E4C92B7 if third else 0x70FBB44B)
            pool = [u(base + 4 * j) for j in range(n)]
            rows = [0x78023E0 + 108 * j for j in range(11)]
            rows.remove(0x7802524 if third else 0x78023E0)
            assert pool == rows
            assert all(
                u(p + 48) == (previous[1].get(p, 1) if previous else 1) and u(p + 92) == 0
                for p in pool
            )
            assert u(rng) == (0x1CFA949B if third else 0x4C7243C8 if second else 0xFFFFFFFF)

            def until(pc):
                g.ok("Z0,%x,4" % pc)
                try:
                    g.cmd("c")
                    assert int(g.cmd("p40"), 16) == pc
                finally:
                    g.ok("z0,%x,4" % pc)

            until(0x5C9044)
            index = 9 if third else 8 if second else 7
            assert u(rng) == (0x144782F2 if third else 0xD547DF87 if second else 0x0D90A068)
            assert (u(rng) % 10 + 1) % 10 == index
            until(0x5C90D8)
            assert u(rng) == (0xF93DF9C7 if third else 0xFA071DD4 if second else 0x8F58C6FB)
            until(0x5D4168)
            if len(sys.argv) == 4:
                match = (
                    r"138\.400 target=dc476026 phase=0\.504000 clips=f021bf73/7f6155a5"
                    if third
                    else r"118\.512 target=e408dd9b phase=0\.504000 clips=d9f4b00c/38af25cb"
                    if second
                    else r"56\.496 target=d10446ff phase=[\d.]+ clips=55d7a23f/cf2a5ef1"
                )
                with Path(sys.argv[3]).open() as log:
                    matches = [
                        m
                        for line in log
                        if (
                            m := re.fullmatch(
                                rf"nd-open-follow t={match} actors=(.*) frame=(.*)\n?",
                                line,
                            )
                        )
                    ]
                assert len(matches) == 1
                hp, np, nq = ast.literal_eval(matches[0][1])
                host_pos, host_rot = ast.literal_eval(matches[0][2])
                # F39E0 reads translation. F39A8 needs the receiver's quaternion.
                g.write(hero + 144 + 48, struct.pack(">4f", *hp, 1))
                g.write(body + 144 + 48, struct.pack(">8f", *np, 1, *nq))
            assert int(g.cmd("p43"), 16) == 0x5D2F50
            assert u(picked + 352) == 4 and g.read(picked + 456, 1) == bytes([1])
            assert u(picked + 428) == pool[index] and u(pool[index] + 48) == (2 if second else 3)
            until(0x5D4460)
            assert int(g.cmd("p3"), 16) & 255
            sp = int(g.cmd("p1"), 16)
            z = f(sp + 176 + 8)
            until(0x68D404)
            assert int(g.cmd("p43"), 16) == 0x5D2590
            assert int(g.cmd("p6"), 16) == 0x429D344E and int(g.cmd("p7"), 16) == u(picked + 500)
            blend = f(u(0xE105DC) - 32704)
            assert abs(blend - 0.3) < 1e-6
            vec = lambda p: struct.unpack(">8f", g.read(p + 144 + 48, 32))
            result.update(
                advance=i,
                phase=phase,
                row=hex(u(picked + 428) - 0x7800000),
                roles=[hex(u(picked + k)) for k in (500, 504)],
                candidates=[hex(p - 0x7800000) for p in pool],
                reference_z=z,
                hero=vec(hero),
                receiver=vec(body),
                blend=blend,
                frame=struct.unpack(">8f", g.read(picked + 272, 32)),
            )
            if len(sys.argv) == 4:
                frame = result["frame"]
                dp = math.dist(host_pos, frame[:3])
                dq = min(
                    math.dist(host_rot, frame[4:]), math.dist(host_rot, [-q for q in frame[4:]])
                )
                result.update(point_error_m=dp, rotation_error=dq)
                assert dp < 2e-5 and dq < 3e-6, result
            if continuation:
                return continuation(g, u, go, stop, until)
            break
        go(0x5D1E60, picked, hero, ctrl, pad)
        assert u(picked + 352) == 2 and u(picked + 428) == action
    valid = 8 <= edge <= 32
    assert result["queued"] == (edge if valid else None), result
    assert result["advance"] == (max(edge, 21) if valid else None), result
    return result


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4):
        raise SystemExit(__doc__)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        raise SystemExit("qemu-system-ppc64 is required")
    results = []
    for edge in [12] if len(sys.argv) == 4 else [0, 7, 8, 12, 21, 22, 32, 33]:
        results.append(run(Path(sys.argv[1]), qemu, lambda g, u, go: probe(g, u, go, edge)))
    print(json.dumps(results, indent=2))
