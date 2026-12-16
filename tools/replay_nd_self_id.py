#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: resolve an event receiver identity inside the calling SS frame.

Use installed, integrity-checked 01.00 EBOOT ELF only. In a temporary
PPU guest, supply a two-frame script stack, process references and IDs.
Exercise both original wrappers and their actual self-lookup paths;
only symbol formatting and error reporting are replaced by returns.
"""
import json
from pathlib import Path
import shutil
import sys

from replay_nd_message_button import run


def probe(g, u, go):
    stack, output, args = 0x2310000, 0x2320000, 0x2330000
    toc = u(0xe17d38 - 30264)
    g.word(toc - 32332, stack)
    g.word(0x84A540, 0x4E800020)
    g.word(0x7CFA48, 0x4E800020)
    g.word(args, 0xFFB75566)
    for i, identity in enumerate((0xADCFFE3D, 0x2CEDB59F)):
        script = 0x2340000 + 0x1000 * i
        slot, obj = script + 0x100, script + 0x200
        g.word(stack + i * 16, script)
        g.word(script + 12, slot)
        g.word(script + 16, 42)
        g.word(slot, obj)
        g.word(obj + 56, 42)
        g.word(obj + 76, identity)
    results = []
    for active, generation, expected in (
        (0, 42, 0xADCFFE3D), (1, 42, 0x2CEDB59F),
        (1, 43, 0), (-1, 42, 0),
    ):
        g.word(stack + 256, active & 0xffffffff)
        g.word(0x2341200 + 56, generation)
        for fn in (0x144838, 0x1447BC):
            g.word(output, 0xDEADBEEF)
            go(fn, output, 1, args)
            result = u(output)
            assert result == expected, (hex(fn), active, generation, hex(result))
            results.append([hex(fn), active, generation, hex(result)])
    return results


if __name__ == "__main__":
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu or len(sys.argv) != 2:
        raise SystemExit("Usage: replay_nd_self_id.py EBOOT.elf (requires qemu-system-ppc64)")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
