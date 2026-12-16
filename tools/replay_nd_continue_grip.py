#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: continue record -> hanging request -> closest static ledge.

Owner-supplied inputs: ELF, tasks.bin, museum-courtyard-2-ingame10.pak,
museum-belltower-ingame10.pak. Isolates the post-spawn dispatch and receiver;
a handle, event relay, locator service, allocation and one static feature
group stand in for the rest of the world. Force the original non-indexed
group query on those edges and stop after the original AP, before debug
drawing or action entry. This tests neither moving solids nor a full boot.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_museum_restore_arms import relocate
from replay_nd_shimmy_stop import checked


def probe(elf, tasks, yard, tower):
    def fixture(g, u, execute):
        def reg(i):
            return int(g.cmd(f"p{i:x}"), 16)

        def put(i, v):
            g.ok(f"P{i:x}={v:016x}")

        def next_stop(pc):
            g.cmd("c")
            assert reg(64) == pc, f"stopped at {reg(64):x} instead of {pc:x}"

        mem, handle, player, message = 0x2300000, 0x2400000, 0x2410000, 0x2420000
        edges, hits, scratch, sp = 0x2440000, 0x2480000, 0x2490000, 0x2020000
        g.write(mem, relocate(tasks, mem))
        g.word(handle, player)
        g.word(player + 56, 73)
        g.write(sp + 128, pack(">II", handle, 73))
        for pc in [0x579AE4, 0x825F0, 0xC0E60, 0x7FA3C, 0x4FC568, 0x910548,
                   0x50C748, 0x50C868]:
            g.ok(f"Z0,{pc:x},4")
        # Immediately after 576530. Same player handle, three original records.
        cart, climb = [u(mem + row + 40) for row in (0x67E8, 0x6BC4)]
        assert (u(cart + 104), u(climb + 104)) == (0x42, 0x4A)
        put(26, cart)
        execute(0x579790, stop_at=0x579AE4)
        other = u(mem + 0xB480 + 40)  # gompa-tower-climb-tower-1
        put(26, other)
        execute(0x579790, stop_at=0x825F0)
        alt = u(reg(6))
        assert reg(4) == 0x791956B2 and alt == u(other + 12) != u(other + 4)
        assert alt == sid("continue-player-edge-spawner-gompa-tower-climb-1")
        put(26, climb)
        execute(0x579790, stop_at=0x825F0)
        event, tag = reg(4), u(reg(6))
        assert event == 0x791956B2 and reg(5) == (handle << 32) | 73
        assert u(reg(6) + 12) == 3 and tag == sid("continue-player-belltower-climb-1")
        assert u(climb + 12) == 0 and u(climb + 4) == tag == yard.u32(0x83710 + 36)
        at = unpack_from(">3f", yard.b, 0x83710)
        locator = pack(">4f", *at, 1.) + yard.b[0x83720:0x83730]
        g.word(message + 32, message + 64)
        g.word(message + 36, 1 << 16)
        g.word(message + 64, tag)
        # 4FC568 single static group, 4F8318 linear path. Supply real
        # world-space features, not a list of expected hits.
        db, = tower.items["FEATURE_DB_2"]
        count, start = tower.u32(db + 4), tower.u32(db)
        assert (db, count) == (0x2ADB8, 1143)
        for off in range(0, count * 64, 512):
            g.write(edges + off, bytes(tower.b[start+off:start+min(off+512, count*64)]))
        toc = u(0xE10530)
        g.write(u(toc - 32264), pack(">6I", edges, count, 0, 0, 0, 0))
        g.word(u(toc - 32500), 0)
        g.write(u(toc - 32332) + 1, b"\1")
        g.word(0x3F8808, 0x4E800020)
        # Real receiver compare at 5B53EC. Supply only the lookup + world
        # transform result, then run 50C4A8 -> 6C415C -> 4FC568.
        put(9, event)
        put(22, message)
        put(23, sp)
        put(24, player)
        put(30, u(0xE17D38 - 30580))
        execute(0x5B53EC, stop_at=0xC0E60)
        assert reg(4) == tag
        put(3, message + 128)
        put(64, reg(67))
        next_stop(0x7FA3C)
        assert reg(4) == message + 128
        g.write(reg(3), locator)
        put(64, reg(67))
        next_stop(0x910548)
        assert reg(3) == 3072
        put(3, hits)
        put(64, reg(67))
        next_stop(0x4FC568)
        sphere = unpack(">4f", g.read(reg(3), 16))
        assert sphere == (*at, .5)
        result = reg(4)
        g.ok("z0,4fc568,4")
        next_stop(0x910548)
        assert reg(3) == 4096
        put(3, scratch)
        put(64, reg(67))
        next_stop(0x50C748)
        count = u(result)
        selected = (u(sp + 1264) - edges) // 64
        pivot = unpack(">3f", g.read(sp + 1232, 12))
        nearest = unpack(">3f", g.read(sp + 1276, 12))
        assert selected == 584 and count == 1
        assert math.dist(pivot, nearest) < 3e-5
        assert math.dist(at, nearest) < .5 and math.dist(at, nearest) > .3
        return dict(cart="no hanging request", event=f"{event:08X}",
                    alternate=f"{alt:08X}", target=f"{tag:08X}", sphere=sphere, count=count,
                    edge=selected, point=nearest, hand=pivot, gap=math.dist(at, nearest))

    return run(elf, shutil.which("qemu-system-ppc64"), fixture)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("elf", "tasks", "yard", "tower"):
        parser.add_argument(name, type=Path)
    a = parser.parse_args()
    tasks = checked(a.tasks, "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3")
    checked(a.yard, "794fcd1db9f6afa8eec3c324dda3e4b2c1d272d86a907fa84fffdcf045867439")
    checked(a.tower, "d26d4c47f7e6e0cebeef4c092d52c6d534a55260139bfcd903c550c61304a807")
    print(json.dumps(probe(a.elf, tasks, PAK(a.yard), PAK(a.tower)), indent=2))


if __name__ == "__main__":
    main()
