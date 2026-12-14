#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: controller health, NPC manager and SS contact handle lifetime.

Isolated owner-supplied ELF. Uses real registration/health/death/lookup/removal,
supplies the process handle and receiver knowledge storage. Stop before the
hostility-dependent write. For the read, seed one explicit contact status.
No inference of exact destruction time, AI update or whole encounter.
"""
import argparse, json, shutil
from pathlib import Path
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run


def probe(g, u, execute):
    toc = u(0xE17D38 - 31868)
    manager = u(toc - 32732)
    assert manager == 0xEC3484
    cell, body, contacts, proc, argv, out = (
        0x2100000,
        0x2101000,
        0x2110000,
        0x2120000,
        0x2121000,
        0x2122000,
    )
    hp, game, clock, settings = 0x2320000, 0x2360000, 0x2370000, 0x2390000
    label = sid("npc-courtyard-4")
    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    g.word(clock + 12, 100)
    g.word(u(u(0xE1045C) - 32752), 0)
    g.word(u(0xE10024) - 32760, settings)
    g.word(body, 0xD67568)
    g.word(body + 76, label)
    g.word(body + 344, label)
    g.word(body + 48, cell)
    g.word(body + 56, 23)
    g.word(body + 9828, contacts)
    g.word(body + 348, hp)
    g.word(body + 44, 1 << 15)
    g.word(cell, body)
    g.word(argv, label)
    g.word(argv + 4, sid("player"))

    def reg(k):
        return int(g.cmd(f"p{k:x}"), 16) & 0xFFFFFFFF

    def put(k, v):
        g.ok(f"P{k:x}={v:016x}")

    def method(offset):
        return u(u(u(body) + offset))

    assert method(0x1B8) == 0x1B12E4 and method(0x128) == 0x3D308
    assert method(0x58) == 0x1B6C78 and method(0x5C) == 0x1CA9E4
    for stop in (0x227DFC, 0x227F68, 0x1D6748, 0x227990, 0x227A3C):
        g.ok(f"Z0,{stop:x},4")
    execute(0xA2374, hp)
    g.word(hp + 44, 100)
    execute(0xA2214, hp, 1)
    g.word(manager, 0)
    execute(0x1DE91C, manager, body)
    assert (u(manager), u(manager + 16), u(manager + 20)) == (1, cell, 23)
    rows = []
    for stage in ("registered", "defeated", "stale", "removed"):
        if stage == "defeated":
            execute(method(0x1B8), body, u(hp + 48))
        if stage == "stale":
            g.word(body + 56, 24)
        if stage == "removed":
            g.word(body + 56, 23)
            execute(0x1DDBE8, manager, body)
            assert reg(3) == 1 and u(manager) == 0
        execute(method(0x128), body)
        dead = reg(3)
        assert dead == int(stage != "registered")
        valid = stage in ("registered", "defeated")
        # Skip printable-name lookups, not the original ID/handle lookup.
        put(30, toc)
        put(29, label)
        put(26, 3)
        put(28, argv)
        execute(0x227DE0, stop_at=0x227DFC if valid else 0x227F68)
        assert reg(27) == (body if valid else 0)
        writes = []
        reads = []
        if valid:
            for i in range(3):
                g.word(argv + 8, i)
                put(27, body)
                put(26, 3)
                put(28, argv)
                # Supply the result of player-process lookup at 711028.
                execute(0x227E28, proc, stop_at=0x1D6748)
                assert (reg(3), reg(4), reg(5)) == (contacts, proc, i + 1)
                writes.append(reg(5))
                g.word(contacts + 32, i + 1)
                g.word(out, 99)
                put(31, label)
                put(30, toc)
                put(28, 0)
                put(27, out)
                execute(0x227890, stop_at=0x227A3C if i == 2 else 0x227990)
                assert u(out) == int(i == 2)
                reads.append(u(out))
        rows.append(
            dict(
                stage=stage,
                hp=u(hp + 44),
                dead=dead,
                count=u(manager),
                matched=valid,
                dispatch=writes,
                confirmed=reads,
            )
        )
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
