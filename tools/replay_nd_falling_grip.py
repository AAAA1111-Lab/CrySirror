#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 falling catch to idle / shimmy. Owner's data only.
Isolated 2E3A50 edge and 2D6408 AP probes. Supply resolved, supported
leaves and a common identity grip frame. No live PS3 gesture, clearance,
control eligibility or starting phase is inferred by this fixture.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from
from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
from replay_nd_shimmy_stop import checked


def probe(g, u, execute, b, proto, hurt):
    def w(at):
        return unpack_from(">I", b, at)[0]

    def setf(at, *v):
        g.write(at, pack(f">{len(v)}f", *v))

    info, keys, tmp, code, base = 0x2210000, 0x2345000, 0x2292000, 0x2008000, 0x2400000
    layer, old, idle, move = 0x2340000, 0x2341000, 0x2342000, 0x2343000
    head = layer + 808
    ident = pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    setf(layer + 0x800 + 72, 1.0)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, ident)
    g.write(info, b[w(0x1310 + 40) : w(0x1310 + 40) + 648])
    g.word(layer + 792, info)
    # No database lookup or animation events, same as grip-seam probes.
    g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))
    g.word(0x2E0FF0, 0x4E800020)
    setf(tmp, 0.016)
    g.write(
        code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC))
    )
    fall, hang, slide = (
        "falling-ledge-grab",
        "ledge-hang-idle-base",
        "ledge-hang-strafe-r-med-hurt",
    )
    refs, periods, samples = {}, {}, {}
    for pkg, bank, names in [
        (proto, 0x2500000, (fall, hang)),
        (hurt, 0x3600000, (slide,)),
    ]:
        t, sample, _ = original_channels(g, execute, pkg, names, base=bank)
        periods.update(t)
        pages = [pkg.u32(44 + i * 12) for i in range(pkg.u32(16))]
        for pos in pkg.items["ANIM"]:
            name = pkg.text(max(x for x in pages if x <= pos) + pkg.u32(pos - 28))
            if name in names:
                refs[name] = bank + pos - 32
                samples[name] = sample
    assert periods[fall] == 2.0
    assert w(0x97B8 + 4) == sid("fall-grab-edge") and w(0x20B80) == sid(fall)
    assert w(0x9890 + 4) == sid("ledge-grab")
    array = w(0x97B8 + 48)
    assert w(array) == 36 and w(array + 4) == 0x67B0C
    g.write(base + array, pack(">II", w(array), base + w(array + 4)))
    for i in range(w(array)):
        e = w(array + 4) + i * 36
        g.write(base + e, b[e : e + 36])
        if e in [0x67B0C, 0x67B30, 0x67FF8]:
            dest = {0x67B0C: 0x99B0, 0x67B30: 0x9968, 0x67FF8: 0x9890}[e]
            assert w(e + 12) == w(dest + 4)
            g.word(base + e + 16, base + dest)
            g.write(base + dest, b[dest : dest + 72])
        c = w(e + 8)
        bound = w(c)
        assert w(c + 4) == 1 and w(c + 8) == 0
        g.word(base + e + 8, base + c)
        g.write(base + c, pack(">3I", base + bound, 1, 0))
        g.write(base + bound, b[bound : bound + 12])
    g.word(old + 112, w(0x97B8 + 4))
    g.word(old + 120, 0x44)
    g.word(old + 156, base + array)
    g.word(old + 136, 40)
    g.word(old + 244, info)
    rows = {}
    for request, record, first in [
        ("ledge-shimmy-left", 0x67B0C, 0.12),
        ("ledge-shimmy-right", 0x67B30, 0.12),
        ("auto", 0x67FF8, 1.0),
    ]:
        assert w(record) == sid(request) and w(record + 4) == 0x80
        for phase in [0.0, 0.119, 0.12, 0.121, 0.45, 0.994, 1.0]:
            setf(old + 232, phase)
            execute(0x2E3A50, old, sid(request), info)
            got = int(g.cmd("p3"), 16)
            assert got == (base + record if phase >= first else 0), (
                request,
                phase,
                hex(got),
            )
            rows.setdefault(request, []).append([phase, bool(got)])

    def params(offset):
        return unpack_from(">f", b, offset + 24)[0]

    release = params(0x67FF8)
    direct = params(0x67B30)
    assert (
        abs(release - 0.8) < 1e-6
        and abs(direct - 0.2) < 1e-6
        and abs(params(0x68680) - direct) < 1e-6
    )
    for tag, active in [
        ("auto", [old, idle]),
        ("interrupted", [old, idle, move]),
        ("direct", [old, move]),
    ]:
        g.write(layer + 800, pack(">4I", layer + 800, layer + 800, active[-1], old))
        for i, node in enumerate(active):
            name, state, interval = {
                old: (fall, 0x97B8, 0.1),
                idle: (hang, 0x9890, release),
                move: (slide, 0x9968, direct),
            }[node]
            assert w(state + 12) == 0x44
            leaf = node + 0x400
            g.write(node, bytes(512))
            g.write(
                node,
                pack(
                    ">II",
                    active[i - 1] if i else head,
                    active[i + 1] if node != active[-1] else head,
                ),
            )
            g.write(leaf - 4, pack(">5I", 0xEF949D7D, sid(name), 0, refs[name], 0))
            g.word(node + 112, w(state + 4))
            g.word(node + 120, w(state + 12))
            g.word(node + 124, leaf)
            g.word(node + 192, 0x10000000)
            g.word(node + 204, 2)
            g.word(node + 244, info)
            g.word(node + 256, tmp + 0x300)
            clock = (0.0 if node == old else interval, interval, float(node == old))
            setf(node + 208, *clock, *clock)
            g.write(node + 32, ident)
            g.write(node + 64, ident)
            g.write(node + 96, pack(">3I", keys, 0x2346000 + i * 0x400, 2))
        target = []
        for tick in range(51 if tag == "auto" else 14):
            expected = None
            for node in active:
                name, phase = {
                    old: (fall, 0.86 if tag == "direct" else 1.0),
                    idle: (hang, 0.0),
                    move: (slide, 0.0),
                }[node]
                period = 1.2 if node == move else periods[name]
                phase = min(1.0, phase + 0.016 * tick / period)
                setf(node + 232, phase)
                execute(0x2E27D0, node)
                p = samples[name](name, 0xEB87513F, phase)
                assert math.dist(p[4:8], (0.0, 0.0, 0.0, 1.0)) < 1e-5
                q = [-f for f in p[8:11]]
                if not expected:
                    expected = q
                else:
                    t = min(1.0, tick * 0.016 / (direct if node == move else release))
                    a = t * t * (3 - 2 * t)
                    expected = [x + (y - x) * a for x, y in zip(expected, q)]
            if tick:
                hold = 0
                for node in reversed(active):
                    g.ok(f"P9={tmp:016x}")
                    execute(code, node, 0, hold, 0)
                    hold = int(g.cmd("p3"), 16)
                execute(0x2E5010, layer)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            got = unpack(">3f", g.read(tmp + 544, 12))
            assert math.dist(got, expected) < 1e-5, (tag, tick, got, expected)
            target.append(got)
        rows[tag + "-ap"] = target
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for param in ("elf", "player", "proto", "hurt"):
        parser.add_argument(param, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    player = checked(
        args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"
    )
    checked(
        args.hurt, "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d"
    )
    checked(
        args.proto, "d3cbb55449bbd9a6557139bb853f386c2de33e6b65379392321634903578acfe"
    )
    data = run(
        args.elf,
        args.qemu,
        lambda g, u, e: probe(g, u, e, player, PAK(args.proto), PAK(args.hurt)),
    )
    print(json.dumps(data, indent=2))
