#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 ordinary grip vs lateral controller, offline in supplied PPC RAM.

EBOOT.elf and actor27.psarc's wrk-passenger-car-seat-c/d.pak come from
the owner. Supply optional P203 matched-2 trace to use its two resolved
world frames. A frame uses just ONE tick's normals, anchored at the seam;
never join an endpoint from frame N to a neighbor from N+1. This tests
neutral input routing, facing, then (independently) the already active
type-2 grip resolver, not a console session or a jump target decision.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_particle_post import PAK
from replay_nd_ledge_corner import support_rows
from replay_nd_ledge_input import add, cross, dot, mul, normalize, sub
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def pair(path, key):
    checked(
        path,
        {
            "c": "0b7e260fd6c1be70900d36a7b52afec0c5e9aa0958fb6ce60634f29e2dcb438d",
            "d": "f578130c1503f43985229b4d9e2c4f921c7856e3c1acd34beac47f4e5b1c33e4",
        }[key],
    )
    data = PAK(path)
    candidates = []
    for col in data.items["COLLISION_DATA_FOREGROUND"]:
        assert data.u32(col) == 0x1001
        for i in range(data.u32(col + 4)):
            entry = data.u32(data.u32(col + 8) + 4 * i)
            wrapper = data.u32(entry + 40)
            if data.u32(wrapper + 4) and data.u32(wrapper + 16):
                db = data.u32(wrapper + 16)
                if data.u32(db + 4) >= 2:
                    candidates.append(data.u32(db))
    (base,) = candidates
    rails = []
    for i in (0, 1):
        row = unpack_from(">12f8x4H", data.b, base + 64 * i)
        e = (row[:3], row[3:6], row[6:9], row[9:12], *row[12:])
        assert e[4:6] == ((65535, 1) if i == 0 else (0, 65535)) and e[7] == i
        rails.append(e)
    assert math.dist(rails[0][1], rails[1][0]) < 2.0e-6
    return rails


def placed(rails, measurement, index):
    # The two orthogonal normals define the rigid basis. Recompute the
    # measured endpoints and check the signs independently before using it
    # for the unreported neighbor.
    tick, flags, p, q, top, wall = measurement
    a, b, n, m, _, _, f, _ = rails[index]
    assert flags == f

    def basis(x, y):
        z = normalize(cross(x, y))
        return normalize(x), normalize(cross(z, x)), z

    local, world = basis(n, m), basis(top, wall)

    def rot(v):
        coeff = [dot(v, e) for e in local]
        return tuple(dot(row, coeff) for row in zip(*world))

    def point(x):
        return add(p, rot(sub(x, a)))

    assert math.dist(point(b), q) < 4.0e-6 and math.dist(rot(m), wall) < 4.0e-6
    return [(point(x), point(y), rot(w), rot(z), *links) for x, y, w, z, *links in rails]


