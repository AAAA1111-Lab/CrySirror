#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolate the ordinary player focus slot and the pivot lens.

Pass the hash-checked EBOOT.elf. In emulated memory only, supply unparented
movement, no special tag, no script override and controlled support fractions.
Observe the new cast arguments at 6C4620 and the result of 52A674/5291C4.
Independently run 3639DC/36370C for known slot positions. Not a PS3
playthrough; this does not measure how often a live query completes.
"""
from pathlib import Path
from replay_nd_message_button import run
from struct import unpack, pack
import json, shutil, math


def fixture(g, u, execute):
    a, focus, game, clock, src = range(0x2300000, 0x2350000, 0x10000)

    def floats(a, *v):
        g.write(a, pack(f">{len(v)}f", *v))

    def read(a, n):
        return unpack(f">{n}f", g.read(a, n * 4))

    def emit(a, *v):
        g.write(a, pack(f">{len(v)}I", *v))

    def vector(pc, addr):
        emit(pc, 0x3D600000 | (addr >> 16), 0x616B0000 | (addr & 65535), 0x7C4058CE, 0x4E800020)

    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    floats(clock + 20, 0.016)
    floats(u(u(0xE10574) - 32104) + 132, 0.016)
    g.word(a, 0xD72488)
    g.word(a + 316, focus)
    execute(0x88950, focus, a + 324)
    execute(0x88364, focus)
    assert u(u(0xD72488 + 0x188)) == 0x52A674 and u(u(0xD72488 + 0x19C)) == 0x5786C4
    # No entity tag, no moving platform, +19c sampled explicitly.
    # A normal +19c owner with no script answer; slots refresh over the fallback +19c path.
    g.word(u(0xD72488 + 0x19C), 0x5291C4)
    vector(0xF39E0, src)
    # Work in simulated process memory. Isolate previous support result vs current query submission.
    for func in (0x6C3314, 0x3AA938, 0x98AAC, 0x6C4620):
        emit(func, 0x4E800020)
    emit(0x6C40FC, 0x3D600234, 0xC02B0020, 0x4E800020)
    # actor Move discriminator only
    emit(0x52A97C, 0x38600001)

    emit(0x5418F8, 0x38000000, 0x90030000, 0x90030004, 0x90030008, 0x9003000C, 0x4E800020)
    emit(0x708EF0, 0x38600000, 0x4E800020)
    ops = [0x3D600234, 0xD02B0060, 0xD04B0064]
    for reg, ofs in ((4, 64), (5, 80), (7, 112)):
        for i in range(0, 16, 4):
            ops.extend([0x81400000 | (reg << 16) | i, 0x914B0000 | (ofs + i)])
    emit(0x6C4620, *ops, 0x4E800020)
    rows = []
    for frac in (None, 0.0, 0.25, 1.0 / 3.0, 0.4, 0.5, 0.6, 0.7, 0.75, 1.0, -1.0):
        emit(0x3A6F98, 0x38600000 if frac is None else 0x38600001, 0x4E800020)
        floats(src + 32, frac or 0.0)
        g.write(focus + 56, bytes([4, 0]))
        for x, y, z in [
            (1.0, 2.0, 3.0),
            (1.0, 2.0, 3.0),
            (1.0, 2.0, 3.0),
            (1.0, 2.0, 3.0),
            (1.12, 2.4, 3.1),
            (1.19, 2.7, 3.2),
            (1.22, 2.96, 3.4),
            (1.22, 4.96, 4.4),
            (1.0, 9.0, 5.0),
            (1.0, 9.0, 13.0),
        ]:
            floats(src, x, y, z, 1.0)
            execute(0x52A674, a)
            assert (
                math.dist(read(src + 64, 10), [x, y + 0.7, z, 1.0, 0.0, -1.5, 0.0, 0.0, 0.2, 0.0])
                < 1.0e-5
                and u(src + 112) == 0x11E
            )
            rows.append(
                dict(
                    cast=read(src + 64, 10),
                    mask=hex(u(src + 112)),
                    frac=frac,
                    input=[x, y, z],
                    slot=read(focus + 32, 3),
                )
            )
    return rows


def lenses(g, u, execute):
    cam, owner, request, rec, tab, proc, stub, anchor, source, out = range(
        0x2300000, 0x23A0000, 0x10000
    )

    def floats(a, *v):
        g.write(a, pack(f">{len(v)}f", *v))

    def read(a, n):
        return unpack(f">{n}f", g.read(a, n * 4))

    vtable = u(u(0xE10320) - 32768)
    assert u(u(vtable + 0x98)) == 0x3639DC and u(u(vtable + 0x70)) == 0x36370C
    g.word(cam, vtable)
    g.word(owner, tab)
    g.word(owner + 48, rec)
    g.word(owner + 56, 47)
    g.word(rec, owner)
    g.word(tab + 0x44, proc)
    g.word(proc, stub)
    g.word(proc + 4, 0xE17D38)
    g.write(
        stub, pack(">3I", 0x3C600000 | (anchor >> 16), 0x60630000 | (anchor & 65535), 0x4E800020)
    )
    g.write(anchor + 56, bytes([4]))
    g.write(source, bytes(80))
    a = []
    # Installed +1ACE0 and +1C1C0 pose values, latter a synthetic pivot control.
    for pos, rot, fov in [
        (
            (-7.417709827423096, 5.37886905670166, -28.858030319213867),
            (0.05758090689778328, 0.8351085186004639, -0.08908817172050476, 0.5397605895996094),
            75.0,
        ),
        (
            (-7.15799617767334, 5.247084140777588, -31.792760848999023),
            (0.10819347947835922, 0.6336237192153931, -0.09011727571487427, 0.7607194185256958),
            90.0,
        ),
    ]:
        g.write(request, bytes(224))
        floats(request + 48, *pos, 1.0, *rot)
        floats(request + 32, fov)
        for offset in [(0.0, 0.0, 0.0), (0.0, 1.0, 0.0), (1.0, 2.0, 3.0)]:
            floats(request + 16, *offset, 0.0)
            execute(0x3639DC, cam, owner, request)
            assert u(cam + 104) == request
            assert read(cam + 304, 3) == pos, (read(cam + 304, 4), pos)
            for pt in [(-0.92, 2.45, -30.73), (-2.75, 2.2, -32.38), (0.0, 1.0, 0.0)]:
                floats(anchor + 32, *pt, 1.0)
                execute(0x36370C, out, cam, source)
                a.append(
                    dict(
                        pos=pos,
                        rot=rot,
                        offset=offset,
                        pt=pt,
                        lens=read(out, 8),
                        hfov=read(out + 64, 1),
                    )
                )
    return a


if __name__ == "__main__":
    import argparse

    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 not found")
    print(
        json.dumps(
            dict(focus=run(args.elf, args.qemu, fixture), lenses=run(args.elf, args.qemu, lenses))
        )
    )
