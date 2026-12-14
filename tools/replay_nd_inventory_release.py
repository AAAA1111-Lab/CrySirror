#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 offline item ownership check. Runs the Soldier's normal
single-entry inventory path, not a whole death sequence or physics step.
Also checks the original count loader on the installed placement and
controlled inputs. Owner state, definition, inventory and flags are supplied.
Stops before count generation, scene activation or collection.
No retail files written or embedded."""
import argparse, json, shutil
from pathlib import Path
from struct import pack, unpack
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked
from audit_nd_particle_post import PAK
from struct import unpack_from


def probe(g, u, go, p):
    def put(a, *v):
        g.write(a, pack(f">{len(v)}I", *v))

    actor, inventory, slot, prop = 0x2200000, 0x2210000, 0x2220000, 0x2230000
    vt = 0xD677D8
    assert [u(u(vt + i)) for i in (0x130, 0x1BC, 0x234)] == [
        0x1B672C,
        0x1BD7C0,
        0x1BD550,
    ]
    put(actor, vt)
    put(actor + 288, 0x2240000)
    put(actor + 5352, 0x2250000)
    put(actor + 9808, inventory, 1)
    put(slot, prop)
    put(prop + 56, 42)
    results = {}
    # 1CF7A8 passes actor+6068 to 1E34B0. Relocate only the property
    # keys and integer values used by 1E3C20..1E3CC0. No pointer in
    # this controlled memory map references game-owned memory.
    base, wrapper, placement, table = 0x2260000, 0x2270000, 0x2280000, 0x2290000
    rows = p.u32(0x20110 + 68)
    keys = [
        unpack_from(">II", p.b, p.u32(rows) + i * 8) for i in range(p.u32(rows + 4))
    ]
    assert len(keys) == 18 and not {0xA126BC5F, 0x3F9A9760}.intersection(
        k for k, _ in keys
    )
    aux = p.u32(p.u32(dict(keys)[0x54511CC6] + 4))
    put(wrapper + 36, placement)
    put(placement + 68, table)
    put(base, 0)
    params = {}
    for label, testkeys, want in [
        ("installed", keys, -1),
        ("override", sorted(keys + [(0xA126BC5F, 0)]), 7),
        ("wrong-type", sorted(keys + [(0xA126BC5F, 0)]), -1),
    ]:
        put(table, table + 16, len(testkeys))
        for i, (k, v) in enumerate(testkeys):
            row = table + 0x1000 + 16 * i
            put(table + 16 + i * 8, k, row)
            ty = p.u32(v) if v else (4 if label == "wrong-type" else 1) << 16
            put(row, ty, row + 8, p.u32(p.u32(v + 4)) if v and ty >> 16 == 1 else 7)
        g.ok(f"P1b={wrapper:016x}")
        g.ok(f"P1c={actor+6068:016x}")
        g.ok(f"P8={placement:016x}")
        g.ok("Z0,1e3cc4,4")
        try:
            go(0x1E3C20, base, stop_at=0x1E3CC4)
        finally:
            g.ok("z0,1e3cc4,4")
        count = unpack(">h", g.read(actor + 6190, 2))[0]
        assert count == want and g.read(actor + 6188, 1)[0] == aux
        params[label] = count
    results["property"] = params
    for name, flags, keys, stamp, count, stop in (
        ("default", 0, 1, 42, -1, 0x1BD540),
        ("explicit", 0, 1, 42, 7, 0x1BD144),
        ("zero", 0, 1, 42, 0, 0x1BD144),
        ("veto", 1 << 34, 1, 42, 7, 0x1BCC48),
        ("stale", 0, 1, 43, 7, 0x1BCC48),
        ("wrong-slot", 0, 3, 42, 7, 0x1BCC48),
    ):
        put(inventory, slot, stamp, keys, 0, 0x01000000)
        g.write(actor + 6232, pack(">Q", flags))
        g.write(actor + 6190, pack(">h", count))
        g.write(prop + 802, b"\0")
        g.write(prop + 480, b"\x33" * 16)
        put(prop + 552, 0)
        g.ok(f"Z0,{stop:x},4")
        try:
            go(0x1BCB18, actor, stop_at=stop)
        finally:
            g.ok(f"z0,{stop:x},4")
        entry = u(inventory)
        release = entry == 0
        mark = g.read(prop + 802, 1)[0]
        initial = g.read(prop + 480, 16) == bytes(16)
        t = unpack(">f", g.read(prop + 552, 4))[0]
        assert release == (stop != 0x1BCC48) and release == initial == bool(mark)
        assert bool(t) == release and (not release or abs(t - 0.1) < 1e-6)
        result = dict(removed=release, flag=mark, cleared=initial, parameter=t)
        if release:
            assert int(g.cmd("p3"), 16) == prop
            result.update(
                call="86f840" if count < 0 else "872d14", value=int(g.cmd("p4"), 16)
            )
            assert result["value"] == max(0, count)
        results[name] = result
    return results


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("placement", type=Path)
    args = p.parse_args()
    checked(
        args.placement,
        "b2ba8c133fcf881f37a90f0747be2b522250ff8cf7a5e706faf39f6a97fb2075",
    )
    placement = PAK(args.placement)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        p.error("qemu-system-ppc64 not found")
    print(
        json.dumps(
            run(args.elf, qemu, lambda g, u, go: probe(g, u, go, placement)), indent=2
        )
    )
