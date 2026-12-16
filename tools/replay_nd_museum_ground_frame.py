#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Conditional BCAS20097 ground pair frame, Museum upper courtyard.
Supply the owner's ELF and one private folder with ai.bin, player-combos.bin,
npc-normal-base.pak, anim-fight-museum.pak, anim-fight-soldier.pak, and
anim-security-guard.pak. The local game files are inputs, not fixtures to commit.

Run original 5DC638 through the choice just BEFORE 5DB0D8 then query the stage-1
table and notification bit. Synthetic process scaffolding, heap and neutral controls,
two actors from the measured Continue tick 55.824. Both potential primary contacts
are supplied independently, not a retail broadphase result. Return the static cast
fractions measured against the installed courtyard collision triangles; no normal,
moving object, full pose, wall response, defeat or subsequent tick is simulated.

With --running, select the observed primary #9 contact at 117.840 in
museum-lower-balcony-gate-contact.json. Nearer actors #4 and #5 are gone.
The secondary actor is a distant placeholder; no #6 interaction is asserted.
The neutral stick was released on the press, but the previous run is active.
For its independent motion clock see replay_nd_museum_entry_motion.py --running.

--stairs selects the 137.728 s #6 sample from museum-lower-balcony-gate-stairs.json.
Again the primary hit and a distant secondary are supplied. Static sphere casts:
three clear world probes, paired ledge probes both hit triangles 10020/10044.
This is a conditional check, not a reproduction of actor broadphase or RNG.
"""
import argparse
import struct
import math
import json
import shutil
from pathlib import Path
from replay_nd_message_button import run
from replay_nd_cover_feature_roster import fixture as roster
from audit_nd_particle_post import PAK
from audit_nd_campaign_tasks import sid
from audit_nd_cover_pair_rows import RIGS

pack = struct.pack
HERO = (-106.7376708984375, 12.5, 39.887821197509766)
YAW = -1.6067674160003662
FIVE = (-107.91580200195312, 12.500009536743164, 40.037010192871094)
FOUR = (-106.847900390625, 12.50763988494873, 41.97726058959961)
RUNNER = (-119.68572235107422, 10.5, 61.66728591918945)
RUN_YAW = -1.8908171653747559
NINE = (-120.80590057373047, 10.570390701293945, 61.27778244018555)
NINE_YAW = 1.236158013343811
MOVE_SECONDS = 0.011443674564361572
STAIR_RUNNER = (-130.84078979492188, 6.5, 55.284427642822266)
STAIR_YAW = -0.486008882522583
SIX = (-131.3852081298828, 6.610969543457031, 56.34087371826172)
SIX_YAW = 2.6657564640045166
STAIR_SECONDS = 0.5738118886947632


def module(g, path, base):
    b = bytearray(path.read_bytes())

    def word(n):
        return struct.unpack_from(">I", b, n)[0]

    assert b[:4] == b"DC00" and word(4) == 1 and len(b) < 0x100000
    root, rel = word(16), word(8)
    count = word(root + 4)
    assert 0 < count < 4096
    keys = [word(root + 8 + i * 8) for i in range(count)]
    assert keys == sorted(set(keys))
    for i in range(word(rel)):
        loc = word(rel + 4 + 4 * i)
        p = word(loc)
        if p:
            struct.pack_into(">I", b, loc, base + p)
    g.write(base, b)
    return base + root + 8, count


def witness(g, u, go, d, primary, profile, difficulty, invert):
    def call(pc, *aa, v=(), stop=0x2000100):
        if not v:
            go(pc, *aa, stop_at=stop)
            return int(g.cmd("p3"), 16)

        at = 0x2290000
        for j, z in enumerate(v):
            p = 0x2292000 + 16 * j
            g.write(p, pack(">4f", *z))
            g.ok(f"P{11+j:x}={p:016x}")
            g.word(at + 4 * j, 0x7C0000CE | ((2 + j) << 21) | ((11 + j) << 11))
        b = at + 4 * len(v)
        g.word(b, 0x48000000 | ((pc - b) & 0x3FFFFFC))
        go(at, *aa, stop_at=stop)
        return int(g.cmd("p3"), 16) & 0xFFFFFFFF

    for pc in (0x5D02E0, 0x5FC04C):
        go(pc, 1, 65535)
    go(0x86020)
    go(0x85A58, 2, 1)
    assert int(g.cmd("p3"), 16) == 2
    g.word(0xF4E940 + 336, 0)  # earlier first-guard choice carried as ordering-only history
    roster(g, u, go)
    hero, other, hm, nm, cell, ai, know, mgr = (
        0x2120000,
        0x2130000,
        0x2140000,
        0x2150000,
        0x2160000,
        0x2250000,
        0x2251000,
        0x23D0000,
    )
    g.word(0xF40424, cell)
    g.word(0xF40428, 7)
    g.word(cell, hero)
    g.word(hero + 56, 7)
    g.word(hero, 0xD72488)
    g.word(other, 0xD67568)
    g.word(hero + 292, hm)
    g.word(other + 292, nm)
    g.write(hero + 40, pack(">Q", 1 << 12))
    g.write(other + 40, pack(">Q", 1 << 13))
    g.word(other + 5352, ai)
    g.word(ai + 12, know)
    g.word(know, 0xD68F38)
    g.word(know + 64, 0)
    g.word(hero + 64, 0x2A00000)
    g.word(0x2A00000, 0x2A00100)
    g.word(0x2A00108, 0x2A00200)
    g.word(0x2A0020C, sid("Move"))
    g.word(hero + 0x1914, mgr)
    g.word(mgr + 172, hero)
    g.word(mgr + 440, u(mgr + 184 + 4 * 35))
    g.write(mgr + 1288, pack(">f", 1.0))
    g.word(hm + 152, 1)
    g.word(hm + 8, 0x29B0000)
    g.word(0x29B0000 + 12, 1933168780)
    g.write(0x29B0000 + 48, b"\x01")
    g.word(0x29B0000 + 808, 0x29C0000)
    g.word(hm + 168, 0x24A0000)
    banks = [{}, {}]
    files = ["anim-fight-soldier", "anim-fight-museum", "anim-security-guard"]
    for n, bf in enumerate(files):
        pkg = PAK(d / (bf + ".pak"))
        base = 0x6000000 + n * 0x500000
        b = bytearray(pkg.b)
        for p, v in pkg.pointers.items():
            struct.pack_into(">I", b, p, base + v)
        g.write(base, b)
        for i in range(pkg.u32(16)):
            page = pkg.u32(44 + 12 * i)
            for j in range(pkg.u32(page + 12)):
                a = page + pkg.u32(page + 24 + 16 * j)
                if pkg.text(page + pkg.u32(a + 12)) != "ANIM":
                    continue
                signature = pkg.u32(a + 52), pkg.u32(pkg.u32(a + 40) + 4)
                if signature in RIGS:
                    banks[RIGS.index(signature)][sid(pkg.text(page + pkg.u32(a + 4)))] = base + a
    for k, (model, (bank, rig), items) in enumerate(zip((hm, nm), RIGS, banks)):
        t = 0x4800000 + 0x100000 * k
        cnt = len(items) * 2 + 1
        g.word(t + 16, cnt)
        g.word(0xECEF50 + 12 * k, bank)
        g.word(0xECEF54 + 12 * k, t)
        g.word(model + 256, bank)
        g.word(model + 260, rig)
        used = set()
        for idx, (key, v) in enumerate(items.items()):
            s = key % cnt
            while s in used:
                s = (s + 1) % cnt
            used.add(s)
            ptr = t + 0x14000 + idx * 4
            g.word(t + 20 + 8 * s, key)
            g.word(t + 24 + 8 * s, ptr)
            g.word(ptr, v)
    g.word(0xED0750, 2)

    def pose(tr, pos, yaw):
        g.write(tr + 16, pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1))
        g.write(tr + 48, pack(">8f", *pos, 1, 0, math.sin(yaw / 2), 0, math.cos(yaw / 2)))

    stairs = primary == "guard6"
    running = primary == "guard9" or stairs
    pp, np, ph, nh = (
        (STAIR_RUNNER, SIX, STAIR_YAW, SIX_YAW)
        if stairs
        else (RUNNER, NINE, RUN_YAW, NINE_YAW)
        if running
        else (HERO, FIVE, YAW, 1.6967577934265137)
    )
    g.word(0xEB8CD0, 0x2D60000)
    g.word(0xEB8CDC, 1)
    # 234504 resolves +A0 of the record at +8468, not knowledge on +9828.
    ad = 0x7600000
    module(g, d / "ai.bin", ad)
    assert u(ad + 0x7E8) == sid("security-guard-fists")
    g.word(other + 8468, u(ad + 0x7EC))
    go(0x234618)
    ctrl = int(g.cmd("p3"), 16)
    assert u(ctrl) == 0xD68F38
    g.word(ai + 12, ctrl)
    go(0x234504, ctrl, other, 0)
    go(0x233990, ctrl)
    mp = int(g.cmd("p3"), 16)
    assert u(mp) == u(mp + 4) == 0
    if profile is not None:
        g.word(0x2590000, profile)
        go(0x23399C, ctrl, 0x2590000)
    g.word(u(u(0xE1045C) - 32752), 1)
    go(0x4466F4)
    assert int(g.cmd("p3"), 16) == 0
    g.word(u(u(0xE0FDF8) - 32756) + 0x1DE0, difficulty)
    go(0x57040)
    assert int(g.cmd("p3"), 16) == difficulty
    base = 0x7800000
    table, count = module(g, d / "player-combos.bin", base)
    control = u(u(0xE0FF78) - 8041 * 4)
    g.word(control, base + 0x100000)
    g.word(base + 0x100000, table)
    g.word(base + 0x100004, count)
    for tr in (hero + 144, 0x29C0010, mgr + 448):
        pose(tr, pp, ph)
    pose(other + 144, np, nh)
    x = 0x22A0000
    five_cell = 0x22B0000
    focus = 0x22C0000
    scratch = 0x2600000
    g.word(hero + 6552, x)
    g.word(x, 0xD764D8)
    g.word(x + 172, hero)
    g.word(hero + 6672, 0x2A01000)
    g.word(0x2A01000, 0xD7D7A8)
    g.word(0x2A01000 + 176, 0)
    # Recovered EBOOT 60174c via F3704/2D3488/F5C58->917F0->899AC then A7DC4.
    # JOINT_HIERARCHY only + model absolute palette; supplied spine world rotation for controls.
    nr = PAK(d / "npc-normal-base.pak")
    h = 0x7B00000
    names = 0x7B08000
    j = 0x7B10000
    mats = 0x7B20000
    g.word(nm + 4, h)
    g.word(h + 24, j)
    g.word(h + 56, mats)
    g.word(j + 48, names)
    g.word(j + 36, 124)
    g.write(names, nr.b[0x899D8 : 0x899D8 + 124 * 8])
    assert u(names + 20 * 8) == 0xB5AFAB6E
    go(0xF5C58, other, 0xB5AFAB6E)
    assert int(g.cmd("p3"), 16) == 20
    theta = nh + math.pi if invert else nh
    joint = (0, math.sin(theta / 2), 0, math.cos(theta / 2))
    g.write(mats + 32 * 20 + 16, pack(">4f", *joint))
    group = u(u(0xE105E0) - 0x7EC8)
    g.word(group, 1)
    g.word(group + 16, five_cell)
    g.word(group + 20, 19)
    g.word(five_cell, other)
    g.word(other + 56, 19)
    g.word(other + 256, 2)
    g.word(other + 316, focus)
    g.write(focus + 56, b"\x04")
    g.write(focus, pack(">4f", np[0], np[1] + 1.6, np[2], 1))
    g.word(other + 48, five_cell)
    g.word(other + 264, 0x22D0000)
    for actor, off, ad, ctor in (
        (other, 9824, 0x22D2000, 0x1B0C30),
        (other, 348, 0x22D4000, 0xA2374),
        (hero, 348, 0x22D5000, 0xA2374),
        (other, 9828, 0x22D8000, 0x1B826C),
    ):
        g.word(actor + off, ad)
        go(ctor, ad)
        if off == 348:
            g.word(ad + 44, 100)
    # Independent second registered actor. These supplied fields permit separate
    # tests of the caster's returned entity and the fallback roster, not a
    # claim that we have captured live retail broadphase data.
    four, four_cell, four_focus = 0x2E00000, 0x2E04000, 0x2E05000
    for offset in range(0, 0x2800, 0x200):
        g.write(four + offset, g.read(other + offset, 0x200))
    coord = (-127.93, 6.96, 74.72) if stairs else (-131.73, 7.58, 61.49) if running else FOUR
    pose(four + 144, coord, 3.088886022567749)
    g.word(four + 48, four_cell)
    g.word(four + 56, 21)
    g.word(four_cell, four)
    g.word(four + 256, 2)
    g.word(four + 316, four_focus)
    g.write(four_focus, pack(">4f", coord[0], coord[1] + 1.6, coord[2], 1))
    g.write(four_focus + 56, b"\x04")
    g.word(group, 2)
    entries = [(five_cell, 19), (four_cell, 21)]
    for n, (ptr, serial) in enumerate(entries):
        g.word(group + 16 + n * 8, ptr)
        g.word(group + 20 + n * 8, serial)
    # Only the return value of each world query is supplied. No changes to the
    # actual selector, its virtual methods, or the game files on disk.
    g.write(scratch + 16, bytes.fromhex("c02300004e800020"))
    report = dict(
        primary=primary,
        difficulty=difficulty,
        profile_override=profile,
        reverse_spine_control=invert,
        world_sweeps=[],
    )
    for bp in (0x6C5258, 0x6C5A10, 0x5DB0D8):
        g.ok(f"Z0,{bp:x},4")
    direction = (0.0, 0.0, 0.0, 0.0)
    start = 0x5DC638
    try:
        call(start, x, 0, 0, 0, 1, 13, v=(direction,), stop=0x6C5258)
        for _ in range(60):
            pc = int(g.cmd("p40"), 16)
            lr = int(g.cmd("p43"), 16)
            if pc == 0x6C5258:
                gid = int(g.cmd("p6"), 16)
                mask = int(g.cmd("p7"), 16)
                which = primary
                regs = [int(g.cmd(f"p{i:x}"), 16) for i in (3, 4)]
                v = [struct.unpack(">4f", g.read(p, 16)) for p in regs]
                old = int(g.cmd("pb"), 16)
                g.word(scratch + 32, 0xD02B0004)
                g.ok(f"Pb={scratch:016x}")
                g.ok(f"P40={scratch+32:016x}")
                g.cmd("s")
                g.ok(f"Pb={old:016x}")
                radius = struct.unpack(">f", g.read(scratch + 4, 4))[0]
                if lr == 0x5DBCB4:
                    assert g.read(mask, 8).hex() == "000000c000000200" and radius == 2
                else:
                    assert g.read(mask, 8).hex() == "0000001a00000000" and abs(radius - 0.2) < 1e-6
                    assert lr in (0x5DECE8, 0x5DEE20, 0x5DDDB8)
                    report["world_sweeps"].append([hex(lr), v[0][:3], v[1][:3], radius])
                    which = "miss"
                g.write(scratch, pack(">f", -1.0 if which == "miss" else 0.2))
                g.word(
                    gid + 0x34,
                    {
                        "miss": 0,
                        "guard5": five_cell,
                        "guard9": five_cell,
                        "guard6": five_cell,
                        "guard4": four_cell,
                    }[which],
                )
                g.ok(f"P3={scratch:016x}")
                g.ok(f"P40={scratch+16:016x}")
            elif pc == 0x5DB0D8:
                category = int(g.cmd("p6"), 16)
                candidate = int(g.cmd("p4"), 16)
                assert lr == 0x5DC550 and category == 1
                chosen = candidate >> 32
                cell = candidate & 0xFFFFFFFF
                assert cell in (five_cell, four_cell)
                vt = u(chosen)
                frame = struct.unpack(">8f", g.read(chosen + 272, 32))
                report.update(
                    descriptor=hex(chosen),
                    victim=(6 if stairs else 9 if running else 5) if cell == five_cell else 4,
                    world_position=frame[:3],
                    world_rotation=frame[4:],
                )
                if profile is not None:
                    assert chosen == 0xF498F0
                elif difficulty == 0:
                    assert chosen == 0xF49E50
                else:
                    assert chosen == 0xF40E30 and vt == 0xD750A8
                    assert cell == (four_cell if primary == "guard4" else five_cell)
                    target = np if cell == five_cell else coord
                    angle = math.atan2(target[0] - pp[0], target[2] - pp[2]) / 2
                    assert frame[:3] == target
                    assert (
                        max(
                            abs(x - y)
                            for x, y in zip(frame[4:], (0, math.sin(angle), 0, math.cos(angle)))
                        )
                        < 1e-5
                    )
                    intro = call(u(u(vt + 0x174)), chosen, 1)
                    assert intro == 0x875656B6 and call(u(u(vt + 0xBC)), chosen) == 1
                    assert call(u(u(0xD67568 + 0x1F0)), other) == 0
                    assert u(chosen + 416) == 0x2C011C1F and u(chosen + 368) == 0
                    assert u(base + 0x248) == u(base + 0x348) == intro
                    assert u(base + 0x3FC) == 2
                    p = u(base + 0x400)
                    roles = [[u(p + i), u(p + i + 12)] for i in (0, 108)]
                    assert roles == [[0x0760FDD6, 0x16C97685], [0x6D5355D4, 0x7CFADE87]], roles
                    report.update(
                        intro=hex(intro), roles=[[hex(i) for i in pair] for pair in roles]
                    )
                break
            elif pc == 0x6C5A10:
                n = int(g.cmd("p5"), 16)
                ptr = int(g.cmd("p3"), 16)
                rows = [
                    [
                        float(v)
                        for v in struct.unpack(">3f", g.read(ptr + 144 * j, 12))
                        + struct.unpack(">3f", g.read(ptr + 144 * j + 16, 12))
                        + struct.unpack(">f", g.read(ptr + 144 * j + 32, 4))
                    ]
                    for j in range(n)
                ]
                assert lr == 0x5FE31C and n == 2
                assert g.read(int(g.cmd("p4"), 16), 8).hex() == "0000411e00000000"
                # Ledge checks only. The actual static sweeps at these exact coordinates
                # hit triangle 14969 (#5 second) or 4510 (#4 first); all others clear.
                # Running primary: traversal_region ND_QUERY_SWEEP on both
                # live courtyard packages. First triangle 18680, second starts
                # overlapping 13596/13597/18667. All three world casts clear.
                target = coord if primary == "guard4" else np
                assert max(abs(rows[0][d] - target[d] - int(d == 1)) for d in range(3)) < 1e-5
                hits = {
                    FIVE: (-1.0, 0.363959),
                    FOUR: (0.659372, -1.0),
                    NINE: (0.680073, 0.0),
                    SIX: (0.707113, 0.0),
                }[target]
                for j, hit in enumerate(hits):
                    g.write(ptr + 144 * j + 132, pack(">f", hit))
                report["ledge_sweeps"] = [rows, hits]
                g.ok(f"P40={lr:016x}")
            else:
                raise AssertionError(f"unexpected stop {pc:x} / LR {lr:x}")
            g.cmd("c")
    finally:
        for bp in (0x6C5258, 0x6C5A10, 0x5DB0D8):
            g.ok(f"z0,{bp:x},4")
    assert "descriptor" in report
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    group = p.add_mutually_exclusive_group()
    group.add_argument("--running", action="store_true")
    group.add_argument("--stairs", action="store_true")
    p.add_argument("elf", type=Path)
    p.add_argument("assets", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 required")
    results = []
    for row in (
        [("guard6", None, 2, False)]
        if args.stairs
        else [("guard9", None, 2, False)]
        if args.running
        else [
            ("guard5", None, 2, False),
            ("guard4", None, 2, False),
            ("guard5", None, 2, True),
            ("guard5", 4, 2, False),
            ("guard5", None, 0, False),
        ]
    ):
        results.append(
            run(args.elf, args.qemu, lambda g, u, go: witness(g, u, go, args.assets, *row))
        )
    print(json.dumps(results, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
