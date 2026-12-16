#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: issue a scripted NPC destination, then observe its later use.
The native caller has already admitted the destination. No pathfinding,
animation scheduler, collision, or tick duration is emulated here.
"""
from pathlib import Path
import json
import shutil
import struct
import sys

from replay_nd_message_button import run


def probe(g, u, go):
    group, slot, skill, actor, dest, tracks, ctx_handle, state = (
        0x2310000 + i * 0x10000 for i in range(8)
    )
    ctx = group + 88
    waiter = skill + 164
    g.word(slot, group)
    g.word(group + 48, slot)
    g.word(group + 56, 42)
    g.word(ctx_handle, slot)
    g.word(ctx_handle + 4, 42)
    g.word(ctx + 1072, 3)
    for i in range(3):
        g.word(ctx + 1080 + i * 36 + 8, tracks + 16 * i)
        g.word(tracks + 16 * i + 4, i)
    g.word(actor + 80, state)
    g.word(state + 12, 123)
    # Leave the 292F4/ABE4C4 locator copy and 7BF898 waiter intact.
    # Stub debug reporting, actor notification and the external clock only.
    for pc in (0x2997C0, 0x1B116C, 0x7DCACC):
        g.word(pc, 0x4E800020)
    # Synthetic sentinel vector at the measured rooftop goal. This is
    # a copy test, not an attempt to reconstruct the full locator ABI.
    marker = struct.pack(">4f", -132.7041, 31.34564, 103.1683, 1.) + bytes(range(64))
    g.write(dest, marker)
    g.ok("Z0,1a61b4,4")
    go(0x29A2C8, skill, actor, dest, 0, 3, 0, ctx_handle, 1)
    assert (u(skill + 12), u(skill + 20), u(skill + 32)) == (0, 2, 3)
    assert g.read(skill + 48, 80) == marker
    assert u(waiter + 8) == slot and u(waiter + 12) == 42
    assert u(waiter + 16) == 1 and u(waiter + 20) & 0x40000000
    g.write(dest, bytes(80))
    go(0x299170, skill, actor, stop_at=0x1A61B4)
    args = [int(g.cmd(f"p{n:x}"), 16) for n in (3, 4, 6, 7)]
    assert args == [actor, skill + 48, 3, 0], args
    assert (u(skill + 12), u(skill + 24)) == (2, 123)
    assert g.read(args[1], 80) == marker
    assert u(waiter + 20) & 0x40000000
    return {"accepted": 3, "pending": 2, "waiter": 1, "copy_bytes": len(marker),
            "caller": "299170", "next": "1A61B4", "motion": args[2]}


if __name__ == "__main__":
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu or len(sys.argv) != 2:
        raise SystemExit("Usage: replay_nd_move_submit.py EBOOT.elf (requires qemu-system-ppc64)")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
