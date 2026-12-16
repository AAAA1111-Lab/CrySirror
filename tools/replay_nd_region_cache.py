#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: compare player and camera trigger transitions in isolated PPU RAM.

Pass EBOOT.elf and museum-courtyard-2-ingame10.pak. 110CD0 prepares the
actual face matrices. Supply a one-element grid, a live level and either
a player or a camera category, recording both tag and event callbacks in
place of running the scene scripts. Camera uses the same shape as a
control; this is not a claim that this level assigned it to the camera.
"""
import argparse
import json
from pathlib import Path
import shutil
from struct import pack, unpack

from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, execute, pak, camera):
    def emit(address, *values):
        g.write(address, pack(f">{len(values)}I", *values))

    region, shape, level = 0x2350000, 0x2351000, 0x2352000
    prev, now, cache, node = 0x2353000, 0x2353100, 0x2354000, 0x2354100
    actor, shim, table = 0x2355000, 0x2008000, 0x2370000
    at = 0x4B7D0
    assert pak.u32(at + 4) == 0xBD0C2909 and pak.u32(at + 24) == at + 48
    assert pak.u32(at + 16) == 0 and pak.u32(at + 60) == 0x10006
    g.write(region, pak.b[at:at + 48])
    g.word(region + 12, 0)
    g.word(region + 24, shape)
    g.word(region + 28, 0)
    g.write(shape, pak.b[at + 48:at + 48 + 16 + 112 * 6])
    g.word(shape, 0)
    emit(0x910094, 0x3C600236, 0x4E800020)  # scratch allocator
    execute(0x110CD0, region, level)
    g.word(level + 0x494, 123)
    assert u(region + 20) == level

    key = 0x7F9F90DF if camera else 0xCDE4B742
    toc = u(0xE0FF54)
    g.word(u(toc - 32720) + 0x5A44, 1)
    g.word(u(toc - 32724), table + 0x100)
    emit(table, table + 8, 1, region)
    emit(0xB5CE8, 0x3C600237, 0x4E800020)  # supplied grid candidates only
    emit(cache, 0, key, 0x80000000, cache + 12, cache + 12, 0, 0, node, node)
    emit(node, cache + 28, cache + 28, 0, 0, 0)
    g.word(actor + 76, key)
    # 115690/1155CC/115500 dispatch through two separate interfaces.
    # Retain event ID, region, sender, tag, and both invocation counts.
    emit(0x115424, 0x3D800237, 0x906C0010, 0x908C0014, 0x90AC0018,
         0x816C001C, 0x396B0001, 0x916C001C, 0x4E800020)
    emit(0x110AD0, 0x3D800237, 0x90AC0020, 0x816C0024, 0x396B0001, 0x916C0024, 0x4E800020)
    # Load the caller's own float arguments from its TOC block.
    if camera:
        owner = u(0xE10304)  # 35C788
        assert u(owner - 32752) == 0
        emit(shim, 0xC0298010, 0x48000000 | ((0x1185E8 - shim - 4) & 0x3FFFFFC))
    else:
        owner = u(0xE105A8)  # 577220..577228
        assert (u(owner - 32760), u(owner - 32556)) == (0, 0x3C23D70A)
        emit(shim, 0xC0298008, 0xC04980D4, 0x48000000 | ((0x1180F0 - shim - 8) & 0x3FFFFFC))

    events = {"-": (0, 0), "E": (0x26919B57, 0x1157C38C),
              "I": (0xFD1C5374, 0xF131B5E1), "X": (0x0F17AEA1, 0x5B4BFB24)}
    expected = "-EIX--EIX-" if camera else "-EIIX-EIX-"
    out = []
    xyz = (-202., 9., 57.)
    heights = (9., 9.71, 10., 9.702, 9.696, 9.702, 9.71, 9.72, 9., 9.)
    for h, state in zip(heights, expected):
        g.write(prev, pack(">4f", *xyz, 1))
        xyz = (-202., h, 57.)
        g.write(now, pack(">4f", *xyz, 1))
        g.write(table + 16, bytes(24))
        g.ok(f"P9={owner:016x}")
        if camera:
            execute(shim, cache, now, 0, 0)
        else:
            execute(shim, cache, prev, now, 0, 0, actor)
        event, address, sender, count, tag, calls = unpack(">6I", g.read(table + 16, 24))
        assert count == calls == int(state != "-")
        assert (event, tag) == events[state]
        if count:
            assert address == region and sender == key
        assert (u(cache + 12) == node) == (state in "EI")
        out.append(dict(y=h, event=hex(event), tag=hex(tag), retained=u(cache + 12) == node))
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("placement", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found")
    checked(args.placement, "794fcd1db9f6afa8eec3c324dda3e4b2c1d272d86a907fa84fffdcf045867439")
    pak = PAK(args.placement)
    results = {}
    for name in ("player", "camera"):
        results[name] = run(args.elf, args.qemu,
                            lambda g, u, execute: probe(g, u, execute, pak, name == "camera"))
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
