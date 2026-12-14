#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise the BCAS20097 BasicJump pad sample and GroundLanding selector.

The owner's stock, hash-checked ELF runs offline.  The first fragment supplies
a synthetic owning controller, skips arbitration and models a pre-jump update
with no special landing. The second supplies actor velocity, cached pad and
state, stubbing actor access, contact notification, allocation and animation
queue. It checks which request is constructed, NOT movement or world contacts.
"""
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
from struct import pack, unpack
from pathlib import Path
from sys import argv
import json
import shutil


def choose_landing(g, u, execute):
    ctl, actor, out, s = 0x2112000, 0x2114000, 0x2116000, 0x2118000
    g.word(ctl + 172, actor)
    assert u(u(0xD83088 + 8)) == 0x6F54F0
    assert u(u(0xE106DC) - 32576) == 0xC0A00000
    g.word(s, 0xC0230000)  # lfs f1,0(r3)
    g.word(s + 4, 0x48000000 | ((0x6F54F0 - s - 4) & 0x3FFFFFC))
    stages = [0x6F5530, 0x6F5544, 0x6F5550, 0x6F555C, 0x6F5568]
    for b in [*stages, 0xD78B0, 0x910630]:
        g.ok(f"Z0,{b:x},4")

    def cont(addr, ret):
        g.ok(f"P3={ret:016x}")
        g.ok(f"P40={addr:016x}")
        g.cmd("c")
        return int(g.cmd("p40"), 16)

    rows = []
    for state in [
        "jump-long",
        "free-rope^jump-long-mid",
        "free-rope^jump-long-180-mid",
        "ledge-overhead-swing-jump^fall",
    ]:
        for h in (0.0, 1.0):
            for vy in (0.0, -4.99, -5.0, -5.01, -11.0):
                g.write(actor + 576, pack(">4f", 6.0, vy, -4.0, 0.0))
                g.write(s + 16, pack(">f", h))
                execute(s, s + 16, ctl, stop_at=stages[0])
                for i, pc in enumerate(stages):
                    if i == 1:
                        assert int(g.cmd("p3"), 16) == actor + 512
                    if i + 1 == len(stages):
                        break
                    assert cont(pc + 4, actor) == stages[i + 1]
                assert cont(pc + 4, sid(state)) == 0xD78B0
                layer = int(g.cmd("p4"), 16)
                assert (
                    cont(int(g.cmd("p43"), 16), 0) == 0x910630
                    and int(g.cmd("p3"), 16) == 28
                )
                assert cont(int(g.cmd("p43"), 16), out) == 0x910630
                rows.append(
                    [
                        state,
                        h,
                        vy,
                        layer,
                        f"{u(out+4):08x}",
                        int.from_bytes(g.read(out + 24, 1), "big"),
                    ]
                )
    return rows


def sample_pad(g, u, execute):
    ctl, actor, obj, owner, clock = (
        0x2112000,
        0x2114000,
        0x2116000,
        0x2118000,
        0x2119000,
    )
    pad = u(u(0xE106D8) - 32388)
    assert pad == 0xE60A94
    g.word(owner + 4, actor)
    g.word(actor + 6432, ctl)
    g.word(ctl + 172, actor)
    g.word(ctl + 184, obj)
    g.word(ctl, 0xD82EE8)
    g.word(obj, 0xD80A68)
    for b in [0x6F1358, 0x6EFF04, 0x6C7AE8, 0x6C7B8C, 0x6C7BB4, 0x6C7BC4, 0x6C7DEC]:
        g.ok(f"Z0,{b:x},4")

    def cont(addr, expect, ret=None):
        if ret is not None:
            g.ok(f"P3={ret:016x}")
        g.ok(f"P40={addr:016x}")
        g.cmd("c")
        at = int(g.cmd("p40"), 16)
        assert at == expect, (hex(at), hex(expect))

    def fl(a):
        return unpack(">f", g.read(a, 4))[0]

    rows = []
    for xy in [
        (0.0, 0.0),
        (0.0, 0.5),
        (0.3, 0.4),
        (0.501, 0.0),
        (0.0, 0.75),
        (0.0, 1.0),
        (0.6, 0.8),
    ]:
        g.write(pad + 72, pack(">4f", *xy, 0.0, 0.0))
        g.word(obj + 100, 0xDEADBEEF)
        g.word(obj + 32, 0)
        execute(0x6F12D8, owner, stop_at=0x6F1358)
        # r31 supplied from actor load at 6F134C; f31 from the real radial length.
        g.ok("Z0,6f1360,4")
        cont(0x6F135C, 0x6F1360)
        g.ok("z0,6f1360,4")
        cont(0x6F14F4, 0x6EFF04)
        cont(0x6EFF0C, 0x6C7AE8, clock)
        cont(0x6C7B70, 0x6C7B8C)
        # pre-jump animation, no alternative receiver selected: 6C7DD4 -> 6C7BB8
        cont(0x6C7B94, 0x6C7BB4, sid("run-jump-long"))
        cont(0x6C7DD4, 0x6C7BC4)
        rows.append([*xy, fl(ctl + 188), fl(obj + 100)])
    return rows


def main():
    elf = Path(argv[1])
    qemu = shutil.which("qemu-system-ppc64")
    axes = run(elf, qemu, sample_pad)
    for x, y, control, captured in axes:
        assert captured == control
        assert abs(control - max(0.0, 2.0 * ((x * x + y * y) ** 0.5 - 0.5))) < 1e-6
    selections = run(elf, qemu, choose_landing)
    for name, drive, vy, layer, entry, flag in selections:
        rope = name.startswith("free-rope^")
        if rope:
            request = "jump-long-land-idle-no-stumble"
        elif drive:
            request = "jump-long-land-run-hard" if vy <= -5.0 else "jump-long-land-run"
        else:
            request = "jump-long-land-idle" if vy <= -5.0 else "jump-long-land-idle-med"
        assert layer == (2 if drive and not rope else 1)
        assert int(entry, 16) == sid(request)
        assert bool(flag) == (name == "ledge-overhead-swing-jump^fall")
    print(json.dumps({"axes": axes, "selections": selections}, indent=2))


if __name__ == "__main__":
    main()
