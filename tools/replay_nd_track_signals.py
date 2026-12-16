#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 SsTrackGroupProcess signal lists (supply local EBOOT ELF).

The two buffers model distinct contexts +44. The calls exercise only the
signal queue and seen/recent tables, not orchestration of the tracks or a
whole game. Sources are the two constant IDs at ss-museum +157xx. Lists
report pending count, retained count, seen(A), seen(B) or, for the last
three checks, seen(A), recent(A). The second buffer is a negative control.
"""
from pathlib import Path
from replay_nd_message_button import run
import struct, sys, shutil, json


def probe(g, u, go):
    p, q, out, tmp = 0x2310000, 0x2320000, 0x2330000, 0x2340000
    A, B = 0x1997397E, 0xC793118B
    emit = tmp + 64
    consume = tmp + 128
    g.word(tmp, 0)
    # Diagnostics have no implementation of the retail logging sink.
    g.word(0x7D0A34, 0x4E800020)
    # lfs f1,0(r9); branch into the unmodified original routine.
    # Both the post time and dispatch clock are zero in this probe.
    for pc, fn in ((emit, 0x7D94F8), (consume, 0x7D9E88)):
        g.write(pc, struct.pack(">II", 0xC0290000, 0x48000000 | ((fn - pc - 4) & 0x3FFFFFC)))

    def call(pc, *args):
        g.ok(f"P9={tmp:016x}")
        go(pc, *args)
        return int(g.cmd("p3"), 16) & 0xFF

    def flags(b):
        return [u(b + 448), u(b + 452), call(0x7D97D0, b, A), call(0x7D97D0, b, B)]

    for b in (p, q):
        go(0x7D8F60, b)
    trace = {"fresh": flags(p)}
    for val in (B, A, B):
        call(emit, p, val, 0, 0, 0)
    trace["queued"] = flags(p)
    for i in range(3):
        assert call(consume, p, out) == 1
        trace[str(i)] = flags(p)
    trace["other"] = flags(q)
    trace["same"] = flags(p)
    go(0x7D8A34, p)
    trace["reused"] = flags(p)
    call(emit, q, A, 0, 0, 1)
    assert call(consume, q, out) == 1
    trace["pulse"] = [call(0x7D97D0, q, A), call(0x7D98D0, q, A)]
    call(0x7D8A40, q)
    trace["cleared"] = [call(0x7D97D0, q, A), call(0x7D98D0, q, A)]
    call(emit, p, A, 0, 0, 0)
    assert call(consume, p, out) == 1
    call(0x7D99D0, p, A, 0)
    trace["forgotten"] = [call(0x7D97D0, p, A), call(0x7D98D0, p, A)]
    return trace


if __name__ == "__main__":
    qemu = shutil.which("qemu-system-ppc64")
    if len(sys.argv) != 2 or not qemu:
        raise SystemExit("Usage: replay_nd_track_signals.py EBOOT.elf (requires qemu-system-ppc64)")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