def fixture(g, u, execute, cases):
    sp = 0x2020000
    ctl, out, data = 0x2450000, 0x2451000, 0x2452000
    src, dst, ap = sp + 148, sp + 124, sp + 224
    toc = u(0xE105B8)
    assert u(toc - 31540) == 0x3EB33333 and u(toc - 32152) == 0x3D4CCCCD
    assert u(u(0xD74738 + 0x64)) == 0x59086C
    assert u(u(0xD74738 + 0x20)) == 0x58EA0C and u(u(0xD74928 + 0x14)) == 0x59CC48
    actor = 0x2480000

    def put(reg, value):
        g.ok(f"P{reg:x}={value:016x}")

    for stop in (0x5A1564, 0x5A1214, 0x59CF90, 0x59CFAC):
        g.ok(f"Z0,{stop:x},4")
    # Amount at +7816 has already been mapped. The larger case only
    # proves fall-through, not the later decision to start a shuffle.
    for amount, stop in ((0.0, 0x5A1564), (0.006, 0x5A1214)):
        g.write(actor + 7816, pack(">f", amount))
        put(25, actor)
        put(30, toc)
        execute(0x5A11F8, stop_at=stop)
    # As in replay_nd_linked_grip: substitute only the clock in 59086C.
    g.write(0x46938, pack(">III", 0x3D200235, 0xC0290000, 0x4E800020))
    g.write(0x2350000, pack(">f", 0.016))
    g.write(0xF504DC, b"\1")

    def write_rail(row):
        p, q, n, m, prev, nxt, flags, idx = row
        # World-resolved points: no second actor transform or object lookup.
        g.write(data + idx * 64, pack(">12f8x4H", *p, *q, *n, *m, prev, nxt, flags & ~0x2000, idx))

    def pos():
        return unpack(">3f", g.read(ap, 12))

    def resolve(point):
        # 59CF8C calls 59AA48 with (clamp=1, other flags=0),
        # then 509B90 with v2=the projected point, r5=resolved edge.
        g.write(src, pack(">3I", data, 0, 0))
        g.write(dst, bytes(12))
        g.write(ap, pack(">3ff4f", *point, 1.0, 0.0, 0.0, 0.0, 0.0))
        put(29, dst)
        put(27, 224)
        execute(0x59CF8C, dst, src, ap, 1, 0, 0, stop_at=0x59CF90)
        first = pos()
        g.ok("z0,59cf90,4")
        g.cmd("c")
        g.ok("Z0,59cf90,4")
        assert int(g.cmd("p40"), 16) == 0x59CFAC
        return (u(dst) - data) // 64, first, pos()

    results = {}
    for key, (left, right) in cases.items():
        write_rail(left)
        write_rail(right)
        p, q, n, m = left[:4]
        along = normalize(sub(q, p))

        def flat(v):
            return normalize((v[0], 0.0, v[2]))

        cosine = dot(flat(m), flat(right[3]))
        assert cosine < 0.35
        g.write(src, pack(">3I", data, 0, 0))
        g.write(ctl + 176, bytes(16))
        tr = pack(">8f", *q, 0.0, 0.0, 0.0, 0.0, 1.0)
        execute(0x59086C, out, ctl, src, 0, *unpack(">4Q", tr))
        assert g.read(out, 16) == tr[:16] and u(src) == data
        rows = []
        for delta in (-0.15, -0.050609, 0.0, 2**-22, 0.01):
            handle, a, b = resolve(add(q, mul(along, delta)))
            assert handle == 0
            assert math.dist(a, add(q, mul(along, min(delta, 0.0)))) < 4e-6
            assert math.dist(b, add(q, mul(along, min(delta, -0.1)))) < 4e-6
            rows.append([delta, handle, round(math.dist(a, q), 6), round(math.dist(b, q), 6)])
        # The *same* link and flags but a flat continuation.
        write_rail((q, add(q, mul(along, 0.24)), n, m, *right[4:]))
        target = add(q, mul(along, 0.01))
        handle, a, b = resolve(target)
        assert handle == 1 and max(math.dist(target, x) for x in (a, b)) < 4.0e-6
        results[key] = dict(cosine=round(cosine, 7), corner=rows, straight=handle)
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument(
        "seats", type=Path, help="Directory containing the two installed seat packages"
    )
    parser.add_argument("--trace", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    cases = {}
    for key, tick, idx in (("c", 19596, 1), ("d", 18725, 0)):
        # A seat in actor local space is NOT world up. Use the measured
        # basis; with no trace rotate it into its own upright test frame.
        rails = pair(args.seats / f"wrk-passenger-car-seat-{key}.pak", key)
        p, q, n, m, *_ = rails[0]
        measurement = (
            0,
            rails[0][6],
            (0.0, 0.0, 0.0),
            (math.dist(p, q), 0.0, 0.0),
            (0.0, 1.0, 0.0),
            (0.0, 0.0, 1.0),
        )
        if dot(cross(n, m), sub(q, p)) < 0:
            measurement = (*measurement[:5], (0.0, 0.0, -1.0))
        cases[key] = placed(rails, measurement, 0)
        if args.trace:
            (frame,) = support_rows(args.trace, [tick])
            cases[f"{key}-T{tick}"] = placed(rails, frame, idx)
    print(json.dumps(run(args.elf, args.qemu, lambda *a: fixture(*a, cases)), indent=2))
