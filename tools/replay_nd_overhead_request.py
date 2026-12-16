#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check BCAS20097's overhead-swing request and ledge blend in isolation.

The owner supplies the original, hash-checked ELF. Synthetic aligned stick,
enabled ability, local opposing edges and supplied scene-test results. This
checks the decision and 16ms filter, not masks or live console timing.
"""
import argparse
import json
import math
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run


def probe(g, u, execute, courtyard=None):
    ctl, frame, ref, refs, edge = 0x2340000, 0x2341000, 0x2342000, 0x2343000, 0x2344000
    actor, pad, out, rays = 0x2351000, 0x2352000, 0x2360000, 0x2390100
    blr = 0x4E800020

    def code(pc, *words):
        g.write(pc, pack(f">{len(words)}I", *words))

    def reg(n):
        return int(g.cmd(f"p{n:x}"), 16)

    # Result of a synthetic broad-phase query: top edge and opposing lip.
    # The downstream tests use 50A898. These are deliberately simple
    # matched normals, in the common identity frame.
    g.write(frame, pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1))
    for i, (z, nx) in enumerate([(0., 1.), (.2, -1.)]):
        p = edge + 64 * i
        g.write(p, pack(">12f8x4H", -nx, 0, z, nx, 0, z, 0, 1, 0, 0, 0, -nx,
                        65535, 65535, 4, i))
        g.write(refs + 24 * i, pack(">3I3f", p, 0, 0, 0., 0., z))
    g.write(ref, pack(">3I", edge, 0, 0))
    g.write(u(u(0xE105B8) - 32768), bytes(16) + g.read(frame, 32) * 2)
    g.write(u(u(0xE105B8) - 32764), g.read(ref, 12))
    g.write(u(u(0xE105BC) - 32748) + 256, b"\x01")
    g.word(ctl, 0xD74AD8)
    g.word(ctl + 172, actor)
    g.write(pad + 648, pack(">f", 1))
    g.write(pad + 676, pack(">3f", 0, 0, 1))
    # Local allocator / free and availability interfaces only, in QEMU RAM.
    for pc in [0x3F8808, 0x3FB58C]:
        code(pc, blr)
    for pc in [0x708EF0, 0x5A8190]:
        code(pc, 0x38600001, blr)
    code(0x910548, 0x3C600234, 0x60633000, blr)
    g.write(frame + 128, pack(">2f", -1., 10.25))
    code(0x6C5258, 0x3D200234, 0xC0291080, blr)  # no obstacle
    code(0x4F69D8, 0x3D200234, 0xC0291084, blr)  # no floor

    execute(0x5ACD88, ctl, pad)
    assert reg(3) & 255 == 1
    execute(0x507860, frame, rays, 8)
    first = unpack(">9f", g.read(rays, 36))
    assert abs(first[8] - .2) < 1e-6 and first[6] > 1.2

    def with_query(pc, *args):
        hook = 0x4FC568
        g.ok(f"Z0,{hook:x},4")
        try:
            execute(pc, *args, stop_at=hook)
            x, y, z, radius = unpack(">4f", g.read(reg(3), 16))
            assert (x, y, z) == (0., 0., 0.) and abs(radius - 1.1) < 1e-5
            code(reg(4), count, 512, refs)
            g.ok(f"P40={reg(67):016x}")
            g.cmd("c")
            assert reg(64) == 0x2000100
        finally:
            g.ok(f"z0,{hook:x},4")

    # Trace original producer and full-body controller with only the world
    # query answers replaced. Owner +0xE6 is the script's force-hang byte.
    force = u(0xDBE40C)
    assert force == u(u(0xE105B8) - 32560) + 230 == 0xF504E2
    for pc in [0x6C3314, 0x5792D8, 0x98AAC]:
        code(pc, 0x38600000, blr)
    g.write(frame + 136, pack(">f", .25))
    tests = []
    # Two foot hits would normally select braced; forced hanging bypasses
    # just that pair. It cannot bypass the 8 independent body probes.
    for force_hang, feet_hit, body_hit, want in [
        (0, True, None, (0, 0)), (1, True, None, (1, 1)),
        (1, True, 0, (1, 0)), (0, False, 0, (1, 0)),
        (0, False, None, (1, 1)),
    ]:
        g.write(force, bytes([force_hang]))
        g.write(frame + 144, pack(">f", .25 if feet_hit else -1.))
        code(0x6C5258, 0x3D200234, 0xC0291090, blr)
        # 6C5A10 writes t to result +132 at stride 144.
        code(0x6C5A10, 0x3D200234, 0xC0291080, 0xC0491088,
             *((0xD0430000 if k == body_hit else 0xD0230000) + 144 * k + 132
               for k in range(8)), blr)
        execute(0x58DBC0, frame)
        hang = reg(3) & 255
        execute(0x507C00, frame, 0)
        free = reg(3) & 255
        assert (hang, free) == want, (force_hang, feet_hit, body_hit, hang, free)
        tests.append(dict(force=force_hang, feet=feet_hit, body=body_hit, hang=hang, free=free))
    g.write(force, b"\x00")
    code(0x6C5258, 0x3D200234, 0xC0291080, blr)

    if courtyard:
        # Supply installed, static C2 feature records in the current grip's
        # +Z frame. Replace the 4FC568 broad phase only; the ELF decides
        # eligibility, class, request, next edge and exact receiver point.
        from audit_nd_particle_post import PAK

        pak = PAK(courtyard)
        (h,) = pak.items["FEATURE_DB_2"]
        off, count = pak.u32(h), pak.u32(h + 4)
        assert (h, count, off) == (0xB3368, 2547, 0x16EF0)
        edges = []
        for i in range(count):
            row = unpack(">12f8x4H", pak.b[off + 64 * i: off + 64 * (i + 1)])
            edges.append((row[:3], row[3:6], row[6:9], row[9:12], *row[12:15]))

        def query(pc, *args):
            hook = 0x4FC568
            g.ok(f"Z0,{hook:x},4")
            try:
                execute(pc, *args, stop_at=hook)
                x, y, z, radius = unpack(">4f", g.read(reg(3), 16))
                assert max(abs(x), abs(y), abs(z), abs(radius - 1.1)) < 1e-5
                found = 0
                for i, (a, b, up, normal, prev, nxt, flags) in enumerate(edges):
                    if not flags & 4:
                        continue
                    p, q = local(a, True), local(b, True)
                    v = [b - a for a, b in zip(p, q)]
                    w = -sum(a * b for a, b in zip(p, v)) / max(1e-8, sum(j * j for j in v))
                    point = [a + min(1., max(0., w)) * b for a, b in zip(p, v)]
                    if math.hypot(*point) > radius:
                        continue
                    ptr = edge + 64 * i
                    g.write(ptr, pack(">12f8x4H", *p, *q, *local(up), *local(normal),
                                      prev, nxt, flags, i))
                    g.write(refs + found * 24, pack(">3I3f", ptr, 0, 0, *point))
                    found += 1
                assert 0 < found < 128
                code(reg(4), found, 512, refs)
                g.ok(f"P40={reg(67):016x}")
                g.cmd("c")
                assert reg(64) == 0x2000100
            finally:
                g.ok(f"z0,{hook:x},4")

        transfer = 0x23A0000
        g.word(actor + 6656, ctl)
        g.word(transfer + 4, actor)
        g.write(actor + 7816, pack(">f", 1.))
        g.write(actor + 7844, pack(">3f", 0, 0, 1))
        g.write(frame + 256, bytes(256))
        ident = u(u(0xE105B8) - 32764)
        at = 2272
        anchor = edges[at][0]
        trace = []
        for _ in range(12):
            nx, _, nz = edges[at][3]
            n = math.hypot(nx, nz)

            def local(v, point=False):
                x, y, z = [a - b for a, b in zip(v, anchor)] if point else v
                return ((-nz * x + nx * z) / n, y, (-nx * x - nz * z) / n)

            g.write(ident, pack(">3I", edge + at * 64, 0, 0))
            g.write(out, bytes(128))
            query(0x5AD9B0, ctl, 1)
            query(0x5AD4B4, out, ctl, pad, 0)
            query(0x5AB238, transfer)
            ok = reg(3) & 255
            receiver = (u(transfer + 96) - edge) // 64
            x, y, z = unpack(">3f", g.read(transfer + 64, 12))
            anchor = (anchor[0] + (-nz * x - nx * z) / n, anchor[1] + y,
                      anchor[2] + (nx * x - nz * z) / n)
            a, b = edges[receiver][:2]
            s = sum((p - i) * (j - i) for p, i, j in zip(anchor, a, b)) / math.dist(a, b)
            trace.append([at, u(ctl + 520), u(out), ok, receiver, s])
            if not ok:
                break
            at = receiver
        assert [r[:4] for r in trace] == [
            [k, 5, 2, 1] for k in (2272, 2274, 2291, 2277, 2279, 2281, 2283, 2289, 2285)
        ] + [[2287, 4, 3, 0]]
        return {"5AD9B0_5AD4B4_5AB238": trace}

    rows = []
    for count, hit, expected in [(2, 0, (0, 2, 0)), (2, None, (1, 4, 3)),
                                 (1, None, (1, 1, 0))]:
        for i in range(8):
            g.write(rays + 144 * i + 132, pack(">f", .3 if hit == i else -1.))
        execute(0x506F9C, frame, rays, 8, frame + 32)
        free = reg(3) & 255
        with_query(0x5AD9B0, ctl, free)
        kind = u(ctl + 520)
        with_query(0x5AD4B4, out, ctl, pad, 0)
        action = u(out)
        assert (free, kind, action) == expected, (count, hit, free, kind, action)
        rows.append(dict(edges=count, body_hit=hit, free=free, kind=kind, request=action))
    # Replay the real hanging graph writer using an isolated instance.
    graph, info = 0x2380000, 0x2382000
    hang_byte = u(u(0xE105B8) - 32560) + 256
    g.word(actor + 292, graph)
    g.word(graph + 164, info)
    g.write(frame + 160, pack(">f", .016))
    code(0x46938, 0x3D200234, 0xC02910A0, blr)
    def value(p):
        return unpack(">f", g.read(p, 4))[0]
    trace = []
    for start in (0, 1):
        g.write(hang_byte, bytes([start]))
        execute(0x591494, ctl)
        assert value(info + 80) == start and value(ctl + 308) == 0.
        g.write(hang_byte, bytes([1 - start]))
        v, q, target, dt = 0., float(start), float(1 - start), .016
        for tick in range(1, 61):
            execute(0x5906F8, ctl)
            x = dt * 10.
            decay = 1. / (1. + x + .48 * x * x + .235 * x * x * x)
            d = q - target
            step = (10. * d + v) * dt
            v, q = (v - 10. * step) * decay, target + (d + step) * decay
            assert abs(q - value(info + 80)) < 1e-6 and value(info) == value(info + 80)
            if tick in (1, 2, 5, 10, 16, 30, 60):
                trace.append([start, tick, value(info + 80)])
    return {"591494_5906F8": trace, "58DBC0_507C00": tests, "506F9C_5AD9B0_5AD4B4": rows}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument("--courtyard", type=Path, help="local museum-courtyard-2-ingame10.pak; aligned input, free space")
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    print(json.dumps(run(args.elf, args.qemu, lambda *env: probe(*env, args.courtyard)), indent=2))
