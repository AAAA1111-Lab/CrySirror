#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: ledge pull-up support lifetime, installed tree and motion.
The incoming suspension bit, movement type and update time are inputs. This
doesn't run contact detection or the full controller, or infer the console's
actual entry condition at any specific edge. Assets are not redistributed.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from
from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels, load_proto
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
from replay_nd_shimmy_stop import checked


def probe(g, u, execute, b, hurt):
    def word(k):
        return unpack_from(">I", b, k)[0]

    action, actor, ctrl, inst, info, fn, code, cs, argv, rv, node, arr = (
        0x2450000 + j * 0x10000 for j in range(12)
    )
    assert tuple(u(u(0xD74A58 + x)) for x in (4, 8, 12)) == (0x595454, 0x5906BC, 0x59D8E0)
    g.word(action, 0xD74A58)
    g.word(action + 4, actor)
    g.word(actor + 292, ctrl)
    g.word(ctrl + 168, inst)
    flag = u(u(0xE105B8) - 32560) + 256
    assert flag == 0xF504FC
    # Stop after the write, before camera/player effects. No caller, script or
    # floor probes supplied other than this action and its resolved support.
    g.ok("Z0,59d948,4")

    def invoke(lam, n, *params):
        # Relocate just the current selector, constants, and its child array.
        # Child entries remain indices into the host copy of the same module.
        g.write(code, b[word(lam) : word(lam) + 148])
        g.write(cs, b[word(lam + 4) : word(lam + 4) + 80])
        g.write(fn, pack(">2I", code, cs))
        g.write(node, b[n : n + 24])
        g.word(node + 4, arr)
        g.write(arr, b[word(n + 4) : word(n + 4) + 48])
        g.write(argv, pack(">" + str(1 + len(params)) + "I", node, *params))
        execute(0x158288, rv, fn, 1 + len(params), argv)
        return u(rv)

    def clip(st):
        t = word(st + 16)
        visited = []
        while word(t - 4) == 0x1C3F471C:
            visited.append(hex(t))
            t = invoke(word(t + 12), t, info, inst)
            assert len(visited) <= 12
        assert word(t - 4) == 0xEF949D7D, (hex(t), visited)
        return word(t)

    names = (
        "ledge-grab^ledge-grab-chest-hurt",
        "ledge-hang-idle^chest-hurt",
        "ledge-grab-chest^ledge-grab-knee-hurt",
    )
    assert [word(s + 4) for s in (0x9BA8, 0x9BF0)] == [
        sid("ledge-climb-up"),
        sid("ledge-climb-up-2"),
    ]
    periods, sample, _ = original_channels(g, execute, hurt, names)
    records = []
    for value in (1, 0):
        g.write(flag, bytes([value]))
        for move in (0, 11, 14):
            g.word(inst + 48, move)
            expected = (
                (sid(names[value]), sid(names[2]))
                if move
                else ((0x64A859E5, 0xABB85F29), (0xD0F2AF89, 0xB9844566))[value]
            )
            samples = []
            for tick in (1, 2):
                # Poison between ticks so a one-off entry write cannot pass this test.
                g.word(inst + 36, 1 - value)
                execute(0x59D8E0, action, stop_at=0x59D948)
                assert u(inst + 36) == value
                selected = (clip(0x9BA8), clip(0x9BF0))
                assert selected == expected, (value, move, tick, selected, expected)
                if move:
                    # In both first-stage leaves the grip AP is translation-only.
                    row = sample(names[value], 0xEB87513F, tick * 0.016 / periods[names[value]])
                    assert row[4:8] == (0.0, 0.0, 0.0, 1.0)
                    dy = -row[9]
                    assert (
                        abs(dy - ((-1.441275, -1.452461), (-2.212550, -2.189012))[value][tick - 1])
                        < 0.00001
                    )
                    samples.append(dy)
            execute(0x5906BC, action)
            assert u(inst + 36) == 0
            records.append(
                dict(
                    hanging=value, move=move, clips=[hex(c) for c in selected], first_root_y=samples
                )
            )
    # Knee → stand. Follow the installed selectors with the supplied
    # injured / no-weapon instance. 2E149C always reads the left child
    # and *skips* the right AP when byte +9 has bit 2 (0x00040000).
    g.word(inst + 36, 1)
    g.word(inst + 48, 11)
    g.word(inst + 52, 0)
    exits = []
    for target, edge, requested, expected, overlays in (
        (0x9CC8, 0x6AF4C, "idle", "ledge-grab-knee^idle", 5),
        (0x9D10, 0x6AF70, "run", "ledge-grab-knee^run", 7),
    ):
        assert word(target + 12) == word(0x9BF0 + 12) == 4
        assert word(edge) == sid(requested)
        assert word(edge + 4) == 0x80
        assert word(edge + 12) == word(target + 4) == sid("climb-onto-1-75m^" + requested)
        duration, motion = unpack_from(">2f", b, edge + 24)
        assert abs(duration - (0.2 if requested == "run" else 0.1)) < 1e-6 and motion == -1
        t = word(target + 16)
        for _ in range(12):
            if word(t - 4) != 0x1C3F471C:
                break
            t = invoke(word(t + 12), t, info, inst)
        for _ in range(overlays):
            assert word(t - 4) == 0xB249AC72 and b[t + 9] & 4
            t = word(t)
        assert word(t - 4) == 0xEF949D7D and word(t) == sid(expected)
        exits.append(dict(edge=hex(edge), clip=expected, leaf=hex(t), seconds=duration))
    return dict(periods=periods, routes=records, exits=exits)


