#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolated short entry patrol, not a live retail route or timing.

Pass the owner's local EBOOT.elf, pak22 train-wreck-a-fg-ingame10.pak and
dc1 ai.bin. Use the actual placed transform, spline records and skill mask.
The inactive higher-order state, unavailable action point and two actor virtual
results are supplied. Compare empty knowledge with a single live primary
contact record. Stop at movement requests rather than simulating a
navigation system; the actor position is an explicit input at each check.
No changes to the installed files; no game data included.
"""
import argparse
import json
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, go, p, ai):
    def ret():
        return int(g.cmd("p3"), 16) & 0xFFFFFFFF

    def put4(a, *v):
        g.write(a, pack(f">{len(v)}I", *v))

    def until(pc, stop, *args):
        g.ok(f"Z0,{stop:x},4")
        try:
            go(pc, *args, stop_at=stop)
        finally:
            g.ok(f"z0,{stop:x},4")

    actor, config, knowledge, skill = 0x2200000, 0x2208000, 0x2209000, 0x2210000
    registry, md, table, bag = 0x2220000, 0x2240000, 0x2250000, 0x2260000
    # +40 in the placement configuration is the route; not the +44 override.
    props = p.u32(0x20110 + 0x44)
    records = dict(
        unpack_from(">II", p.b, p.u32(props) + 8 * i) for i in range(p.u32(props + 4))
    )
    assert p.u32(records[0x6405A12B] + 4) == 0x202A0
    assert 0x2B0C551B not in records
    key = p.u32(0x23804)
    assert key == sid(p.text(p.u32(0x202A0))) == sid("ai-propane-guy-1-path-1")
    assert unpack_from(">II", ai, 0x7F8) == (sid("light-pistol-upgrade"), 0x7AF0)
    # ss-boxcar-combat-1 +12748..12778 disables four skills after spawn.
    (mask,) = unpack_from(">Q", ai, 0x7B10)
    mask &= ~sum(1 << n for n in (4, 5, 30, 6))
    g.word(actor + 9824, config)
    g.word(actor + 9828, knowledge)
    g.word(actor + 6244, table)
    g.word(table + 4, bag)
    g.word(bag + 31 * 12 + 8, skill)
    vt = u(u(0xE101BC) - 32716)
    assert u(u(vt + 12)) == 0x2962B4
    g.word(skill, vt)
    put4(config + 188, key, 0xFFFFFFFF, 0)

    apps = [
        u(u(x) - off)
        for x, off in ((0xE101BC, 32648), (0xE100FC, 32688), (0xE0FDC4, 32632))
    ]
    assert len(set(apps)) == 1
    g.word(apps[0] + 8, registry)
    path = registry + 16
    g.word(registry, 1)
    g.word(path + 8, md)
    g.write(md, p.b[0x23804:0x23834])
    # Relocate the two properties, three homogeneous knots, 31 inverse
    # parameters and two segment-length entries, using the matching runtime.
    for n, (field, size) in enumerate(
        [(20, 24), (28, 3 * 16), (36, 4 * 31), (40, 8)], start=1
    ):
        start = p.u32(0x23804 + field)
        dst = md + 0x100 * n
        g.word(md + field, dst)
        g.write(dst, p.b[start : start + size])
    g.word(path + 112, md + 0x400)
    g.word(path + 116, md + 0x300)
    pos = p.b[0x20110:0x2011C] + pack(">f", 1)
    ident = pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1)
    g.write(actor + 160, ident + pos + p.b[0x20120:0x20130])
    g.write(path + 144, ident + ident)
    results = dict(
        route=hex(key), effective_mask=hex(mask), controls=[], arbitration=[], goals=[]
    )
    for grant, flag, route in (
        (mask, 0, key),
        (mask & ~(1 << 31), 0, key),
        (mask, 0x80000000, key),
        (mask, 0, 0),
        (mask, 0, key),
    ):
        g.write(config + 32, pack(">Q", grant))
        g.word(path, flag)
        g.word(config + 188, route)
        go(0x1CAB78, actor)
        expected = bool(grant >> 31 & 1 and flag == 0 and route == key)
        assert ret() == (skill if expected else 0)
        results["controls"].append(
            dict(mask=hex(grant), flags=hex(flag), key=hex(route), selected=expected)
        )

    # Known test domain: empty action queue, no valid target, actor
    # slots +15C and +130 return false/true. No prescribed skill winner.
    ap, move, actvt = 0x2270000, 0x2274000, 0x2275000
    g.word(actor + 9940, ap)
    g.word(knowledge + 4496 + 424, 0xFFFFFFFF)
    g.word(actor + 5332, move)
    g.word(actor + 10024, 0x2276000)
    g.word(actor, actvt)
    for offset, value in ((0x15C, 0), (0x130, 1)):
        q = actvt + offset * 4
        g.word(actvt + offset, q)
        put4(q, q + 8, 0xE17D38, 0x38600000 + value, 0x4E800020)
    slots = {
        2: 0xD69E38,
        7: 0xD6A0E8,
        14: 0xD69988,
        15: 0xD698E8,
        16: 0xD69898,
        18: 0xD69CF8,
        26: 0xD697A8,
        29: 0xD694D8,
        31: vt,
        32: u(u(0xE10198) - 32544),
    }
    assert sum(1 << i for i in slots) == mask
    for i, v in slots.items():
        if i == 31:
            continue
        obj = skill + 0x400 * (i + 1)
        g.word(bag + i * 12 + 8, obj)
        g.word(obj, v)
    for level in (0, 1, 2, 3, 4, 0):
        g.word(knowledge + 5200, level)
        go(0x1CAB78, actor)
        choice = ret()
        selected = next((i for i in slots if u(bag + i * 12 + 8) == choice), -1)
        assert selected == (29 if level == 4 else 31)
        results["arbitration"].append(dict(knowledge=level, selected=selected))
    # The primary contact is a handle and generation. Level 4 alone
    # selected 29 above. Supply a live primary without changing the mask.
    stamps = 0x2286000
    goal = 0x2292000
    prior_actor = g.read(actor + 56, 4)
    prior_primary = g.read(knowledge + 4496, 8)
    prior_key = g.read(knowledge + 4496 + 424, 4)
    prior_slot = g.read(knowledge + 16, 16)
    g.word(stamps, actor)
    g.word(actor + 56, 11)
    put4(knowledge + 4496, stamps, 11)
    g.word(knowledge + 4496 + 424, 0x10)
    g.word(stamps + 4, goal)
    g.word(goal + 56, 12)
    put4(knowledge + 16, stamps + 4, 12, 0x10, 0x40000000)
    g.word(knowledge + 5200, 4)
    go(0x1BBCBC, actor)
    assert ret() == goal
    for level in (4, 3, 0):
        g.word(knowledge + 5200, level)
        go(0x1CAB78, actor)
        choice = ret()
        assert choice == u(bag + 18 * 12 + 8)
        results["arbitration"].append(dict(knowledge=level, live=True, selected=18))
    g.write(actor + 56, prior_actor)
    g.write(knowledge + 4496, prior_primary)
    g.write(knowledge + 4496 + 424, prior_key)
    g.write(knowledge + 16, prior_slot)
    go(0x1CAB78, actor)
    assert ret() == skill

    # Initialize the spline basis; stub only AP lookup in guest RAM.
    until(0x3B2A0, 0x3B314, apps[0])
    put4(0x23B330, 0x38600000, 0x4E800020)
    go(0x29B6C, md + 0x800, actor + 144)
    assert g.read(md + 0x800, 16) == pos
    until(0x296610, 0x1A628C, skill, actor)
    for j in (1, 2):
        target = unpack(">4f", g.read(skill + 32 + 176, 16))
        point = p.u32(0x23804 + 28) + 16 * j
        raw = unpack_from(">4f", p.b, point)
        assert max(abs(a - b) for a, b in zip(target, raw)) < 1e-5
        motion, end_mode = int(g.cmd("p7"), 16), int(g.cmd("p8"), 16)
        assert (motion, end_mode) == (1, 2 if j == 1 else 0)
        goal = dict(knot=j, target=target, motion=motion, end_mode=end_mode, advance=[])
        g.word(move + 268, 1)
        for off in (1.1, 0.9):
            g.write(actor + 192, pack(">4f", target[0], target[1], target[2] - off, 1))
            go(0x23B068, skill + 32, actor)
            assert ret() == int(off < 1)
            goal["advance"].append(dict(distance=off, accepted=bool(ret())))
        results["goals"].append(goal)
        g.write(actor + 192, p.b[point : point + 16])
        g.word(move + 268, 0)
        if j == 1:
            until(0x23D318, 0x1A628C, skill + 32, actor)
        else:
            go(0x23D318, skill + 32, actor)
            assert u(skill + 32) == 8
            go(0x296524, skill, actor)
            assert u(config + 188) == 0
            results["retired"] = True
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("elf", "placement", "ai"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    checked(
        args.placement,
        "b2ba8c133fcf881f37a90f0747be2b522250ff8cf7a5e706faf39f6a97fb2075",
    )
    ai = checked(
        args.ai, "4170a2fbc35b8610df5c21b366e9900323c2a5d1deac9f092b810877aefd9c5e"
    )
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    p = PAK(args.placement)
    result = run(args.elf, qemu, lambda g, u, go: probe(g, u, go, p, ai))
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
