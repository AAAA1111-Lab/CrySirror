#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 paired-action contract. Supply the owner's retail ELF.
Runs the real initializer, handle checks, opt-in branch, message builders and
npc-in-melee-with-player? in separate blocks. No title code patched. Selection,
the side effects of the skipped audio/VFX, the NPC's later AI, and a whole
gameplay tick are not executed here.
"""
from audit_nd_campaign_tasks import sid
import argparse
from replay_nd_message_button import run
from pathlib import Path
from struct import pack
import shutil, json


def probe(g, u, execute):
    for pc in (0x5D02E0, 0x5FC04C):
        execute(pc, 1, 65535)
    bucket = u(u(0xE100BC) - 32732)
    out, argv = 0x2100000, 0x2100010
    people = []
    for i, label in enumerate(map(sid, ("npc-courtyard-4", "npc-courtyard-5"))):
        cell = 0x2110000 + i * 0x10000
        body, slots, owner, model, layer, curve = [
            cell + n for n in (0x100, 0x3100, 0x3800, 0x4000, 0x5000, 0x6000)
        ]
        g.word(body + 76, label)
        g.word(body + 56, 1 + i)
        g.word(body + 344, label)
        g.word(cell, body)
        g.word(bucket + 16 + i * 8, cell)
        g.word(bucket + 20 + i * 8, 1 + i)
        g.word(body + 5352, slots)
        g.word(slots + 12, owner)
        g.word(owner, 0xD68F38)
        g.word(owner + 4, body)
        g.word(owner + 16, sid("base"))
        g.word(owner + 28, 16 << 16)
        g.word(body + 292, model)
        g.word(model + 8, layer)
        g.word(model + 152, 1)
        g.word(layer + 4, 2)
        g.word(layer + 12, sid("base"))
        g.word(layer + 48, 1 << 24)
        g.word(layer + 808, curve)
        people.append((label, owner, curve))
    g.word(bucket, 2)

    def ask(sid):
        g.word(argv, sid)
        g.word(out, 99)
        execute(0x2296A8, out, 1, argv)
        return u(out)

    results = []

    def reg(k):
        return int(g.cmd(f"p{k:x}"), 16) & 0xFFFFFFFF

    for stop in (0x5DB148, 0x5DB21C, 0x5DB2AC, 0x7CDAB0, 0x81B54):
        g.ok(f"Z0,{stop:x},4")
    controller = 0x21A0000
    labels = [
        "open-bk-rnk-ko-sleeper",
        "open-bk-rnk-ko-backhand",
        "open-bk-rnk-ko-backhand",
        "open-fw-rnh-backhand",
        "open-fw-rnh-haymaker",
        "open-fw-idc-1meter-headbutt",
        "open-fw-idc-1meter-kick",
    ]
    for i, name in enumerate(labels, 31):
        row = u(0xF42610 + (256 + i) * 4)
        clips = [
            sid(role + "-" + name + suffix)
            for role in ("hero", "npc")
            for suffix in ("-enter", "")
        ]
        assert clips[:2] == [
            sid(g.read(u(row + k), 96).split(b"\0", 1)[0].decode("ascii"))
            for k in (188, 192)
        ]
        assert clips[2:] == [u(row + k) for k in (196, 200)], (
            i,
            clips,
            [hex(u(row + k)) for k in (196, 200)],
        )
        assert u(row + 408) == 0 and u(u(u(row) + 0x10)) == 0x5FB404
        g.word(controller + 176, row)
        for j, (label, owner, curve) in enumerate(people):
            body = u(owner + 4)
            # Stop before descriptor installation, emulate only that
            # setter (+176). Mismatched generation cannot notify.
            for generation, expected in [(j + 2, 0), (j + 1, body)]:
                execute(
                    0x5DB0D8,
                    controller,
                    (row << 32) | (body - 0x100),
                    generation << 32,
                    1,
                    stop_at=0x5DB148,
                )
                assert reg(29) == expected and reg(27) == row
                g.ok(f"P1f={controller:016x}")
                execute(0x5DB1D4, stop_at=0x5DB2AC if expected else 0x5DB21C)
            vpc = u(u(u(row) + 0xBC))
            assert vpc == 0x5C6DE4
            execute(vpc, row)
            assert reg(3) == 1
            # Restart after unrelated facing normalization, sound and VFX;
            # stop at the two real dispatch boundaries, not after dispatch.
            for k, v in [
                (23, 0x2020100),
                (26, body),
                (27, row),
                (28, controller),
                (29, 0),
                (30, u(0xE17D38 - 30552)),
            ]:
                g.ok(f"P{k:x}={v:016x}")
            execute(0x5DB3F8, stop_at=0x7CDAB0)
            event = reg(4), u(reg(5)), u(reg(5) + 12), u(reg(6) + 12), u(reg(7) + 12)
            assert event == (0x46176A87, label, 3, 0, 0), event
            execute(0x5DB448, stop_at=0x81B54)
            packet = u(reg(3) + 4), u(reg(3) + 1976), reg(4)
            assert packet == (1, row, body), packet
            g.word(owner + 44, 0)
            assert ask(label) == 0
            # Seed the accepted descriptor at +44 (234C0C), not a made-up
            # NPC contact or a damage/death event.
            g.word(owner + 44, row)
            polls = []
            g.word(curve + 112, u(row + 184))
            for phase, ratio in [
                (1, 0.0),
                (2, 0.0),
                (2, 0.8999),
                (2, 0.9),
                (2, 1.0),
                (3, 0.0),
            ]:
                g.word(row + 352, phase)
                g.write(curve + 232, pack(">f", ratio))
                target, other = ask(label), ask(people[1 - j][0])
                assert (
                    target == int(phase == 1 or (phase == 2 and ratio < 0.9))
                    and not other
                )
                polls.append((phase, ratio, target, other))
            results.append(
                dict(
                    index=i,
                    row=hex(row),
                    name=name,
                    actor=f"{label:08x}",
                    gate=hex(vpc),
                    clips=[hex(c) for c in clips],
                    event=hex(event[0]),
                    arg_type=event[2],
                    packet_type=packet[0],
                    polls=polls,
                )
            )
            g.word(owner + 44, 0)
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
