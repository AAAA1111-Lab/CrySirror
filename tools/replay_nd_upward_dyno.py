#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Measure BCAS20097's ordinary or forced upward hand transfer.

Read-only: pass the local executable, courtyard placement PAK, foreground
gate PAK and player-traversal-settings.bin. Nothing is written to the input
files. Run 5074B8 -> 506E98 in disposable PPU memory on supplied level then
foreground features (4FC568 group order, not a live broadphase stream);
the hand, projected stick, root and down pose are a controller fixture.
Use the stock non-extended mode and a clear scene service. Actor-pose query,
allocator and physics are fixtures, not emulated console services. The Rust
test exercises the same probes against the actual posed collision.
For --source forced-* omit the gate and use the indicated static placement
(visible tower wall: museum-belltower-ingame10; side/top-live controls:
museum-courtyard-1-ingame10). Run 58E1F0 with one active ledge action whose
hand AP is supplied at F40730. Sweeps after ranking still have empty results.
This does not execute the outer input/state machine or emulate a whole level.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, execute, p, gate, settings, source):
    forced = source.startswith("forced-")
    source = source.removeprefix("forced-")
    extra = 0 if forced else 16

    def setting(sid):
        k = settings.index(pack(">I", sid))
        addr, = unpack_from(">I", settings, k + 4)
        return settings[addr:addr + 4]

    def write_data(addr, data):
        for i in range(0, len(data), 512):
            g.write(addr + i, data[i:i + 512])

    def reg(i):
        return int(g.cmd(f"p{i:x}"), 16)

    def jump(pc, target):
        return 0x48000000 | ((target - pc) & 0x03FFFFFF)

    n, src, inputs, second, normal = [0x2310000 + x * 4096 for x in range(5)]
    code, clip = 0x20010C0, 0x2001100
    # Load v2 from r11 and v3 from r12 plus the two scalar parameters.
    g.write(code, pack(">5I", 0x7C4058CE, 0x7C6060CE, 0xC02B0010,
                       0xC04B0014, jump(code + 16, 0x506E98)))
    g.write(clip, pack(">2I", 0x7C4058CE, jump(clip + 4, 0x5074B8)))
    # 619250 initialization followed by the ten 6974A4 player overrides.
    base = 0xF503FC
    execute(0x618EC8, base)
    for offset, sid in [(180, 0xBB1261AB), (184, 0xDC59D8D3), (188, 0xD05F8DD7),
                        (192, 0x94F6D29B), (196, 0xA53A9F74), (200, 0xAC6E6A19),
                        (204, 0x73A16136), (208, 0x24CCF707), (220, 0x466F2111),
                        (268, 0x0B97C5EE)]:
        g.write(base + offset, setting(sid))
    limit, width = unpack(">2f", g.read(base + 184, 8))
    angle, = unpack(">f", g.read(base + 212, 4))
    assert g.read(base + 50, 1) == b"\1" and g.read(base + 225, 1) == b"\0"
    fac, refs = 0x2440000, 0x2480000
    h, = p.items["FEATURE_DB_2"]
    off, count = p.u32(h), p.u32(h + 4)
    assert (h, count) == ((0x2ADB8, 1143) if source == "tower" else (0x97270, 1962))
    geom = bytearray(p.b[off:off + count * 64])
    for i in range(extra):
        # Joint 1 in the lowered pose is the placed translation.
        j = 0x13298 + i * 64
        raw = gate.b[j:j + 64]
        assert unpack_from(">2H", raw, 60) == (0xA004, i)
        xyz = unpack_from(">6f", raw)
        world = [x + y for x, y in zip(xyz, (-140.4, 7.5, 62.5) * 2)]
        geom.extend(pack(">6f", *world) + raw[24:])
    # Supply the matched outgoing hand and tangent-plane input, never
    # an expected destination. The two higher static source cases isolate
    # the subsequent jumps on the same wall.
    if source == "gate":
        edge, origin = count + 11, (-140.34578, 9.247221, 61.197342)
        root, aim = (-139.84578, 7.817165, 61.197342), (0., 0.9940479, -0.10894447)
    elif source == "tower":
        edge, origin = 582, (-215.94602, 23.945068, 69.67308)
        root, aim = (-215.44602, 22.515068, 69.67308), (0., 1., 0.)
    elif source == "side":
        edge, origin = 23, (-138.39565, 11.836805, 60.70309)
        root, aim = (-137.89565, 10.406805, 60.70309), (0., 0.90783025, -0.41933786)
    elif source == "top-live":
        edge, origin = 27, (-137.59076, 13.597087, 59.343185)
        root, aim = (-137.59076, 12.16703, 59.843185), (0.00000012119348, 1., 0.)
    else:
        edge, origin = 27, (-137.79185, 13.597087, 59.34318)
        root, aim = (-137.79185, 12.167087, 59.84318), (0.000144888, 1., 0.)
    outward = unpack_from(">3f", geom, 64 * edge + 36)
    rot = math.atan2(-outward[0], -outward[2]) * 0.5
    write_data(fac, geom)
    write_data(refs, b"".join(pack(">6I", fac + i * 64, 0, 0, 0, 0, 0)
                               for i in range(count + extra)))
    g.write(src, pack(">3I", count + extra, count + extra, refs))
    g.write(0xF406E8, pack(">3I", fac + 64 * edge, 0, 0))
    g.write(0xF40700, bytes(16) + pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1) * 2)

    # Empty auxiliary pose. Supply allocations and trap the sweep batch.
    for pc in [0x5801B0, 0x6C3314, 0x6C33E0, 0x6C5A10, 0x3F8808, 0x3FB58C]:
        g.word(pc, 0x4E800020)
    g.write(0x910548, pack(">2I", 0x3C600235, 0x4E800020))
    g.write(0x3F6804, pack(">2I", 0x3C600236, 0x4E800020))
    g.write(0x2360000, pack(">4I", 0x2360100, 0x2364100, 0x2360100, 0x4000))
    filtered = 0x23A0000
    g.write(filtered, pack(">III", 0, 2048, 0x2520000))
    g.write(normal, pack(">4f", *outward, 0.))
    g.ok(f"Pb={normal:016x}")
    transform = pack(">8f", *root, 1., 0., math.sin(rot), 0., math.cos(rot))
    execute(clip, src, filtered, *unpack(">4Q", transform))
    g.write(inputs, pack(">6f", *origin, 1, width, angle))
    g.write(second, pack(">4f", *(m * limit for m in aim), 0))
    g.write(0x2020000 + 120, bytes(48))
    g.ok(f"Pb={inputs:016x}")
    g.ok(f"Pc={second:016x}")

    def expect(pc):
        assert reg(64) == pc, f"unexpected stop at {reg(64):x}"
        g.ok(f"z0,{pc:x},4")

    def name(ptr):
        ix, rem = divmod(ptr - fac, 64)
        assert rem == 0 and 0 <= ix < count + extra
        return f"post:{ix}" if ix < count else f"gate:{ix - count}"

    for addr in [0x5069AC, 0x506AF4, 0x506B34, 0x6C5A10]:
        g.ok(f"Z0,{addr:x},4")
    if forced:
        # D74738 + 2C dispatches to 598E40. One active scheduler link with
        # action owner kind 1 lets 58F5B4 resolve the static hand directly.
        state, actor, hold = 0x2400000, 0x2410000, 0x2420000
        sched, slot, action = 0x2430000, 0x24C0000, 0x24D0000
        g.word(state + 4, actor)
        g.word(actor + 6412, hold)
        g.word(hold, 0xD74738)
        g.word(hold + 172, actor)
        g.word(actor + 496, sched)
        g.word(sched + 80, slot)
        g.write(slot, pack(">2I", action + 20, action + 20))
        g.write(action + 20, pack(">2I", slot, slot))
        g.word(action + 16, hold)
        g.word(action + 8, 1)
        g.word(action + 4, 0)
        g.write(0xF40730, pack(">8f", *origin, 1., 0., math.sin(rot), 0., math.cos(rot)))
        assert u(u(0xD74738 + 44)) == 0x598E40
        execute(0x598E40, normal + 0x100, hold)
        assert math.dist(origin, unpack(">3f", g.read(normal + 0x100, 12))) < 1e-5
        execute(0x58F3A0, hold)
        assert reg(3) & 255 == 1
        g.write(base + 228, bytes([1]))
        execute(0x58E1F0, state, filtered, n, stop_at=0x5069AC)
    else:
        execute(code, filtered, 0, 0, 0, 0, 0, normal, n, stop_at=0x5069AC)
    expect(0x5069AC)
    nearby = u(reg(1) + 152)
    g.cmd("c")
    expect(0x506AF4)
    before = [(name(u(u(reg(22) + i * 48))),
               unpack(">f", g.read(reg(22) + i * 48 + 36, 4))[0])
              for i in range(reg(25))]
    g.cmd("c")
    if source == "tower":
        assert reg(64) == 0x2000100 and reg(3) == 0
        assert nearby == 4 and before == []
        return dict(nearby=nearby, candidates=before, hand=None)
    expect(0x506B34)
    order = [name(u(u(reg(29) + i * 48))) for i in range(reg(25))]
    if source == "gate":
        assert nearby == 18 and len(order) == 9 and "gate:9" not in order
        assert order[:4] == ["post:33", "gate:3", "gate:2", "gate:7"]
        expected = (-139.6949, 11.361377, 60.965637)
    elif source == "side":
        assert order == ["post:1721"]
        expected = (-138.27785, 13.103321, 60.01807)
    else:
        assert order == ["post:30"]
        expected = ((-137.59076, 15.32256, 59.42835) if source == "top-live"
                    else (-137.79161, 15.32256, 59.42835))
    g.cmd("c")
    expect(0x6C5A10)
    assert reg(5) == 4
    queries = []
    for i in range(4):
        addr = reg(3) + 144 * i
        q = unpack(">9f", g.read(addr, 36))
        queries.append((*q[:3], *q[4:7], q[8]))
        g.write(addr + 132, pack(">f", -1.))
    g.cmd("c")
    assert reg(64) == 0x2000100 and reg(3) == 1
    at = unpack(">3f", g.read(n + 32, 12))
    assert name(u(n)) == order[0]
    assert math.dist(at, expected) < 3e-5
    return dict(nearby=nearby, candidates=before, order=order, queries=queries, hand=at)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("placement", type=Path)
    parser.add_argument("gate", type=Path, nargs="?")
    parser.add_argument("settings", type=Path)
    parser.add_argument("--source", choices=("gate", "side", "top", "top-live", "forced-tower",
                                              "forced-side", "forced-top-live"), default="gate")
    args = parser.parse_args()
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    forced = args.source.startswith("forced-")
    if forced == (args.gate is not None):
        parser.error("provide the gate only for ordinary transfers")
    if args.source == "forced-tower":
        checked(args.placement, "d26d4c47f7e6e0cebeef4c092d52c6d534a55260139bfcd903c550c61304a807")
    else:
        checked(args.placement, "620cc538c3bd5a866cbb2400e5a14b28ec4d17efff83f3321fd7e6cdac9d5ea6")
    if not forced:
        checked(args.gate, "eba861f6362111419c8f9f2f064e4c1b4f91a3c9cd5d85f5f6dc8f02fb861482")
    settings = checked(args.settings, "0a66634d42f4497added4be895f9efb1d90609bb432a4f81fa9cc34d29bc00f4")
    p, gate = PAK(args.placement), None if forced else PAK(args.gate)
    out = run(args.elf, qemu, lambda g, u, go: probe(g, u, go, p, gate, settings, args.source))
    print(json.dumps(out, indent=2))


if __name__ == "__main__":
    main()
