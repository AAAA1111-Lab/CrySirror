#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Controlled 6FFBB0 supplied actor state, phase, world hit and node readers.
Pass the local BCAS20097 EBOOT.elf. Outside handlers stubbed in isolated
guest RAM; the real action and 6EE594 release flags run unmodified. Stops
at the request before queue insertion. No gameplay or asset dump."""
from replay_nd_message_button import run
from pathlib import Path
from struct import pack, unpack
import argparse, json, shutil, math


def test(g, u, execute):
    def emit(addr, *code):
        g.write(addr, pack(f">{len(code)}I", *code))

    def f(a, *vs):
        g.write(a, pack(f">{len(vs)}f", *vs))

    def ret(a, n):
        emit(a, 0x3C600000 | (n >> 16), 0x60630000 | (n & 65535), 0x4E800020)

    def vec(p):
        return unpack(">3f", g.read(p, 12))

    # actor + 0 = supplied phase, +4 = supplied state. F39E0 returns +16.
    obj, owner, actor = 0x2310000, 0x2320000, 0x2330000
    g.word(obj, 0xD836F8)
    g.word(obj + 160, 2)
    g.word(owner + 172, actor)
    f(actor + 16, -106.0, 9.5, 59.0, 1.0)
    emit(0x6EFDC0, 0xC0230000, 0x4E800020)
    emit(0x6EFD38, 0x80630004, 0x4E800020)
    emit(0xF39E0, 0x38630010, 0x7C4018CE, 0x4E800020)
    for a in (0x575744, 0x527BB8, 0xD78B0, 0x910630, 0x7E8748):
        ret(a, 0)
    # Record actual requested intervals without manufacturing a real dispatcher.
    # At trap read result, no request is submitted to a queue here.
    retout = u(u(0xE106D8) - 32768)
    called = u(u(0xE106D8) - 32764)
    for pc in (0x4FD72C, 0x6C5258):
        g.ok(f"Z0,{pc:x},4")
    rows = []
    for st, p, hit, result in [
        (0xA9BA4419, 0.8, None, "hold"),
        (0xA9BA4419, 0.8000001, None, "request"),
        (0x9FFE41B9, 0.5, None, "hold"),
        (0x9FFE41B9, 0.51, -1.0, "hold"),
        (0x9FFE41B9, 0.7, -1.0, "hold"),
        (0x9FFE41B9, 0.72, -1.0, "timeout"),
        (0x9FFE41B9, 0.51, 0.0, "contact"),
        (0x9FFE41B9, 0.58, 0.5, "contact"),
    ]:
        f(actor, p)
        g.word(actor + 4, st)
        g.write(actor + 768, b"\1")
        g.write(retout, b"\0")
        g.write(called, b"\0")
        row = dict(state=hex(st), phase=p, hit=hit)
        try:
            execute(0x6FFBB0, obj, owner)
        except RuntimeError:
            pc = int(g.cmd("p40"), 16)
            if pc == 0x4FD72C:
                row.update(request=hex(int(g.cmd("p4"), 16) & 0xFFFFFFFF))
            elif pc == 0x6C5258:
                row.update(
                    from_=vec(int(g.cmd("p3"), 16)), delta=vec(int(g.cmd("p4"), 16))
                )
                retpc = int(g.cmd("p43"), 16)
                f(actor + 8, hit)
                emit(0x2350000, 0xC0230008, 0x4E800020)
                g.ok(f"P3={actor:016x}")
                g.ok("P40=0000000002350000")
                g.ok(f"P43={retpc:016x}")
                g.cmd("c")
                assert int(g.cmd("p40"), 16) == 0x2000100
            else:
                raise
        row.update(release=[g.read(a, 1)[0] for a in (retout, called, actor + 768)])
        assert row.get("request") == (
            "0x9ffe41b9" if result == "request" else None
        ), row
        assert row["release"] == {"timeout": [1, 1, 1], "contact": [1, 1, 0]}.get(
            result, [0, 0, 1]
        ), row
        assert ("from_" in row) == (hit is not None), row
        if hit is not None:
            assert (
                math.dist(row["from_"], (-106, 9.6, 59)) < 1e-6
                and math.dist(row["delta"], (0, -0.1, 0)) < 1e-6
            ), row
        rows.append(row)
    # A braced handhold with a selected opposite edge (vtable D83848).
    # Check both the state request and release; no clock is advanced here.
    g.word(obj, 0xD83848)
    g.word(owner + 184, obj)
    for kind, mode in [(0, 0), (1, 2), (2, 1)]:
        g.word(obj + 160, kind)
        execute(0x6EEAD4, owner)
        assert int(g.cmd("p3"), 16) == mode
    g.word(obj + 160, 1)
    ret(0x3564D8, 0)
    g.write(obj + 273, b"\0")
    for st, p, request, cue, release in [
        (0x8D95336F, 0.8, None, 0, 0),
        (0x8D95336F, 0.8000001, 0x235901C2, 0, 0),
        (0x235901C2, 0.2, None, 0, 0),
        (0x235901C2, 0.2000001, None, 1, 0),
        (0x235901C2, 0.6, None, 1, 0),
        (0x235901C2, 0.6000001, None, 1, 1),
    ]:
        f(actor, p)
        g.word(actor + 4, st)
        g.write(retout, b"\0")
        g.write(called, b"\0")
        queued = None
        try:
            execute(0x6FFBB0, obj, owner)
        except RuntimeError:
            if int(g.cmd("p40"),16) != 0x4FD72C:
                raise
            queued = int(g.cmd("p4"), 16) & 0xFFFFFFFF
        flags = [g.read(a, 1)[0] for a in (retout, called, obj + 273)]
        assert (queued, flags) == (request, [release, release, cue]), (p, queued, flags)
        rows.append(dict(state=hex(st), phase=p, request=queued, flags=flags))
    return rows


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("elf", type=Path)
    ap.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = ap.parse_args()
    print(json.dumps(run(args.elf, args.qemu, test), indent=2))
