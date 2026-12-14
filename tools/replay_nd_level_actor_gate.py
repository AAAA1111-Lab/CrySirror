#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Observe original BCAS20097 automatic SimpleActor creation and invalidation.

Requires the owner's EBOOT.elf. The original B4E40, 816C0, 811C0, 7EDC0,
D64D58+40 and 7095F0 / 7093D8 execute in the existing isolated PPU runner.
The supplied one-object group is parentless, unconditional, age 26. Scene
creation and teardown callbacks are observers, not a simulation of actual
rendering or user saves. Does not establish timing or task-condition behavior.
"""
import argparse
import json
from pathlib import Path
import shutil
import struct
from replay_nd_message_button import run


def probe(g, u, execute):
    level, group, table, obj, index, actor, script = (
        0x2180000 + n * 0x1000 for n in range(7)
    )
    toc = u(0xE17D38 - 32416)
    g.write(u(toc - 32752) + 114, b"\1")
    g.word(u(toc - 32740) + 292, 1000)
    g.word(level + 1252, group)
    g.word(level + 1188, 1000 - 26)
    g.word(group + 4, table)
    g.word(group + 8, 1)
    g.word(table, obj)
    g.word(obj + 0x30, 0x516A073B)
    g.word(obj + 0x3C, group)
    # Skip unrelated region dispatch, per-level bookkeeping and logging.
    g.write(0xB4B68, struct.pack(">2I", 0x38600000, 0x4E800020))
    for pc in [0xB4DE0, 0x9239A0, 0x923FBC]:
        g.word(pc, 0x4E800020)
    # Set +200 in the supplied receiver, return true. Neither callback
    # decides whether creation or live-handle invalidation is allowed.
    for pc in [0x80E00, 0xF555C]:
        g.write(pc, struct.pack(">4I", 0x38800001, 0x90830200, 0x38600001, 0x4E800020))
    g.word(index, actor)
    g.word(actor, 0xD64D58)
    assert u(u(0xD64D58 + 0x40)) == 0x1077C
    assert u(u(0xD64D58 + 0x5C)) == 0xF555C
    g.word(actor + 0x28, 0x516A073B)
    g.word(actor + 0x30, index)
    g.word(actor + 0x134, script)
    rt = u(0xE106F4)
    g.write(u(rt - 32740) + 4, b"\1")
    g.write(u(rt - 32688), b"\0")
    rows = []
    for flags in [0, 0x200000, 0x240000, 0x40000000]:
        for life, old, live in [("none", 0, 0), ("live", 42, 42), ("stale", 41, 42)]:
            for shown in [0, 1]:
                for ready in [0, 1]:
                    g.word(level + 16, (shown | ready << 3) << 24)
                    g.word(obj + 0x28, index if old else 0)
                    g.word(obj + 0x2C, old)
                    g.word(obj + 0x38, flags)
                    g.word(obj + 0x200, 0)
                    g.word(actor + 0x2C, 0x80008000)
                    g.word(actor + 0x38, live)
                    g.word(actor + 0x200, 0)
                    g.word(script + 0x44, 0)
                    g.word(u(rt - 32680), 0)
                    execute(0xB4E40, level, 1, 0, 16)
                    birth = u(obj + 0x200)
                    remove = u(actor + 0x200)
                    generation = u(actor + 0x38)
                    queue = u(u(rt - 32680))
                    reason = u(script + 0x44)
                    assert birth == int(
                        shown and ready and life != "live" and not flags & 0x40000000
                    )
                    assert remove == int(not shown and life == "live")
                    assert generation == (0 if remove else live)
                    assert queue == (actor if remove else 0)
                    assert reason == (u(u(0xE0FE20) - 32316) if remove else 0)
                    rows.append(dict(flags=f"{flags:08X}", handle=life, display=shown,
                                     ready=ready, create=birth, release=remove,
                                     generation=generation, reason=f"{reason:08X}"))
    return rows


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 not found; provide --qemu")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
