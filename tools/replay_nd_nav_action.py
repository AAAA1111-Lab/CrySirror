#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run the BCAS20097 pathfinder action-link gates and score on the user's ELF.

Narrow original blocks only. Nav/actor setup, node distances, binding,
and action availability are controlled inputs, not a live route sample.
The default is the class 6 courtyard vault. Pass --flynn-drop ai.bin
for the class 3 rooftop link, --flynn-climb ai.bin for the bell tower
or --flynn-tower ai.bin for the later entrance (both class 4).
Distances are controls, not measurements of any placement.
"""
import json
from pathlib import Path
import shutil
import struct
import sys
from replay_nd_message_button import run


def probe(g, u, go, kind=6):
    nav, ap, prev, dst = [0x2310000 + i * 0x10000 for i in range(4)]
    toc = u(0xE101FC)
    assert u(toc - 32424) == 0x41200000 and u(toc - 32704) == 0

    def reg(r, val):
        g.ok(f"P{r:x}={val:016x}")

    def sample(start, end):
        g.ok(f"Z0,{end:x},4")
        try:
            go(start, stop_at=end)
        finally:
            g.ok(f"z0,{end:x},4")

    def f32(addr, val):
        g.write(addr, struct.pack(">f", val))

    reg(19, nav)
    reg(22, 7)
    g.word(ap + 4, 0xAC710201)
    g.word(ap + 124, 0)
    g.word(ap + 244, kind << 24)
    allow = 1 << kind
    results = {"admission": {}, "cost": {}}
    for label, mask, flags, entry, exit_, visited, expected in [
        ("active", allow, 0, 1, 1, 0, 1),
        ("class-excluded", allow - 1, 0, 1, 1, 0, 0),
        ("disabled", allow, 1 << 31, 1, 1, 0, 0),
        ("no-entry", allow, 0, 0, 1, 0, 0),
        ("no-exit", allow, 0, 1, 0, 0, 0),
        ("visited", allow, 0, 1, 1, 7, 0),
    ]:
        g.word(nav + 24, mask)
        g.word(ap + 140, flags)
        g.word(ap + 272, entry)
        g.word(ap + 320, exit_)
        g.word(ap + 280, visited)
        reg(9, ap)
        reg(21, 0)
        sample(0x2AF374, 0x2AF428)
        got = int(g.cmd("p15"), 16)
        assert got == expected, (label, expected, got)
        if got:
            assert u(0x2020110) == ap + 256
        results["admission"][label] = got
    reg(24, prev)
    reg(30, toc)
    reg(31, dst)
    g.word(nav + 28, 0)
    f32(nav + 8832, 0.)
    g.word(dst + 40, ap)
    # The system guest exposes GPRs but not individual FPRs via GDB.
    # Use lfs f1,0(r3); lfs f29,4(r3); blr and stfs f30,8(r3); blr in scratch RAM.
    data = 0x2340100
    for i, inst in enumerate((0xC0230000, 0xC3A30004, 0x4E800020, 0xD3C30008, 0x4E800020)):
        g.word(0x2000200 + i * 4, inst)
    scores = [
        ("authored-entry", -5., 0, 0.),
        ("default-entry", 2., 0, 3.80633),
        ("occupied-entry", -5., 1 << 30, 6.80633),
        ("crossing", -5., 0, .409),
    ]
    if kind != 6:
        scores = [(f"installed-class-{kind}", 0., 0, 1.80633)]
    for label, bias, flags, expected in scores:
        f32(ap + 240, bias)
        f32(prev + 28, 0.)
        g.word(ap + 140, flags)
        f32(data, 5.409 if label == "crossing" else 1.80633)
        f32(data + 4, 1.)
        go(0x2000200, data)
        sample(0x2AF584, 0x2AF5EC)
        go(0x200020C, data)
        got = struct.unpack(">f", g.read(data + 8, 4))[0]
        assert abs(got - expected) < .00001, (label, expected, got)
        results["cost"][label] = got
    return results


def action_kind(mode, ai):
    row, clip, kind = {
        "--flynn-drop": (0x12C98, 0xDC2665D3, 3),
        "--flynn-climb": (0x132EC, 0xF54EF362, 4),
        "--flynn-tower": (0x13508, 0xB394B743, 4),
    }[mode]
    # ai.bin entries carry the class at +08, nominal cost at +0C and
    # animation SID at +28; no relocation is required for these fields.
    if struct.unpack_from(">IIf24xI", ai, row + 4) != (clip, kind, 0., clip):
        raise ValueError("unexpected BCAS20097 traversal definition")
    return kind


if __name__ == "__main__":
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu or not (len(sys.argv) == 2 or
                        len(sys.argv) == 4 and sys.argv[2] in ("--flynn-drop", "--flynn-climb", "--flynn-tower")):
        raise SystemExit("Usage: replay_nd_nav_action.py EBOOT.elf [--flynn-drop|--flynn-climb|--flynn-tower ai.bin] (requires qemu-system-ppc64)")
    kind = 6 if len(sys.argv) == 2 else action_kind(sys.argv[2], Path(sys.argv[3]).read_bytes())
    print(json.dumps(run(Path(sys.argv[1]), qemu, lambda g, u, e: probe(g, u, e, kind))))
