#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 wall-rope orientation and exit selection, isolated original PPU.

Inputs: owner-supplied EBOOT.elf and extracted museum-courtyard-2-ingame10.pak.
Inject a one-sample fixed rope at the C1 throw's measured final locator,
the service handle, and a single unindexed C2 feature group. The tilted
locator is a controlled input, not the result of playing through a PS3.
Compare two entries, the closest roof, and the same feature at either
side of the probe radius. Stop before action scheduling or debug output.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack

from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(elf, yard):
    def fixture(g, u, execute):
        def reg(i):
            return int(g.cmd(f"p{i:x}"), 16)

        def put(i, v):
            g.ok(f"P{i:x}={v:016x}")

        def resume():
            g.cmd("c")
            return reg(64)

        root, comp, actor = 0x2450000, 0x2451000, 0x2452000
        particles, handle, spawner = 0x2453000, 0x2454000, 0x2455000
        edges, hits, scratch = 0x2500000, 0x2540000, 0x2550000
        identity = pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1)
        g.write(0xF40700, bytes(16) + identity * 2)
        g.write(0xF504DC, b"\1")
        execute(0x53C194, root)
        g.word(actor, 0xD65578)
        g.word(actor + 56, 0x234)
        g.word(comp, 0xD7FB78)
        g.word(comp + 172, 0x2560000)
        g.word(comp + 176, handle)
        g.word(comp + 180, 0x234)
        g.word(handle, actor)
        g.word(actor + 480, particles)
        g.word(actor + 716, 1)
        g.write(actor + 757, b"\1")
        g.write(actor + 760, pack(">f", 6.))
        g.word(actor + 268, spawner)
        g.word(spawner + 60, spawner + 0x200)
        g.write(spawner + 0x220, bytes(16))
        q = (0, -math.sqrt(.5), 0, math.sqrt(.5))
        g.write(spawner, pack(">8f", -147.3793, 28.336, 87.7276, 1, *q))
        # Last root frame from throw-rope-2 at pos-apref-c1-rope-toss-1.
        top = (-147.37715, 27.602133, 87.0627)
        axes = (-.06374097, .0006126538, .9979661,
                -.021529306, .9997658, -.0019890517,
                -.9977338, -.02161245, -.063712716)
        k = math.sqrt(1 + axes[0] + axes[4] + axes[8]) * 2
        released = ((axes[5] - axes[7]) / k, (axes[6] - axes[2]) / k,
                    (axes[1] - axes[3]) / k, k / 4.)
        heading = math.atan2(-axes[6], -axes[8])

        def place(pos, rotation):
            g.write(actor + 144, bytes(16) + pack(">8f", *pos, 1, *rotation) + identity)
            g.write(particles, pack(">8f", *pos, 1, 0, 0, 0, 1))

        g.ok("Z0,6a0a60,4")
        result = []
        for rotation, expected in [(q, math.pi/2), (released, heading)]:
            place(top, rotation)
            for pos in [(-147.75, 23.1, 86.66), (-147.4, 22.9, 87.71)]:
                g.write(root, pack(">8f", *pos, 1, 0, 0, 0, 1))
                execute(0x6A0938, comp, root, stop_at=0x6A0A60)
                px, py, pz, _, x, y, z, w = unpack(">8f", g.read(comp + 192, 32))
                yaw = math.atan2(2*(x*z+w*y), 1-2*(x*x+y*y))
                assert math.dist((px, py, pz), (top[0], pos[1], top[2])) < 1e-5
                assert abs(yaw - expected) < 1e-5
                result.append(yaw)
        db, = yard.items["FEATURE_DB_2"]
        count, start = yard.u32(db + 4), yard.u32(db)
        assert (db, count) == (0xB3368, 2547)
        for off in range(0, count * 64, 512):
            g.write(edges + off, bytes(yard.b[start+off:start+min(off+512, count*64)]))
        toc = u(0xE10530)
        g.write(u(toc - 32264), pack(">6I", edges, count, 0, 0, 0, 0))
        g.word(u(toc - 32500), 0)
        g.write(u(toc - 32332) + 1, b"\1")
        g.word(0x3F8808, 0x4E800020)
        for pc in (0x910548, 0x4FC568, 0x50C748, 0x50C868):
            g.ok(f"Z0,{pc:x},4")
        candidates = []
        for at, expected in [(top, 0), ((-148.51, 28.75, 87.), 1), ((-148.49, 28.75, 87.), 0)]:
            place(at, released)
            g.write(comp + 192, pack(">8f", *at, 1, 0, -q[1], 0, q[3]))
            execute(0x69FE88, comp, stop_at=0x910548)
            assert reg(3) == 3072
            put(3, hits)
            put(64, reg(67))
            assert resume() == 0x4FC568
            sphere = unpack(">4f", g.read(reg(3), 16))
            assert math.dist(sphere, (*at, .25)) < 1e-5
            out = reg(4)
            g.ok("z0,4fc568,4")
            assert resume() == 0x910548 and reg(3) == 4096
            put(3, scratch)
            put(64, reg(67))
            assert resume() == (0x50C748 if expected else 0x50C868)
            assert u(out) == expected
            candidates.append(dict(sphere=sphere, candidates=u(out)))
            g.ok("Z0,4fc568,4")
        return dict(grab_yaws=result, exit_queries=candidates)

    return run(elf, shutil.which("qemu-system-ppc64"), fixture)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("yard", type=Path)
    a = p.parse_args()
    checked(a.yard, "794fcd1db9f6afa8eec3c324dda3e4b2c1d272d86a907fa84fffdcf045867439")
    print(json.dumps(probe(a.elf, PAK(a.yard)), indent=2))
