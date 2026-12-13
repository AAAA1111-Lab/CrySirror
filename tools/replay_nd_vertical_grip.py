#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check vertical ledge grips on isolated BCAS20097 PPU sections.

Supply resolved support, phase and binding. No live foot sweep, direction
selection or retail request time is inferred. No game data is distributed.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from replay_nd_bar_hand_landing import original_channels, load_proto
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
from replay_nd_shimmy_stop import checked


def frames(g, u, execute, b):
    """53C194 / 535F88 predictions, 539590 receiver handoff and timing."""

    def word(k):
        return unpack_from(">I", b, k)[0]

    def put(r, x):
        g.ok(f"P{r:x}={x:016x}")

    def fetch(at, n=8):
        return unpack(">" + str(n) + "f", g.read(at, 4 * n))

    def tr(*args):
        return pack(">8f", *args)

    def emit(addr, *code):
        g.write(addr, pack(f">{len(code)}I", *code))

    def close(a, b):
        assert math.dist(a, b) < 2e-5, (a, b)

    base = 0x2450000
    local, delta, out = base + 0x500, base + 0x600, base + 0x800
    st, layer, node, custom = (base + x * 4096 for x in range(2, 6))
    ident = tr(0, 0, 0, 0, 0, 0, 0, 1)
    g.write(0xF40700, bytes(16) + ident * 2)
    g.write(0xF504DC, b"\1")
    stops = (0x539A14, 0x539B48)
    for pc in stops:
        g.ok(f"Z0,{pc:x},4")
    # 527EB8 supplies the linked current state's custom object. Use the
    # actual bytes at anim-player state+64. Bypass unrelated event emission.
    emit(0x527EB8, 0x3C600245, 0x38635000, 0x4E800020)
    emit(0x53603C, 0x4E800020)
    g.word(layer + 808, node)

    records = []

    execute(0x53C194, base)
    table = int(g.cmd("p3"), 16)
    assert table == u(u(0xE1058C) - 32428)
    assert u(base) == 57
    g.write(base, bytes(16) + ident * 2)
    for state, following, index, direction in (
        (0x167D8, 0x16820, 2, 1),
        (0x16700, 0x16868, 2, 1),
        (0x168B0, 0x16A18, 3, -1),
        (0x16988, 0x169D0, 3, -1),
    ):
        for hanging in range(2):
            g.write(u(u(0xE10588) - 32732) + 256, bytes([hanging]))
            req = table + index * 112
            assert u(req + 84) == (0x9D9E8E87 if direction > 0 else 0x2F49AF32)
            assert u(req + 88) == 1
            g.word(st + 32, req)
            execute(0x58CCB8, st + 304)
            execute(0x29B6C, local, st + 304)
            execute(0x535F88, delta, req, local)
            execute(0x292F4, st + 224, base)
            execute(0x29940, st + 224, delta)

            close(fetch(delta, 3), (0, 0.5 * direction, 0))
            g.write(
                st + 48, bytes(16) + ident + tr(0.09, 0.69 * direction, -0.1, 0, 0, 0.6, 0, 0.8)
            )
            g.write(st + 417, bytes([1]))
            # Off-axis receiver distinguishes a retained prediction from an
            # immediate snap. Use the loaded state's real Auto successor.
            transitions = word(state + 48)
            auto = word(transitions + 4) + 36
            assert word(auto) == sid("auto") and word(auto + 12) == word(following + 4)
            start = (0.7 if hanging else 0.0) if direction > 0 else (0.4 if hanging else 0.6)
            key = word(state + 4)
            g.word(st + 400, key)
            custom_at = word(state + 64)

            g.write(custom, b[custom_at : custom_at + 284])
            g.word(st + 408, 0xBF800000)
            for phase in [0.0, 0.125, 0.25, 0.375, 0.5, 0.55, 0.6, 0.7, 0.8, 0.9, 0.95, 1.0]:
                g.word(node + 112, key)
                g.write(node + 232, pack(">f", phase))
                for reg, val in [(22, layer), (25, st), (30, u(0xE10588)), (31, st)]:
                    put(reg, val)
                execute(0x5398B0, stop_at=0x539A14)
                holder = int(g.cmd("p4"), 16)
                execute(0x29B6C, out, holder)

                close(fetch(st + 408, 1), (start,))
                if start > 0:
                    t = max(0.0, (phase - start) / (1.0 - start))
                else:
                    t = min(1.0, 2.0 * phase)
                t = t * t * (3.0 - 2.0 * t)
                # Vertical requests take E5A28 without the 539E54
                # bearing correction seen in ordinary outside corners.
                alpha = t * math.atan2(0.6, 0.8)
                close(fetch(out, 8)[4:], (0.0, math.sin(alpha), 0.0, math.cos(alpha)))
                close(fetch(out, 3), (0.09 * t, direction * (0.5 + 0.19 * t), -0.1 * t))
                records.append(
                    dict(
                        state=hex(state),
                        hanging=hanging,
                        phase=phase,
                        point=fetch(out, 3),
                        rotation=fetch(out, 8)[4:],
                    )
                )
            g.word(node + 112, word(following + 4))
            for reg, val in [(22, layer), (25, st), (30, u(0xE10588)), (31, st)]:
                put(reg, val)
            execute(0x5398B0, stop_at=0x539B48)
            assert int(g.cmd("p4"), 16) == st + 48
    for pc in stops:
        g.ok(f"z0,{pc:x},4")

    return records


