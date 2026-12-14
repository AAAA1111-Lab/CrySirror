#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 normal SP receiver handoff, target #5 supplied to the ground sweep.

Give the same local ELF and fixture dir as replay_nd_museum_sync.py.
Start from its selected F40E30, +412=0; seed the receiver command states
seen in 5D0D28 (no +456 pending) and 5D2AE0 (stage 2, pending).
Exercise the original 5D3768 receiver wrapper, including +84, the actual
+158/+11C gates, the +F8 call to the NPC and its health component. Stop
at +30 before the receiver's animation queue and resume after that call.
Stop before the generic +78 update. No SPU skinning, independent contact
or hit events, selection of stage 4 or entire fight are simulated here.
The optionally requested --chain set uses the eleven SP hard-hit rows
with stage 4 pending, conditional on selection. --finish checks all
seven stage-3 transfers, not the later hero clock or death callback.
"""
import json, shutil, sys
from pathlib import Path
from replay_nd_museum_ground_frame import witness, run


def probe(g, u, go):
    info = witness(g, u, go, Path(sys.argv[2]), "guard5", None, 2, False)
    owner = int(info["descriptor"], 16)
    body = u(u(owner + 304))
    hp = u(body + 348)
    assert (owner, u(owner), u(owner + 412), body, u(body), u(hp)) == (
        0xF40E30,
        0xD750A8,
        0,
        0x2130000,
        0xD67568,
        0xD62DE8,
    )
    for obj, slot, code in [
        (owner, 8, 0x5D3768),
        (owner, 0x30, 0x5CAD1C),
        (owner, 0x158, 0x5C6ED0),
        (owner, 0x11C, 0x5C6E58),
        (owner, 0xF8, 0x5D4D98),
        (body, 0x234, 0x1BD550),
        (body, 0x1B8, 0x1B12E4),
        (hp, 4, 0xA297C),
        (hp, 0x24, 0xA2468),
    ]:
        assert u(u(u(obj) + slot)) == code
    g.word(u(0xE10024) - 32760, 0x2390000)
    g.word(u(u(0xE106F4) - 32768), 0x2360000)
    g.word(0x2360000 + 80, 0x2370000)
    g.word(0x2370000 + 12, 100)
    g.word(u(u(0xE1045C) - 32752), 0)
    model = u(body + 292)
    layer, cache, ctl = 0x2500000, 0x2502000, 0x2504000
    g.word(model + 8, layer)
    g.word(model + 152, 1)
    g.word(model + 164, cache)
    g.word(model + 168, cache + 0x400)
    g.word(ctl + 172, body)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    go(0xA2214, hp, 1)
    for stop in (0x5D38CC, 0x5CAD1C, 0x5D4D98):
        g.ok(f"Z0,{stop:x},4")
    rows = []
    cases = []
    for start, main in [(0x1844, 0x9B0), (0x18B0, 0xA1C)]:
        cases.extend(
            [
                (1, start, False, 100, 100),
                (2, main, False, 100, 100),
                (2, main, True, 100, 80),
                (2, main, True, 21, 1),
                (2, main, True, 20, 5),
                (2, main, True, 6, 5),
                (2, main, True, 5, 5),
                (2, main, True, 1, 1),
            ]
        )
    if sys.argv[3:] == ["--chain"]:
        cases = [
            (4, main, True, value, want)
            for main in range(0x23E0, 0x2819, 108)
            for value, want in [(80, 60), (20, 5)]
        ]
    if sys.argv[3:] == ["--finish"]:
        cases = [
            (3, main, True, value, value)
            for main in range(0x2EF0, 0x3179, 108)
            for value in [60, 20]
        ]
    for phase, row, pending, value, want in cases:
        g.word(owner + 352, phase)
        at = 0x7800000 + row
        g.word(owner + 428, at)
        g.word(owner + 500, u(at))
        g.word(owner + 504, u(at + 12))
        g.write(owner + 456, bytes([int(pending)]))
        g.word(hp + 44, value)
        go(0x5D3768, owner, body, ctl, stop_at=0x5CAD1C if pending else 0x5D38CC)
        if pending:
            assert u(cache + 28) == u(at + 12) and int(g.cmd("p43"), 16) == 0x5D3BE8
            g.ok("P40=00000000005d3be8")
            g.cmd("c")
        if value > want:
            assert int(g.cmd("p40"), 16) == 0x5D4D98
            assert int(g.cmd("p4"), 16) == body and int(g.cmd("p5"), 16) == value - want
            g.ok("z0,5d4d98,4")
            g.cmd("c")
            g.ok("Z0,5d4d98,4")
        assert int(g.cmd("p40"), 16) == 0x5D38CC, (row, value, g.cmd("p40"))
        assert g.read(owner + 456, 1) == bytes(1)
        assert u(hp + 44) == want and u(owner + 412) == 0
        rows.append(
            dict(row=hex(row), phase=phase, pending=pending, before=value, after=u(hp + 44))
        )
    return rows


if __name__ == "__main__":
    if len(sys.argv) != 3 and sys.argv[3:] not in (["--chain"], ["--finish"]):
        raise SystemExit(__doc__)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        raise SystemExit("qemu-system-ppc64 required")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
