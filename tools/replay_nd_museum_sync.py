#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 5D1E60 intro -> sync at neutral input, after the ground frame witness.

Use EBOOT.elf and the same private asset directory as replay_nd_museum_ground_frame.py.
This is a conditional live-pair test. Seed stage one and each of its possible rows
directly, not a prediction of the broadphase or RNG. 68E2D8 reads the actual hero
period; 690A10 consumes a 16 ms step at normal rate. Stop these routines after the
clock writes, before rig/proxy side effects. Call virtual +1CC only, with both
actors assumed alive; no parent health, skill or interruption tick is simulated.
Stop at the hero controller command, inspect its parameters and skip delivery of
that command. Execute the actual stage, NPC pending and phase writes. Call the
receiver handoff separately (5D3768 +84 -> 5CA4B8, not all of 5D3768).
This verifies a dispatch, not physical contact, damage or end-of-fight behavior.
"""
import sys, shutil, struct, json
from pathlib import Path
from replay_nd_museum_ground_frame import witness, run


def probe(g, u, go, primary="guard5"):
    info = witness(g, u, go, Path(sys.argv[2]), primary, None, 2, False)
    picked = int(info["descriptor"], 16)
    base = 0x7800000
    hero = 0x2120000
    pad = 0x2450000

    def f(at):
        return struct.unpack(">f", g.read(at, 4))[0]

    def stop(pc, at, *args):
        g.ok("Z0,%x,4" % at)
        try:
            go(pc, *args, stop_at=at)
        finally:
            g.ok("z0,%x,4" % at)

    timing = 0x2440000
    timer = u(u(0xE17D38 - 30276) - 32768)
    g.word(timer, timing)
    g.word(timing + 80, timing + 256)
    g.write(timing + 256 + 20, struct.pack(">f", 0.016))
    code = 0x2008000
    g.write(code, struct.pack(">II", 0xC0290000, 0x48000000 | ((0x690A10 - code - 4) & 0x3FFFFFC)))
    ctrl = 0x2452000
    cache = 0x2453000
    g.word(ctrl + 172, hero)
    g.word(u(hero + 292) + 164, cache)
    results = []
    # Conditional stairs probe uses the +9B0 sync, not +A1C.
    for n in [0] if primary == "guard6" else [0, 1]:
        at = u(base + 0x400) + 108 * n
        g.word(picked + 428, at)
        g.word(picked + 352, 1)
        g.word(picked + 448, u(at + 36))
        g.word(picked + 500, u(at))
        g.word(picked + 504, u(at + 12))
        stop(0x68E2D8, 0x68E354, picked, hero, u(at))
        rate = f(picked + 348)
        assert rate == 3.0 and f(picked + 344) == 0
        old_pose = g.read(picked + 272, 32)
        phases = []
        for i in range(1, 22):
            g.ok(f"P9={timing:016x}")
            stop(code, 0x690AC8, picked, hero, 0x2452000)
            phases.append(f(picked + 344))
            assert f(cache + 204) == phases[-1]
            if i < 21:
                go(0x5D1E60, picked, hero, 0x2452000, pad)
                assert u(picked + 352) == 1
            else:
                stop(0x5D1E60, 0x68D404, picked, hero, 0x2452000, pad)
                assert int(g.cmd("p6"), 16) == 0x429D344E and int(g.cmd("p7"), 16) == u(
                    picked + 500
                )
                assert old_pose == g.read(picked + 272, 32)
                assert f(picked + 344) == 0.0

                assert int(g.cmd("p43"), 16) == 0x5D2AB8
                g.ok("Z0,5d2af4,4")
                # Skip the queued dispatch, not the row-selection logic.
                g.ok("P40=00000000005d2ab8")
                g.cmd("c")
                assert int(g.cmd("p40"), 16) == 0x5D2AF4
                g.ok("z0,5d2af4,4")
                assert u(picked + 352) == 2 and g.read(picked + 456, 1) == bytes([1])

                go(0x5CA4B8, picked, hero, u(picked + 504))
                table = int(g.cmd("p3"), 16)
                assert table == cache and f(table + 32) == 0 and u(table + 28) == u(picked + 504)
                act = u(picked + 428)
                assert u(u(at + 76)) == 1 and u(u(u(at + 76) + 4)) == u(picked + 504)
                assert (act - base, u(picked + 500), u(picked + 504)) == [
                    (0x9B0, 0x0B6AE433, 0x1235E2F3),
                    (0xA1C, 0x05DDC2CF, 0x1C82C40F),
                ][n]
                results.append(
                    dict(
                        start=hex(at - base),
                        rate=rate,
                        phase=phases,
                        action=hex(act - base),
                        role_ids=[hex(u(picked + 500)), hex(u(picked + 504))],
                        stage=u(picked + 352),
                        switch_phase=f(table + 32),
                        frame_retained=True,
                    )
                )
                break
    return results


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        raise SystemExit("qemu-system-ppc64 is required")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
