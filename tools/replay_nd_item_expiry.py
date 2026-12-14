#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 active-item attachment expiry. Use the owner's own hash-checked
ELF. Supplies an isolated object clock, item, state receiver, no callback
and the release flags. Tests only the Active state's E57FC substep, not
the full world, collision, collection or a live death in a campaign."""
import argparse, json, shutil, struct
from pathlib import Path
from replay_nd_message_button import run


def probe(g, u, go):
    world, clock, item, states, prior = (
        0x2200000,
        0x2210000,
        0x2220000,
        0x2230000,
        0x2240000,
    )
    vt = 0xD85E48
    assert [u(u(vt + i)) for i in (0x60, 0x84, 0x104, 0x110, 0x114)] == [
        0x708B9C,
        0x874BF8,
        0xE6D30,
        0x86EDC0,
        0x86ED04,
    ]
    g.word(u(u(0xE106F4) - 32768), world)
    g.word(world + 80, clock)
    g.write(clock + 20, struct.pack(">f", 0.016))
    g.word(item, vt)
    g.word(item + 64, states)
    target = u(u(0xE109C8) - 32516)
    assert g.read(u(u(0xE109C8) - 32520), 8) == b"Dropped\0"
    result = {}
    for name, enabled, pending, expected in (
        ("normal", 1, None, True),
        ("disabled", 0, None, False),
        ("higher-priority", 1, 3, False),
        ("lower-priority", 1, 5, True),
    ):
        g.word(item + 44, 0)
        g.word(states + 4, prior if pending is not None else 0)
        g.word(prior + 16, pending or 0)
        g.write(item + 552, struct.pack(">f", 0.1))
        g.write(item + 802, bytes([1, 1, 1, 0, 0, enabled]))
        records = []
        for tick in range(1, 9):
            go(0xE57FC, item)
            t = struct.unpack(">f", g.read(item + 552, 4))[0]
            detached = g.read(item + 803, 2) == b"\0\0"
            queued = u(states + 4) == target
            assert queued == bool(u(item + 44) & 0x800000)
            assert detached == (enabled and tick >= 7) and queued == (
                expected and tick >= 7
            )
            if queued:
                assert u(target + 12) == 0xFF44A856 and u(target + 16) == 4
            records.append(dict(tick=tick, timer=t, detached=detached, queued=queued))
        result[name] = records
    return result


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    args = p.parse_args()
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        p.error("qemu-system-ppc64 required")
    print(json.dumps(run(args.elf, qemu, probe), indent=2))
