#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: controller -> directed animation handoff probes.

Usage: python3 tools/replay_nd_pipe_entry.py /path/to/owner/EBOOT.elf

Original player request slice: 7C0FB8, 67000C..67005C. The caller supplies
the decoded SS options, full-body AP state and zero start phase. String
bookkeeping and the external layer lookup are isolated.

Original timeline + mixer: 2E2A5C, 2E5010, 2D6408. Seed the two live nodes
with the flags of stiff-vine-climb and s_script-full-body-ap. Feed a pair
of moving synthetic APs at the decoded-delta boundary, not real geometry.
This proves request timing, retirement and the two-live-target blend. It
does NOT establish a whole-game frame, clip phase, anchor placement or IK.
Optional --proto alongside --player and --rail also tests P190's
three-node handoff with the original hanging, launch and side seat
channels. Also supplying --hurt checks P191's overlapping climb, grip,
jump, pull-up and shift, and P192's walk into a bound AP.
Request and active-list cases are independent.
No game files or executable fragments are distributed.
"""
import argparse
import json
import math
from hashlib import sha256
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run


def request(g, u, execute):
    req, layer, old, code = 0x2342000, 0x2340000, 0x2341000, 0x2008000
    head = layer + 808
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.write(head, pack(">II", old, old))
    g.write(old, pack(">II", head, head))
    g.word(layer + 772, 0)
    g.word(0x84A540, 0x4E800020)
    g.write(0x2EAD08, pack(">II", 0x3C600234, 0x4E800020))  # return test layer
    # Load f30 = 0 from our scratch memory and branch to the request.
    g.word(code, 0xC3C30000)
    g.word(code + 4, 0x48000000 | ((0x67000C - code - 4) & 0x3FFFFFC))
    g.word(code + 16, 0)
    g.ok("Z0,67005c,4")
    rows = []
    for duration, jump in ((0.3, False), (0.0, False), (0.3, True), (0.2, True)):
        # The active list stays live. A same-manager jump command IF
        # still queued is retired, not promoted to that active list.
        # +686A4 in anim-player.bin targets +9DE8 from +9890.
        if jump:
            g.word(layer + 776, 0)
            g.word(layer + 768, 0x5F)
            g.word(layer + 772, 0)
            g.word(old + 112, 0x2113723F)
            g.word(old + 120, 0x44)
            execute(0x2E5110, req + 1024, layer, 0xF795F9F7)
            assert u(layer + 772) == 1 and u(layer + 404) == 0xF795F9F7
            assert u(layer + 388) >> 16 == 2 and u(layer + 384) == 0x5F
        execute(0x7C0FB8, req)
        assert u(req + 16) == 0x7F7FFFFF
        g.write(req + 12, pack(">f", duration))
        g.write(req + 20, pack(">f", 0.3))
        for reg, x in [(22, req), (24, req), (27, layer), (28, 0xC16536EE)]:
            g.ok(f"P{reg:x}={x:016x}")
        execute(code, code + 16, stop_at=0x67005C)
        phase, pose, motion, kind = unpack(">3fI", g.read(layer + 384 + 28, 16))
        assert u(head) == old and u(layer + 772) == 1
        assert u(layer + 384 + 24) == 0xC16536EE and kind == 1 and phase == 0
        assert abs(pose - duration) < 1e-6 and abs(motion - duration) < 1e-6
        row = dict(blend_in=duration, pose=pose, motion=motion, kind=kind)
        if jump:
            assert u(layer + 384) == 0x60 and u(layer + 388) >> 16 == 4
            assert u(layer + 776) == 1 and u(layer + 576) == 0x5F
            assert u(layer + 596) == 0xF795F9F7
            assert u(old + 112) == 0x2113723F and u(old + 120) == 0x44
            row["retired"] = f"{u(layer + 596):08x}"
            row["active"] = f"{u(old + 112):08x}"
            row["pending"] = f"{u(layer + 408):08x}"
        rows.append(row)
    return rows


def mixer(g, u, execute):
    layer, old, new = 0x2340000, 0x2341000, 0x2342000
    head, free = layer + 808, layer + 800
    code, tmp = 0x2008000, 0x2292000

    def update(dt, node):
        g.write(tmp, pack(">f", dt))
        g.ok(f"P9={tmp:016x}")
        g.word(code, 0xC0290000)
        g.word(code + 4, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC))
        execute(code, node, 0)

    def tr(x=0.0, y=0.0, z=0.0):
        return pack(">8f", x, y, z, 0.0, 0.0, 0.0, 0.0, 1.0)

    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.write(free, pack(">IIII", free, free, new, old))
    g.write(new, pack(">II", old, head))
    g.write(old, pack(">II", head, new))
    for node, flags in [(old, 0x44), (new, 0x1074)]:
        g.word(node + 120, flags)
        g.word(node + 204, 1)
        rem = 0.0 if node == old else 0.30
        g.write(node + 208, pack(">6f", *([rem, 0.3, float(node == old)] * 2)))
        g.write(node + 32, tr())
        g.write(node + 384, tr())
    # Return each synthetic AP delta from its scratch slot. Both move.
    branch = 0x48000000 | ((0xABEA88 - 0x2D5C8C) & 0x3FFFFFC)
    g.write(0x2D5C80, pack(">4I", 0x7CA32B78, 0x38840180, 0x38A00020, branch))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.0))
    g.write(layer + 160, tr())
    g.write(tmp + 512, tr())
    rows = []
    for i in range(20):
        dt = 0.016 if i else 0.0
        update(dt, new)
        update(dt, old)
        execute(0x2E5010, layer)
        (pose,) = unpack(">f", g.read(new + 216, 4))
        (motion,) = unpack(">f", g.read(new + 228, 4))
        g.write(old + 64, tr(0.04 * i, 1.0, 0.0))
        g.write(new + 64, tr(0.15, 0.0, 0.03 * i))
        execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
        actual = unpack(">3f", g.read(tmp + 544, 12))
        w = min(1.0, 0.016 * i / 0.3)
        expected = ((1 - w) * 0.04 * i + w * 0.15, 1 - w, w * 0.03 * i)
        assert abs(pose - w) < 1e-5 and abs(motion - w) < 1e-5
        assert max(abs(a - b) for a, b in zip(actual, expected)) < 1e-5
        old_live = u(head + 4) == old
        assert old_live == (i < 19)
        rows.append(dict(tick=i, motion=motion, pose=pose, position=actual, old_live=old_live))
    return rows


def clip_check(g, execute, path, hurt):
    """Optional real data checks, separate from the synthetic blend probes."""
    from audit_nd_particle_post import PAK
    from replay_nd_bar_hand_landing import original_channels

    expected = (
        "8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d"
        if hurt
        else "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79"
    )
    if sha256(path.read_bytes()).hexdigest() != expected:
        raise ValueError(f"unexpected actor27 package revision: {path.name}")
    names = (
        ["hurt-wall-pipe-climb"]
        if hurt
        else ["bottom-rail-break-1-drake", "bottom-rail-break-2-drake"]
    )
    periods, sample, _ = original_channels(g, execute, PAK(path), names)
    if hurt:
        x, y = [sample(names[0], 0xEB87513F, phase)[8:11] for phase in (0.0, 0.4)]
        assert abs(x[1] - 1.6247) < 2e-4 and abs(y[1] - 1.3592) < 2e-4
        return dict(periods=periods, ap_0=x, ap_40_percent=y)
    # Control on the separate, zero-entry action. T14435 is the host's
    # first presented sample, not a measured start time on a console.
    name = names[1]
    x, y = [
        sample(name, 0x76655CC5, (tick - 14435) * 0.016 / periods[name])[8:11]
        for tick in (14692, 14693)
    ]
    step = math.dist(x, y)
    assert abs(step - 0.284239) < 1e-5
    return dict(periods=periods, aligned_step_m_at_host_times=step)


def corner_owner(g, execute, data):
    """Original 5A524C gate, with a named state installed as the primary
    node. 2DF6F8 tests membership only. Run the full 2E7F08 rejection
    for the script, NOT the later predicate on any ledge control.
    """
    from replay_nd_npc_ground_adjust import sid

    if (
        sha256(data).hexdigest()
        != "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d"
    ):
        raise ValueError("unexpected anim-player.bin revision")

    def word(offset):
        return int.from_bytes(data[offset : offset + 4], "big")

    def relocate(pointer, table):
        if not table:
            return
        address = 0x2650000 + table
        count, first = word(table), word(table + 4)
        g.word(pointer, address)
        g.word(address, count)
        g.word(address + 4, 0x2800000 + first)
        for off in range(first, first + 36 * count, 36):
            row = 0x2800000 + off
            g.write(row, data[off : off + 36])
            if word(off + 4) & 0x400:
                relocate(row + 20, word(off + 20))

    ctrl, node, request = 0x2640000, 0x2641000, 0x879F07C8
    g.word(ctrl + 808, node)
    results = {}
    for state, name in [
        (0xBC90, "s_script-full-body-ap"),
        (0x99B0, "ledge-shimmy-left"),
        (0x9968, "ledge-shimmy-right"),
        (0x9890, "ledge-grab"),
        (0x9F50, "ledge-corner-end"),
    ]:
        assert word(state + 4) == sid(name)
        script = state == 0xBC90
        assert word(state + 12) == (0x1074 if script else 0x44)
        g.write(node + 108, data[state : state + 72])
        for off in (44, 48):
            relocate(node + 108 + off, word(state + off))
        execute(0x2DF6F8, node + 108, request)
        available = int(g.cmd("p3"), 16)
        assert available == int(not script)
        row = dict(flags=hex(word(state + 12)), has_request=available)
        if script:
            execute(0x2E7F08, ctrl, request)
            row["full_gate"] = int(g.cmd("p3"), 16)
            assert row["full_gate"] == 0
        results[name] = row
    return results


def composition(g, u, execute, player, proto, climb, hurt=None, gate=None):
    """Seed resolved player-animation nodes in a common identity carrier.
    The caller supplies old-state phase and binding. Use real, different
    AP references for hanging, first jump and directed action. The queue
    test does not say whether a live frame already promoted the jump.
    With --hurt, also contrast run's relative motion with AP states.
    With --gate, test jump-long's three-axis align delta under the
    opening gate action. These supplied phases don't establish a live
    encounter's timing, script eligibility, leg contacts or collision.
    """
    from replay_nd_bar_hand_landing import original_channels, load_proto
    from replay_nd_npc_ground_adjust import sid
    from audit_nd_particle_post import PAK
    from struct import unpack_from

    # main has checked the player and climbing packages above.
    proto = load_proto(proto)
    climb = PAK(climb)
    hang, jump, script = "ledge-hang-idle-base", "ledge-jump-up-long", "drake-bench-side"
    refs = {}
    periods = {}
    walk, stumble = "walk-hurt-long", "drake-pre-slide-stumble"
    vertical, grip = "climb-up--^idle", "ledge-grab-idle-hurt"
    short, dyno = "ledge-jump-up-short", "hurt-dyno-jump"
    upward, shift = "climb-up", "shift-01-drake"
    pull, window = "ledge-hang-idle^chest-hurt", "drake-bench-window"
    banks = [(proto, [hang, jump], 0x2500000), (climb, [script], 0x3300000)]
    if hurt:
        banks[0][1].extend([vertical, short, upward])
        banks[1][1].extend([dyno, window, shift, stumble])
        banks.append((PAK(hurt), [grip, pull, walk], 0x3600000))
    flight, attempt = "jump-long", "cattle-car-exit-drake-fail"
    if gate:
        if sha256(gate.read_bytes()).hexdigest() != (
            "57c3e4646aeee3bfd3982b8ea7c78c57ccf393f9596bf8869978c5f384464bf7"
        ):
            raise ValueError("unexpected anim-train-wreck-a.pak revision")
        banks[0][1].append(flight)
        banks.append((PAK(gate), [attempt], 0x3900000))
    relative_channels = {}
    for pkg, names, base in banks:
        times, resolver, _ = original_channels(g, execute, pkg, names, base=base)
        periods.update(times)
        for name in {walk, flight}.intersection(names):
            relative_channels[name] = resolver
        pages = [pkg.u32(44 + i * 12) for i in range(pkg.u32(16))]
        for pos in pkg.items["ANIM"]:
            name = pkg.text(max(x for x in pages if x <= pos) + pkg.u32(pos - 28))
            if name in names:
                refs[name] = base + pos - 32
    assert [periods[n] for n in [hang, jump, script]] == [10.0, 0.3, 4.0]

    def word(k):
        return unpack_from(">I", player, k)[0]

    def xyz(k):
        return unpack(">3f", g.read(k, 12))

    info, keys, tmp, code = 0x2210000, 0x2345000, 0x2292000, 0x2008000
    layer, old, new, middle = 0x2340000, 0x2341000, 0x2342000, 0x2343000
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
    # As in P187, bypass bank validation for the supplied resolved leaves.
    g.write(0x2E06E0, pack(">2I", 0x38600001, 0x4E800020))
    g.write(info, player[word(0x1310 + 40) : word(0x1310 + 40) + 648])
    g.write(tmp, pack(">f", 0.016))
    g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC)))
    # The walk has no AP. Bypass animation events in this isolated
    # fixture, not the 2E4318 clock or 2E1778 align sampler. 2D6B60
    # looks up the actual layer through its controller by name.
    g.word(0x2E0FF0, 0x4E800020)
    kinetic = code + 16
    g.write(kinetic, pack(">II", 0xC0290000, 0x48000000 | ((0x2E4318 - kinetic - 4) & 0x3FFFFFC)))
    ctl = 0x233C000
    g.word(ctl + 4, layer + 0x800)
    g.word(ctl + 152, 1)
    g.word(ctl + 8, layer)
    assert word(0x686A4) == 0xF795F9F7
    assert word(0x686A4 + 12) == word(0x9DE8 + 4) == sid("ledge-jump-begin")
    fade = unpack_from(">f", player, 0x686A4 + 24)[0]
    assert word(0x686A4 + 4) == 0x80 and abs(fade - 0.2) < 1e-6
    rows = []
    # Compare active two-node and three-node cases. The latter inputs
    # include the host's .10 forced fade as well as +686A4's .20;
    # they are not evidence of which commands the retail frame queued.
    def weight(kind, elapsed, duration):
        t = min(1.0, elapsed / duration)
        if kind == 2:
            return t * t * (3.0 - 2.0 * t)
        if kind == 4:
            x = 1.0 - t
            return 1.0 - x**3 * (2.5 - 1.5 * x**2)
        assert kind == 1
        return t

    # (clip, state, start, mirrored, weight kind, elapsed, interval)
    perch = (script, 0xBC90, 0.0, False, 1, 0.0, 0.30)
    idle = (hang, 0x9890, 0.0, False, 1, 0.30, 0.30)
    launch = (jump, 0x9DE8, 0.016 / periods[jump], False, 1, 0.016)
    cases = [
        [idle, perch],
        [(hang, 0x9890, 0.72, False, 1, 0.30, 0.30), perch],
        [(jump, 0x9DE8, 0.0, False, 1, 0.30, 0.30), perch],
        [idle, (*launch, 0.10), perch],
        [idle, (*launch, fade), perch],
    ]
    if hurt:
        assert word(0xB7BA8 + 4) == 0x200 and word(0xB7BA8 + 12) == word(0x9890 + 4)
        duration, _, first = unpack_from(">3f", player, 0xB7BA8 + 24)
        assert abs(duration - 0.40) < 1e-6 and abs(first - 0.04) < 1e-6
        assert [periods[n] for n in [vertical, grip, short, dyno]] == [0.4, 8.1, 0.3, 80 / 30]
        # +16820, +9890 and +9DE8 under the new full body primary.
        # No launch (still queued), host launch or installed jump edge.
        retiring = (vertical, 0x16820, 1.0, True, 1, 0.4, 0.4)
        braced = (grip, 0x9890, first + 0.032 / periods[grip], False, 4, 0.032, duration)
        leaving = (short, 0x9DE8, 0.016 / periods[short], False)
        directed = (dyno, 0xBC90, 0.0, False, 1, 0.0, 0.20)
        assert word(0x9BA8 + 4) == sid("ledge-climb-up")
        assert [periods[n] for n in [pull, window, shift]] == [2.0, 3.7, 185 / 30]
        assert word(0xB70F8 + 4) == 0x80 and word(0xB70F8 + 12) == word(0x16868 + 4)
        arrival = unpack_from(">f", player, 0xB70F8 + 24)[0]
        assert abs(arrival - 0.2) < 1e-6
        cases.extend(
            [
                [
                    (pull, 0x9BA8, 0.32 / periods[pull], False, 1, 0.15, 0.15),
                    (window, 0xBC90, 0.0, False, 1, 0.0, 0.30),
                ],
                [
                    (upward, 0x16700, 1.0, False, 1, 0.2, 0.2),
                    (vertical, 0x16868, 0.064 / periods[vertical], False, 2, 0.064, arrival),
                    (shift, 0xBC90, 0.0, False, 1, 0.0, 0.30),
                ],
                [retiring, braced, directed],
                [retiring, braced, (*leaving, 1, 0.016, 0.10), directed],
                [retiring, braced, (*leaving, 2, 0.016, fade), directed],
            ]
        )
    if hurt:
        assert word(0x9188 + 4) == sid("run") and periods[walk] == 10.5 and periods[stumble] == 4.0
        cases.extend(
            [
                [(walk, 0x9188, t, False, 1, 0.3, 0.3), (stumble, 0xBC90, 0.0, False, 1, 0.0, 0.3)]
                for t in [0.0, 0.425, 0.84]
            ]
        )
    if gate:
        assert word(0x12BF0 + 4) == sid(flight)
        assert periods[flight] == 1.3 and periods[attempt] == 6.9
        cases.extend(
            [
                [(flight, 0x12BF0, t, False, 1, 0.3, 0.3), (attempt, 0xBC90, 0.0, False, 1, 0.0, 0.3)]
                for t in [0.0, 0.32, 0.56]
            ]
        )
    for case in cases:
        names, states, starts, mirrors, kinds, ages, fades = zip(*case)
        anchors = [old, *[middle + i * 0x1000 for i in range(len(case) - 2)], new]
        g.write(layer + 800, pack(">4I", layer + 800, layer + 800, new, old))
        for i, (node, name, state) in enumerate(zip(anchors, names, states)):
            expected_flags = {
                0xBC90: 0x1074,
                0x9188: 0,
                0x12BF0: 0,
                0x16820: 0x46,
                0x16868: 0x46,
                0x16700: 0x46,
                0x9BA8: 0x04,
            }
            assert word(state + 12) == expected_flags.get(state, 0x44), (
                name,
                hex(word(state + 12)),
            )
            g.write(node, bytes(512))
            g.write(
                node,
                pack(
                    ">II",
                    head if node == old else anchors[i - 1],
                    head if node == new else anchors[i + 1],
                ),
            )
            leaf = node + 0x400
            g.word(leaf - 4, 0xEF949D7D)
            g.word(leaf, sid(name))
            g.word(leaf + 8, refs[name])
            g.word(leaf + 12, 0)
            g.word(node + 120, word(state + 12))
            g.word(node + 124, leaf)
            g.write(node + 140, pack(">f", 1.0 / periods[name]))
            g.word(node + 192, 0x10000000 | (int(mirrors[i]) << 27))
            g.word(node + 204, kinds[i])
            g.word(node + 244, info)
            g.word(node + 256, tmp + 0x300)
            t = (fades[i] - ages[i], fades[i], weight(kinds[i], ages[i], fades[i]))
            g.write(node + 208, pack(">6f", *t, *t))
            g.write(node + 32, ident)
            g.write(node + 64, ident)
            g.write(node + 96, pack(">3I", keys, 0x2346000 + i * 0x400, 2))
        end = math.ceil(fades[-1] / 0.016)
        relative = names[0] in relative_channels
        # Supplied world transform. Feed the result back to the next
        # step. Nonzero yaw distinguishes a local delta from world Z.
        previous = (0.60, 0.30, -0.75)
        yaw = 0.81
        g.write(tmp + 512, ident)
        for step in range(end + 1):
            points = []
            for node, name, start in zip(anchors, names, starts):
                t = min(1.0, start + step * 0.016 / periods[name])
                g.write(node + 232, pack(">f", t))
                execute(0x2E27D0, node)
                if name in relative_channels:
                    sample_align = relative_channels[name]
                    x, y = (
                        sample_align(name, 0x76655CC5, start + (step + i) * 0.016 / periods[name])
                        for i in (0, 1)
                    )
                    assert x[4:8] == y[4:8] == (0.0, 0.0, 0.0, 1.0)
                    if name == walk:
                        assert x[8:10] == y[8:10] == (0.0, 0.0)
                    dx, dy, dz = (y[k] - x[k] for k in (8, 9, 10))
                    g.ok(f"P9={tmp:016x}")
                    execute(kinetic, node, 0, 0, 0)
                    observed = unpack(">8f", g.read(u(node + 100), 32))
                    assert (
                        math.dist(observed[:3], (dx, dy, dz)) < 1e-5
                        and math.dist(observed[4:], (0.0, 0.0, 0.0, 1.0)) < 1e-5
                    ), (observed, dx, dy, dz)

                    g.write(
                        tmp + 512,
                        pack(">8f", *previous, 0.0, 0.0, math.sin(yaw / 2), 0.0, math.cos(yaw / 2)),
                    )
                    points.append(
                        [
                            previous[0] + math.cos(yaw) * dx + math.sin(yaw) * dz,
                            previous[1] + dy,
                            previous[2] - math.sin(yaw) * dx + math.cos(yaw) * dz,
                        ]
                    )
                    continue
                execute(0x2D5C80, node + 0x800, node, tmp + 192)
                if relative:
                    q = unpack(">4f", g.read(tmp + 208, 16))
                    aim = 2 * math.atan2(q[1], q[3])

                points.append(xyz(tmp + 192))
            if step:
                hold = 0
                for node in reversed(anchors[anchors.index(u(head + 4)) :]):
                    g.ok(f"P9={tmp:016x}")
                    execute(code, node, 0, hold, 0)
                    hold = int(g.cmd("p3"), 16)
                execute(0x2E5010, layer)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            actual = xyz(tmp + 544)
            assert (u(head + 4) == new) == (step == end)
            expected = points[0]
            for i in range(1, len(points)):
                w = weight(kinds[i], ages[i] + step * 0.016, fades[i])
                prior = expected
                expected = [x + (y - x) * w for x, y in zip(prior, points[i])]
            assert math.dist(actual, expected) < 1e-5, (names, step, actual, expected)
            if relative:
                # Check the shortest yaw arc and the controller-local
                # delta returned to the caller, not just the world point.
                q = unpack(">4f", g.read(tmp + 560, 16))
                error = math.remainder(
                    (2 * math.atan2(q[1], q[3]) - yaw) - math.remainder(aim - yaw, math.tau) * w,
                    math.tau,
                )
                execute(0x2D6B60, ctl, 0x7339D08C, tmp + 512, tmp + 576, 0)
                local = xyz(tmp + 576)
                wx, wy, wz = [a - b for a, b in zip(expected, previous)]
                c, s = math.cos(yaw), math.sin(yaw)
                residual = math.dist(local, (c * wx - s * wz, wy, s * wx + c * wz))
                assert residual < 1e-5, (local, residual, expected, previous)
                assert abs(error) < 1e-5
                previous = actual
                yaw = 2 * math.atan2(q[1], q[3])
            if step in (0, 1, end // 2, end - 1, end):
                rows.append(
                    dict(
                        layers=names,
                        types=kinds,
                        start=starts[0],
                        intervals=fades,
                        tick=step,
                        prior=prior,
                        script=points[-1],
                        root=actual,
                    )
                )
                if relative:
                    rows[-1].update(align_dz=dz, local=local, yaw=yaw)
                    if names[0] == flight:
                        rows[-1]["delta"] = [dx, dy, dz]
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument("--hurt", type=Path, help="Optional actor27.psarc anim-proto-hurt.pak")
    parser.add_argument(
        "--rail", type=Path, help="Optional actor27.psarc anim-train-wreck-climb.pak"
    )
    parser.add_argument(
        "--player", type=Path, help="Optional dc1.psarc anim-player.bin: P183 request gate"
    )
    parser.add_argument("--proto", type=Path, help="P190: proto.pak, requires --player and --rail")
    parser.add_argument("--gate", type=Path, help="Optional actor27.psarc anim-train-wreck-a.pak")
    args = parser.parse_args()
    if args.gate and not args.proto:
        parser.error("--gate requires --proto")
    if args.proto and not (args.player and args.rail):
        parser.error("--proto requires --player and --rail")
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    result = {f.__name__: run(args.elf, args.qemu, f) for f in (request, mixer)}
    if args.player:
        result["corner_owner"] = run(
            args.elf, args.qemu, lambda g, u, e: corner_owner(g, e, args.player.read_bytes())
        )
    if args.hurt:
        result["hurt"] = run(args.elf, args.qemu, lambda g, u, e: clip_check(g, e, args.hurt, True))
    if args.rail:
        result["rail"] = run(
            args.elf, args.qemu, lambda g, u, e: clip_check(g, e, args.rail, False)
        )
    if args.proto:
        result["perch"] = run(
            args.elf,
            args.qemu,
            lambda g, u, e: composition(
                g, u, e, args.player.read_bytes(), args.proto, args.rail, args.hurt, args.gate
            ),
        )
    print(json.dumps(result, indent=2))