def solve(g, u, execute, b, proto, hurt):
    """Original 2E2A5C + 2D6408 in a common moving edge frame.
    As in replay_nd_vertical_grip, 2E06E0 is replaced with a successful lookup
    of already resolved ANIMs. Supply the host's .15 linear pull-up entry, not
    a claim that this duration/curve was used in a live game. Hold old keys
    fixed to isolate AP weighting from their clocks. A third leaf exercises
    the tail of the .4 s vertical transfer even after starting the pull-up.
    The last two cases instead start at the terminal injured knee pose
    and use the original idle/run edge durations checked above.
    """
    names = ["ledge-hang-idle-base", "climb-up--^idle"]
    entries = [
        "ledge-grab-idle-hurt",
        "ledge-hang-idle^chest-hurt",
        "ledge-grab^ledge-grab-chest-hurt",
        "ledge-grab-chest^ledge-grab-knee-hurt",
    ]
    names.extend(["ledge-grab-knee^idle", "ledge-grab-knee^run"])
    refs = {}
    periods = {}
    for pkg, selection, base in ((proto, names, 0x2500000), (hurt, entries, 0x3300000)):
        periods.update(original_channels(g, execute, pkg, selection, base=base)[0])
        pages = [pkg.u32(44 + i * 12) for i in range(pkg.u32(16))]
        refs.update(
            {
                pkg.text(max(x for x in pages if x <= at) + pkg.u32(at - 28)): base + at - 32
                for at in pkg.items["ANIM"]
            }
        )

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
    # Only the old knee below uses the non-head phase update. Bypass
    # marker dispatch, not 2E4318, the clip flags or the AP lookup.
    g.word(0x2E0FF0, 0x4E800020)
    advance = code + 16
    g.write(advance, pack(">II", 0xC0290000, 0x48000000 | ((0x2E4318 - advance - 4) & 0x3FFFFFC)))
    rows = []
    mid = 0x2343000
    for ids in ((0, 3), (2, 4), (1, 2, 3), (1, 2, 4), (5, 6), (5, 7)):
        rising = ids[0] == 5
        anchors = [old, mid, idle] if len(ids) == 3 else [old, idle]
        nameset = [*names[:2], *entries, *names[2:]]
        sts = [0x9890, 0x16868, 0x9890, 0x9BA8, 0x9BA8, 0x9BF0, 0x9CC8, 0x9D10]
        incoming = nameset[ids[-1]]
        g.write(layer + 800, pack(">4I", layer + 800, layer + 800, idle, old))
        points = []
        for idx, (node, which) in enumerate(zip(anchors, ids)):
            prev = anchors[idx + 1] if idx + 1 < len(ids) else head
            nxt = anchors[idx - 1] if idx else head
            n, sta = nameset[which], sts[which]
            at = 0.0 if node == idle else 0.04 if node == mid else 1.0
            fade = 0.4 if node == mid else 0.15
            if rising:
                edge = 0x6AF70 if ids[-1] == 7 else 0x6AF4C
                fade = unpack_from(">f", b, edge + 24)[0]
            g.write(node, bytes(512))
            leaf = node + 0x400
            src = b.index(pack(">2I", 0xEF949D7D, sid(n))) + 4
            g.write(leaf - 4, b[src - 4 : src + 20])
            g.word(leaf, sid(n))
            g.word(leaf + 8, refs[n])
            g.word(leaf + 12, 0)
            g.write(node, pack(">II", nxt, prev))
            g.word(node + 120, word(sta + 12))
            g.word(node + 124, leaf)
            g.write(node + 140, pack(">f", 1.0 / periods[n]))
            g.word(node + 192, 0x10000000)
            g.word(node + 204, 4 if node == mid else 1)
            g.word(node + 244, info)
            t = [fade if idx else 0.0, fade, 0.0 if idx else 1.0]
            g.write(node + 208, pack(">7f", *t, *t, at))
            g.write(node + 32, ident)
            g.write(node + 64, ident)
            g.write(node + 96, pack(">3I", keys, 0x2346000 + idx * 0x400, 2))
            execute(0x2E27D0, node)
            execute(0x2D5C80, node + 0x800, node, tmp + 192)
            points.append(read(tmp + 192))
        count = math.ceil(fade / 0.016)
        for step in range(count + 1):
            if step:
                hold = 0
                for node in reversed(anchors):
                    g.ok(f"P9={tmp:016x}")
                    execute(code, node, 0, hold, 0)
                    hold = int(g.cmd("p3"), 16)
                if rising and step < count:
                    g.ok(f"P9={tmp:016x}")
                    execute(advance, old, 0, 0, 0)
                    assert read(old + 232, 1)[0] == 1.0, (step, read(old + 232, 1))
                    execute(0x2D5C80, old + 0x800, old, tmp + 192)
                    assert math.dist(read(tmp + 192), points[0]) < 1e-5
                at = min(1.0, step * 0.016 / periods[incoming])
                g.write(idle + 232, pack(">f", at))
                execute(0x2E27D0, idle)
                execute(0x2D5C80, idle + 0x800, idle, tmp + 192)
                points[-1] = read(tmp + 192)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            actual = read(tmp + 544)
            w = [read(node + 228, 1)[0] for node in anchors]
            expected = points[0]
            for point, alpha in zip(points[1:], w[1:]):
                expected = [x + (y - x) * alpha for x, y in zip(expected, point)]
            assert math.dist(actual, expected) < 0.00001, (ids, step, w, actual, expected)
            assert abs(w[-1] - min(1.0, step * 0.016 / fade)) < 0.00001
            if len(ids) == 3:
                q = 1.0 - step * 0.016 / 0.4
                assert abs(w[1] - (1.0 - q**3 * (2.5 - 1.5 * q * q))) < 0.00001
            if rising and step == 1:
                assert abs(w[-1] - (0.08 if ids[-1] == 7 else 0.16)) < 1e-5
                first = (
                    (0.00396136, 0.0, 0.15351644) if ids[-1] == 7 else (0.01209002, 0.0, 0.14005473)
                )
                assert math.dist(actual, first) < 1e-5
            if step <= 2 or step == count:
                rows.append(
                    dict(nodes=[nameset[i] for i in ids], tick=step, weights=w, position=actual)
                )
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for param in ("elf", "player", "hurt", "proto"):
        parser.add_argument(param, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    b = checked(args.player, "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d")
    checked(args.hurt, "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d")
    result = run(args.elf, args.qemu, lambda g, u, e: probe(g, u, e, b, PAK(args.hurt)))
    proto = load_proto(args.proto)
    result["composition"] = run(
        args.elf, args.qemu, lambda g, u, e: solve(g, u, e, b, proto, PAK(args.hurt))
    )
    print(json.dumps(result, indent=2))
