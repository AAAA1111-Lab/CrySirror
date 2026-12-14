#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: SimpleActor parent binding vs. explicit AP ownership.

Supply the three local originals. No game data is packaged.
The actor, controller list and chosen phase are controlled fixtures, not
recorded console memory. Use the real actor dispatch and the disc clip;
stop at the root write before external physics, or the no-write branch.
Separately supply the parent's authored pose at 6.672 s to its binding.
This deliberately does not simulate physics, input or a level scheduler.
"""
import argparse
import json
import shutil
import math
from pathlib import Path
from struct import pack, unpack
from replay_nd_message_button import run
from replay_nd_bar_hand_landing import original_channels
from replay_nd_shimmy_stop import checked
from audit_nd_particle_post import PAK


def probe(g, u, execute, pkg, fgpak):
    phase = 0.6672
    read = lambda k: int(g.cmd("p%x" % k), 16)

    def call(pc, *args, stop=0x2000100):
        execute(pc, *args, stop_at=stop)
        return read(3) & 0xFFFFFFFF

    name = "shift-03-door"
    n = "shift-03-car-b"
    _, car, _ = original_channels(g, execute, pkg, [n])

    def compose(a, b):
        x, y, z = 0x22C0000, 0x22C0100, 0x22C0200
        g.write(x, pack(">8f", *a))
        g.write(y, pack(">8f", *b))
        call(0x1CF54, z, x, y)
        return unpack(">8f", g.read(z, 32))

    def pose(key, t):
        s = car(n, key, t)
        return (*s[8:11], 1, *s[4:8])

    def inv(a):
        return compose(
            [0, 0, 0, 1, *[-f for f in a[4:7]], a[7]],
            [-a[0], -a[1], -a[2], 1, 0, 0, 0, 1],
        )

    car_now = compose(
        inv(compose(pose(0x76655CC5, 0), pose(0xEB87513F, 0))), pose(0x76655CC5, phase)
    )

    def placed(at):
        t = unpack(">8f", fgpak.b[at : at + 32])
        return (*t[:3], 1, *t[4:])

    car_birth = placed(0x19320)
    local = placed(0x1D9E0)
    # Synthetic registered rigid handle. 0x2978C stores the relative frame at birth.
    parent_body = 0x22C0800
    index = u(u(0xE10394) - 32768)
    g.word(index + 4, parent_body)
    g.word(parent_body + 72, 1)
    g.write(parent_body + 76, pack(">H", 1))
    expected = compose(car_now, local)
    result = dict(
        phase=phase, car=car_now[:3], authored_child=expected[:3], outcomes=[]
    )
    original_channels(g, execute, pkg, [name])
    pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
    (at,) = (
        p
        for p in pkg.items["ANIM"]
        if pkg.text(max(x for x in pages if x <= p) + pkg.u32(p - 28)) == name
    )
    # 0x2EAC18 must resolve this symbol to the genuine entry, not a mock sampler.
    sym = 0xF88FF54A
    entry = 0x2500000 + at - 32
    bank = pkg.u32(at + 20)
    hier = pkg.u32(pkg.u32(at + 8) + 4)
    model, ctrl, actor, table, cell, req, loc, opt, node, fg, output = [
        0x2110000 + 0x2000 * j for j in range(11)
    ]
    g.word(model + 172 + 84, bank)
    g.word(model + 172 + 88, hier)
    # SimpleActor virtual table registered in 0x160688. Use its actual events and update.
    g.word(actor + 292, model)
    g.word(actor, 0xD64D58)
    g.word(actor + 344, fg)
    count = u(u(0xE10260) - 32768)
    tbl = u(u(0xE10260) - 32764)
    g.word(count, 1)
    g.word(tbl, bank)
    g.word(tbl + 4, table)
    g.word(table + 16, 1)
    g.word(table + 20, sym)
    g.word(table + 24, cell)
    g.word(cell, entry)
    assert call(0x2EAC18, model + 172, sym) == entry
    g.word(model + 8, ctrl)
    g.word(model + 152, 1)
    for mode in [0, 1]:
        # One prepared controller/node (not a substitute for animation dispatch).
        g.write(ctrl, bytes(256))
        g.write(node, bytes(256))
        g.write(req, bytes(208))
        g.write(opt, bytes(128))
        g.write(fg, bytes(128))
        g.write(ctrl + 48, b"\x01")
        g.word(ctrl + 4, 1)
        g.word(ctrl + 8, model + 172)
        g.word(ctrl + 12, 1933168780)
        for k in [4, 8]:
            g.word(ctrl + 48 + k, ctrl + 48)
            g.word(ctrl + 64 + k, node)
            g.word(node + k, ctrl + 64)
        g.word(node + 108, model + 172)
        assert call(0x2D2C38, model, 1933168780) == ctrl
        g.write(actor + 144, bytes(80))
        g.write(parent_body, pack(">8f", *car_birth))
        g.write(output, pack(">8f", *compose(car_birth, local)))
        call(0x29CCC, actor + 144, output, 0)
        call(0x2978C, actor + 144, parent_body)
        assert call(0x39D338, actor + 152) == parent_body
        call(0x7C0FB8, req)
        g.word(req, sym)
        if mode:
            g.write(output, pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1))
            call(0x29CCC, output + 192, output, 0)
            call(0x7C0B58, req, output + 192)
        # ss-train-wreck wrapper: foreground flag event -1 before animate.
        flag, ptr = opt + 512, opt + 704
        g.word(flag, 0x44CD74F9)
        g.word(flag + 32, ptr)
        g.word(ptr, 0xFFFFFFFF)
        g.write(flag + 36, pack(">H", 1))
        call(u(u(u(actor) + 0x1C)), actor, flag)
        assert u(fg + 36) == 0x10000000
        active = call(0x7C17E8, req, loc, actor, 0)
        call(0x29B6C, output, loc)
        row = dict(
            locator=bool(mode),
            ap=active,
            computed_frame=unpack(">3f", g.read(output, 12)),
        )
        assert active == mode
        event, ptr = opt + 256, opt + 416
        g.word(event, 0x09A3F435)
        g.word(event + 32, ptr)
        g.word(ptr, req)
        g.write(event + 36, pack(">H", 1))
        # Select the measured phase as input. This is not an elapsed-time test.
        g.write(req + 28, pack(">f", phase))
        g.ok("Z0,163118,4")
        call(u(u(u(actor) + 0x1C)), actor, event, stop=0x163118)
        g.ok("z0,163118,4")
        selected = call(0x2DD280, ctrl)
        assert selected == node
        assert call(0x2DC308, node) == mode
        row.update(
            flags=hex(u(node + 96)), phase=unpack(">f", g.read(node + 116, 4))[0]
        )
        assert u(fg + 36) == 0x10000000
        for a in (0x162750, 0xF4BB4):
            g.ok(f"Z0,{a:x},4")
        call(u(u(u(actor) + 0x80)), actor, stop=(0xF4BB4 if mode else 0x162750))
        row["stop"] = hex(read(64))
        if mode:
            row["root_write"] = unpack(">3f", g.read(read(4), 12))
        else:
            row["root_write"] = None
            g.write(parent_body, pack(">8f", *car_now))
            call(0x29B6C, output, actor + 144)
            body = unpack(">8f", g.read(output, 32))
            row.update(carried=body[:3], error=math.dist(body[:3], expected[:3]))
            assert math.dist(body, expected) < 0.00005
        result["outcomes"].append(row)
        for a in (0x162750, 0xF4BB4):
            g.ok(f"z0,{a:x},4")

    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("animation", type=Path, help="anim-train-wreck-climb.pak")
    parser.add_argument(
        "foreground", type=Path, help="train-wreck-climb-fg-ingame10.pak"
    )
    args = parser.parse_args()
    checked(
        args.animation,
        "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79",
    )
    checked(
        args.foreground,
        "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc",
    )
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    results = run(
        args.elf,
        qemu,
        lambda g, u, execute: probe(
            g, u, execute, PAK(args.animation), PAK(args.foreground)
        ),
    )
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
