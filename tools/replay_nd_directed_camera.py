#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolate BCAS20097 camera durations, not scene activation or final pixels.

Supply an owner's local EBOOT.elf. Begin activation at 354F40 after the
factory returned a new controller (no priority-9 special case). For release,
give 3564E0 a real linked list layout and stop before its call to 353E90.
Witness the prepared request at 33DFDC using the regular replacement tail.
This deliberately does not run the allocator or live camera stack.
"""
import json, shutil, struct, sys
from pathlib import Path
from replay_nd_message_button import run


def probe(g, u, go):
    head, p, q, slot, stub = 0x2100000, 0x2110000, 0x2120000, 0x2130000, 0x2000800
    owner, other = 0x59346DD5, 0xF1E58AD4
    toc = u(0xE102F0)
    g.word(toc - 32752, head)
    g.word(toc - 32760, slot)
    g.word(slot, 3)
    g.write(stub, struct.pack(">II", 0xC0290000, 0x48000000 | ((0x3564E0 - stub - 4) & 0x3FFFFFC)))

    def reg(i, v):
        g.ok(f"P{i:x}={v:016x}")

    def read(i):
        return int(g.cmd(f"p{i:x}"), 16) & 0xFFFFFFFF

    def tail(seconds, params=0):
        g.write(p + 28, struct.pack(">f", seconds))
        for i, v in [(18, params), (19, params), (21, 0), (22, p), (23, q), (30, toc), (66, 0)]:
            reg(i, v)
        go(0x354F40, stop_at=0x33DFDC)
        assert read(3) == q and read(4) == 1
        return [u(read(5)), read(6)]

    g.ok("Z0,33dfdc,4")
    g.ok("Z0,353e90,4")
    out = {"entry": [], "release": []}
    for t in (0.0, 0.5, 2.0, 3.0):
        pair = tail(t)
        assert pair == [int(300 * t), int(t == 0)], pair
        out["entry"].append(pair)
        for requested in (owner, other, 0x12345678):
            for node, fields in [(head, (p, q)), (p, (q, head)), (q, (head, p))]:
                g.write(node, struct.pack(">II", *fields))
            for node, key in [(p, owner), (q, other)]:
                g.write(node + 12, struct.pack(">II", key, 0x9CBEA779))
                g.write(node + 32, bytes(8))
            g.write(slot + 8, struct.pack(">f", t))
            reg(9, slot + 8)
            go(stub, requested, stop_at=0x353E90 if requested == owner else 0x2000100)
            retire = [bool(u(n + 36) & 0x80000000) for n in (p, q)]
            assert retire == [requested == owner, requested == other]
            if requested == owner:
                param = read(5)
                raw = [u(param + i) for i in (0, 4, 8)]
                assert raw == [*pair, 0], raw
                assert tail(0.25, param) == pair
            else:
                assert read(3) == int(requested == other)
            out["release"].append([t, hex(requested), retire, pair if requested == owner else None])
    return out


if __name__ == "__main__":
    qemu = shutil.which("qemu-system-ppc64")
    if len(sys.argv) != 2 or not qemu:
        raise SystemExit(
            "Usage: replay_nd_directed_camera.py EBOOT.elf (requires qemu-system-ppc64)"
        )
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
