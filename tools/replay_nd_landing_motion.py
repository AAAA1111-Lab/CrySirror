#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolated GroundLanding pose and displacement curves.

Supply local EBOOT.elf, dc1/anim-player.bin and actor27/proto.pak. Use
the installed one-shot align keys, state metadata and original callbacks.
The two nodes, initial phase, facing, dt and owner are supplied; leaf
resolution, event scripts, live scheduling and collision are not under test.
No game code or art is written out.
"""
from pathlib import Path
from replay_nd_bar_hand_landing import original_channels
from audit_nd_particle_post import PAK
from struct import pack, unpack, unpack_from
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
import math, argparse, json, shutil


def fixture(g, u, execute, b, bank):
    w = lambda i: unpack_from(">I", b, i)[0]
    dt = 0.016
    a, clock, game, custom = 0x2300000, 0x23B0000, 0x2350000, 0x2370000
    inp, code = 0x2380000, 0x2008000

    def emit(pc, *insn):
        g.write(pc, pack(f">{len(insn)}I", *insn))

    def result(pc, val):
        emit(pc, 0x3C600000 | (val >> 16), 0x60630000 | (val & 0xFFFF), 0x4E800020)

    def launch(pc, *vals):
        g.write(inp, pack(f">{len(vals)}f", *vals))
        emit(
            code,
            *[0xC0000000 | (i + 1) << 21 | 11 << 16 | i * 4 for i in range(len(vals))],
            0x48000000 | ((pc - code - 4 * len(vals)) & 0x3FFFFFC),
        )
        g.ok(f"Pb={inp:016x}")

    def read(p, n=1):
        return unpack(f">{n}f", g.read(p, 4 * n))

    def setf(p, *vals):
        g.write(p, pack(f">{len(vals)}f", *vals))

    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    g.word(clock + 12, 1000)
    setf(clock + 20, 0.016)
    # Ordinary layer, no markers, event handlers or outside requests.
    # Keep the actor transform distinct from its identity local offset.
    g.word(a + 292, 0x233C000)
    emit(0x6B6380, 0x4E800020)
    g.write(u(u(0xE10574) - 31992), bytes(1))
    names = [
        "jump-long",
        "land-med^run-stumble",
        "land-hard^run-stumble",
        "land-hard^idle",
        "land-med^idle",
    ]
    periods, sample, _ = original_channels(g, execute, bank, names, base=0x3600000)
    refs = {}
    pages = [bank.u32(44 + 12 * i) for i in range(bank.u32(16))]
    for p in bank.items["ANIM"]:
        n = bank.text(max(x for x in pages if x <= p) + bank.u32(p - 28))
        if n in names:
            refs[n] = 0x3600000 + p - 32
    assert periods == dict(zip(names, [1.3, 1.9, 1.9, 1.1, 1.1]))
    info, keys, tmp = 0x2210000, 0x2345000, 0x2292000
    layer, old, new = 0x2340000, 0x2341000, 0x2342000
    head = layer + 808
    ident = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, 2)
    setf(layer + 0x800 + 72, 1.0)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, ident)
    # Already-bound leaves; skip descriptor resolution, not sampling.
    result(0x2E06E0, 1)
    g.write(info, b[w(0x1310 + 40) : w(0x1310 + 40) + 648])
    setf(tmp, 0.016)
    emit(0x2E0FF0, 0x4E800020)
    ctl = 0x233C000
    g.word(ctl + 4, layer + 0x800)
    g.word(ctl + 152, 1)
    g.word(ctl + 8, layer)

    def initnode(node, name, state, t=1.0, period=0.2):
        i = int(node == new)
        g.write(node, bytes(512))
        leaf = node + 0x400
        g.word(leaf - 4, 0xEF949D7D)
        g.word(leaf, sid(name))
        g.word(leaf + 8, refs[name])
        g.word(leaf + 12, 0)
        g.word(node + 112, w(state + 4))
        g.word(node + 120, w(state + 12))
        g.word(node + 172, custom + i * 512)
        g.write(custom + i * 512, b[w(state + 64) : w(state + 64) + 240])
        g.word(node + 124, leaf)
        setf(node + 140, 1.0 / periods[name] if periods[name] else 0.0)
        g.word(node + 192, 0x10000000)
        g.word(node + 204, 1)
        g.word(node + 244, info)
        g.word(node + 256, tmp + 0x300)
        fade = (period * (1.0 - t), period, t)
        setf(node + 208, *fade, *fade)
        g.write(node + 32, ident)
        g.write(node + 64, ident)
        g.write(node + 96, pack(">3I", keys, 0x2346000 + i * 0x400, 2))

    def nodes(ordered):
        g.write(
            layer + 800, pack(">4I", layer + 800, layer + 800, ordered[-1], ordered[0])
        )
        for i, node in enumerate(ordered):
            g.write(
                node,
                pack(
                    ">II",
                    ordered[i - 1] if i else head,
                    ordered[i + 1] if i + 1 < len(ordered) else head,
                ),
            )

    def advance(node, name, phase):
        setf(node + 232, phase)
        execute(0x2E27D0, node)
        x, y = [
            sample(name, 0x76655CC5, min(1.0, phase + i * 0.016 / periods[name]))
            for i in [0, 1]
        ]
        launch(0x2E4318, 0.016)
        execute(code, node, 0, 0, 0)
        return tuple(v - u for u, v in zip(x[8:11], y[8:11])), read(u(node + 100), 8)

    errors = dict(pose=0.0, motion=0.0, align=0.0, position=0.0, world=0.0)
    samples = {}
    total = 0
    assert u(u(0xD83088 + 8)) == 0x6F54F0 and u(u(0xD72098 + 8)) == 0x4FD9E8
    assert u(u(0xE106DC) - 32596) == 0x3E4CCCCD and u(u(0xE106DC) - 32624) == 0x3ECCCCCD
    for state in (0x12BF0, 0x12CC8, 0x12D10, 0x12C38, 0x12C80):
        assert w(state + 52) == w(state + 56) == 0
    for n, addr in zip(names[1:], (0x12CC8, 0x12D10, 0x12C38, 0x12C80)):
        assert sid(n) == w(addr + 20)
        for start, yaw in [(0.0, 0.0), (0.63, 2.48), (0.95, -1.71), (1.0, 0.0)]:
            g.write(
                a + 160,
                pack(
                    ">8f",
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    math.sin(yaw / 2),
                    0.0,
                    math.cos(yaw / 2),
                )
                + ident,
            )
            initnode(old, names[0], 0x12BF0)
            initnode(new, n, addr, 0.0, 0.2)
            setf(new + 220, 0.4, 0.4, 0.0)
            nodes([old, new])
            values = []
            sine, cosine = math.sin(yaw), math.cos(yaw)
            for k in range(math.ceil(periods[n] / dt)):
                p = min(start + k * dt / periods[names[0]], 1.0)
                t = min(k * dt / periods[n], 1.0)
                raw1, step1 = (
                    advance(old, names[0], p)
                    if u(head + 4) == old
                    else ((0.0,) * 3, (0.0,) * 3)
                )
                raw2, step2 = advance(new, n, t)
                hold = 0
                for nd in [new, old] if u(head + 4) == old else [new]:
                    launch(0x2E2A5C, dt)
                    execute(code, nd, 0, hold, 0)
                    hold = int(g.cmd("p3"), 16)
                execute(0x2E5010, layer)
                execute(0x2D6B60, ctl, 0x7339D08C, tmp + 512, tmp + 576, 0)
                local = read(tmp + 576, 3)
                execute(0x52AE9C, a)
                obs = read(a + 592, 3)
                # Compare sampled local and actor deltas against an independent
                # interpolation of raw align-channel point differences.
                k1 = k + 1
                pose = min(1.0, k1 * dt / 0.2)
                motion = min(1.0, k1 * dt / 0.4)
                x, y, z = ref = tuple(
                    (1.0 - motion) * a0 + motion * a1 for a0, a1 in zip(raw1, raw2)
                )
                errors["pose"] = max(errors["pose"], abs(read(new + 216)[0] - pose))
                errors["motion"] = max(
                    errors["motion"], abs(read(new + 228)[0] - motion)
                )
                errors["align"] = max(
                    errors["align"],
                    math.dist(step1[:3], raw1),
                    math.dist(step2[:3], raw2),
                )
                errors["position"] = max(errors["position"], math.dist(local, ref))
                errors["world"] = max(
                    errors["world"],
                    math.dist(obs, (x * cosine + z * sine, y, -x * sine + z * cosine)),
                )
                total += 1
                if k1 in (1, 17, 27) and start == 0.63:
                    values.append((k1, local, obs))
            if values:
                samples[n] = values
    assert total == 1504 and max(errors.values()) < 3e-6, (total, errors)
    return {
        "steps": total,
        "max_error": errors,
        "phase_063_yaw_248_local_world": samples,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("elf", "player", "proto"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    b = args.player.read_bytes()
    bank = PAK(args.proto)
    print(
        json.dumps(
            run(args.elf, args.qemu, lambda g, u, e: fixture(g, u, e, b, bank)),
            indent=2,
        )
    )
