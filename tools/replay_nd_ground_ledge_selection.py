#!/usr/bin/env python3
"""Replay one ND_TRACE_GROUND_ACQUIRE group in the original 6CFE44.

The input list comes from the host, NOT the original broadphase. World
casts return miss. Neither fixture is a claim about a whole PS3 frame.
The disc executable must be supplied locally, never written or bundled.
"""
import argparse
import json
import math
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_ground_ledge_projection import traced_edges
from replay_nd_message_button import run


def supplied_point(row, mode):
    _, _, foot, _, a, b, _, _, _, host_t = row
    span = [y - x for x, y in zip(a, b)]
    if mode == "ap" and host_t is not None:
        t = host_t
    elif mode in ("p0", "p1"):
        t = float(mode == "p1")
    else:
        axes = (0, 2) if mode == "xz" else (0, 1, 2)
        length2 = sum(span[i]**2 for i in axes)
        along = sum(span[i] * (foot[i] - a[i]) for i in axes)
        t = min(1., max(0., along / length2)) if length2 else 0.
    return tuple(x + t * delta for x, delta in zip(a, span))


def isolate(g, u, execute, rows):
    ctl, refs, edges, array = (0x2340000 + i * 4096 for i in range(4))
    reg = lambda i: int(g.cmd(f"p{i:x}"), 16)
    xyz = lambda a: unpack(">3f", g.read(a, 12))
    count = len(rows)
    if not 1 <= count <= 64:
        raise ValueError("need 1..64 edges per request")
    foot, aim = rows[0][2:4]
    for i, row in enumerate(rows):
        _, _, p, h, a, b, top, wall, flags, _ = row
        if (p, h) != (foot, aim):
            raise ValueError("mixed launches")
        g.write(edges + 64*i, pack(">12f8x4H", *a, *b, *top, *wall, 65535, 65535, flags, i))
    g.write(array, pack(">3I", count, count, refs))

    # Save the returned f1 at [current ref + 2048], execute displaced
    # ld r2,40(r1) and return to the retail comparison. Private QEMU RAM
    # only. Preserve CR and all input registers.
    pc, tap = 0x6CFF6C, 0x2008000
    branch = lambda a, b: 0x48000000 | ((b - a) & 0x3fffffc)
    old = u(pc)
    if old != 0xE8410028 or u(pc + 4) != 0xFF9F0800:
        raise ValueError("unrecognized score call site")
    g.write(tap, pack(">3I", 0xD03D0800, old, branch(tap + 8, pc + 4)))
    g.word(pc, branch(pc, tap))
    g.write(0x2600010, pack(">f", -1.))
    g.write(0x2600020, bytes.fromhex("c02300004e800020"))  # lfs f1,0(r3); blr
    g.ok("Z0,6c5258,4")

    def select(vtable, mode):
        g.write(ctl, bytes(512))
        g.word(ctl, vtable)
        g.write(ctl + 144, pack(">8f", *aim, 0, *foot, 1))
        for i, row in enumerate(rows):
            p = supplied_point(row, mode)
            g.write(refs + 24*i, pack(">3I3f", edges + 64*i, 0, 0, *p))
            g.word(refs + 2048 + 24*i, 0x7fc00000)
        casts = []
        # This fixture expects at least one first-leg clearance check.
        execute(0x6CFE44, ctl, array, stop_at=0x6C5258)
        while reg(64) == 0x6C5258:
            lr = reg(67)
            if lr not in (0x6CCCA0, 0x4F6AC8) or len(casts) >= 2 * count:
                raise RuntimeError(f"unexpected cast: {lr:x}")
            casts.append(dict(lr=hex(lr), start=xyz(reg(3)), delta=xyz(reg(4))))
            g.ok("P3=0000000002600010")
            g.ok("P40=0000000002600020")
            g.cmd("c")
        if reg(64) != 0x2000100:
            raise RuntimeError(f"unexpected stop: {reg(64):x}")
        scores = [unpack(">f", g.read(refs + 2048 + 24*i, 4))[0] for i in range(count)]
        if not all(map(math.isfinite, scores)):
            raise RuntimeError("not all scores observed")
        best = min(range(count), key=scores.__getitem__)
        winner = None
        if reg(3):
            if reg(3) != refs + 24*best:
                raise RuntimeError("first minimum and selected ref disagree")
            winner = rows[best][1]
        return dict(selector=hex(u(u(vtable + 0x8C))), supplied=mode,
                    scores=scores, winner=winner, ap=xyz(ctl + 80) if winner else None,
                    casts=casts if mode == "xyz" else len(casts))

    try:
        return dict(scope="host-supplied edges; 6C5258 miss; no broadphase",
                    request=rows[0][0], edges=[row[1] for row in rows],
                    tests=[select(v, m) for v in (0xD813B8, 0xD81488)
                           for m in ("xyz", "xz", "ap", "p0", "p1")])
    finally:
        g.ok("z0,6c5258,4")
        g.word(pc, old)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--trace", type=Path, required=True)
    parser.add_argument("--request", type=int, default=1)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 is required")
    candidates = [row for row in traced_edges(args.trace) if row[0] == args.request]
    print(json.dumps(run(args.elf, args.qemu, lambda g, u, exe: isolate(g, u, exe, candidates)), indent=2))