def solve(g, u, execute, b, proto):
    """2E2A5C / 2D6408. Supply a terminal leaf and free idle at their
    boundary phases. 2E06E0 is a database lookup: use resolved ANIMs.
    Only weights advance, never the supplied edge or channel phases."""
    names = [
        "climb-down--^idle",
        "climb-up--^idle",
        "ledge-jump-up-short--end",
        "climb-down",
        "climb-up",
        "ledge-jump-up-short--mid",
        "ledge-hang-idle-base",
    ]
    base = 0x2500000
    periods, _, _ = original_channels(g, execute, proto, names, base=base)
    pages = [proto.u32(44 + i * 12) for i in range(proto.u32(16))]
    refs = {
        proto.text(max(x for x in pages if x <= at) + proto.u32(at - 28)): base + at - 32
        for at in proto.items["ANIM"]
    }

    def word(k):
        return unpack_from(">I", b, k)[0]

    def read(k, n=3):
        return unpack(f">{n}f", g.read(k, n * 4))

    info, keys, tmp, code = 0x2210000, 0x2345000, 0x2292000, 0x2008000
    layer, old, idle = 0x2340000, 0x2341000, 0x2342000
    head = layer + 808
    ident = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.0))
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, ident)
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    g.write(info, b[word(0x1310 + 40) : word(0x1310 + 40) + 648])
    g.write(tmp, pack(">f", 0.016))
    g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC)))
    rows = []
    # Paired authored handovers. The previous leaf is held at phase 1
    # and both frames at the receiver. The second node ticks through
    # its one-shot terminal keys for the 0x80 type-2 transitions.
    pairs = [
        (0, 0x16A18, 0xB9184, 0x9890, True, False),
        (1, 0x16820, 0xB7BA8, 0x9890, True, False),
        (2, 0x9E78, 0x6C734, 0x9890, False, False),
        (3, 0x168B0, 0xB8330, 0x16A18, True, True),
        (3, 0x16988, 0xB8B38, 0x169D0, False, False),
        (4, 0x167D8, 0xB78E4, 0x16820, True, True),
        (4, 0x16700, 0xB70F8, 0x16868, False, False),
        (5, 0x9E30, 0x6C0EC, 0x9E78, False, False),
    ]
    for j, state, tr, to, old_mirror, new_mirror in pairs:
        approach = j >= 3
        incoming = names[j - 3] if approach else names[-1]
        g.write(layer + 800, pack(">4I", layer + 800, layer + 800, idle, old))
        fade, _, phase = unpack_from(">3f", b, tr + 24)
        assert word(tr + 4) == (0x80 if approach else 0x200)
        assert word(tr + 12) == word(to + 4)
        assert abs(fade - ((0.1 if j == 5 else 0.2) if approach else 0.4)) < 1e-6
        assert abs(phase - (0.04 if j < 2 else 0.0)) < 1e-6
        points = []
        for idx, (node, prev, nxt, sta, at, n, mirror) in enumerate(
            (
                (old, idle, head, state, 1.0, names[j], old_mirror),
                (idle, head, old, to, phase, incoming, new_mirror),
            )
        ):
            g.write(node, bytes(512))
            leaf = node + 0x400
            # Jump tree resolves through instance+208: use supplied selected leaf.
            src = (
                b.index(pack(">2I", 0xEF949D7D, sid(n.replace("jump-up-short", "jump-up-long"))))
                + 4
            )
            g.write(leaf - 4, b[src - 4 : src + 20])
            g.word(leaf, sid(n))
            g.word(leaf + 8, refs[n])
            g.word(leaf + 12, 0)
            g.write(node, pack(">II", nxt, prev))
            g.word(node + 120, word(sta + 12))
            g.word(node + 124, leaf)
            g.write(node + 140, pack(">f", 1.0 / periods[n]))
            g.word(node + 192, 0x10000000 | (int(mirror) << 27))
            g.word(node + 204, (2 if approach else 4) if idx else 1)
            g.word(node + 244, info)
            t = [fade if idx else 0.0, fade, 0.0 if idx else 1.0]
            g.write(node + 208, pack(">7f", *t, *t, at))
            g.write(node + 32, ident)
            g.write(node + 64, ident)
            g.write(node + 96, pack(">3I", keys, 0x2346000 + idx * 0x400, 2))
            execute(0x2E27D0, node)
            execute(0x2D5C80, node + 0x800, node, tmp + 192)
            points.append(read(tmp + 192))
        count = math.ceil(round(periods[incoming], 5) / 0.016) if approach else 25
        for step in range(count + 1):
            if step:
                hold = 0
                for node in (idle, old):
                    g.ok(f"P9={tmp:016x}")
                    execute(code, node, 0, hold, 0)
                    hold = int(g.cmd("p3"), 16)
            if approach and step:
                at = min(1.0, step * 0.016 / periods[incoming])
                g.write(idle + 232, pack(">f", at))
                execute(0x2E27D0, idle)
                execute(0x2D5C80, idle + 0x800, idle, tmp + 192)
                points[1] = read(tmp + 192)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            actual = read(tmp + 544)
            w = read(idle + 228, 1)[0]
            q = max(0.0, 1.0 - step * 0.016 / fade)
            expected_w = (
                1.0 - q * q * (3.0 - 2.0 * q) if approach else 1.0 - q**3 * (2.5 - 1.5 * q * q)
            )
            assert abs(w - expected_w) < 1e-5, (j, step, w, expected_w)
            expected = [x + (y - x) * w for x, y in zip(*points)]
            assert math.dist(actual, expected) < 1e-5, (step, w, points, actual, expected)
            if step in (0, 1, 2, 4, 12, 25, count):
                rows.append(
                    dict(
                        old=names[j],
                        target=incoming,
                        transition=hex(tr),
                        step=step,
                        new_weight=w,
                        root=actual,
                    )
                )
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for param in ("elf", "player", "proto"):
        parser.add_argument(param, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    b = checked(args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    proto = load_proto(args.proto)
    holders = run(args.elf, args.qemu, lambda g, u, e: frames(g, u, e, b))
    samples = run(args.elf, args.qemu, lambda g, u, e: solve(g, u, e, b, proto))
    print(json.dumps(dict(holders=holders, composition=samples), indent=2))
