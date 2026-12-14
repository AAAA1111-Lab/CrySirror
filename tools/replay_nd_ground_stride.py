#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 injured stride: supplied channels vs. owner clip → motion → velocity.

Inputs: EBOOT.elf, anim-player.bin, anim-proto-hurt.pak. This compares
isolated original functions on supplied nodes in the ordinary run,
run-idle and directional start cases. The request, movement row pair, mixer layer, facing,
timing, owner and initial speed are controlled, not an observation of
selection, update order, actual travel, collision or a running PS3.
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
    rows = {w(r + 64): w(r) for r in range(w(0xFC4), w(0xFC4) + w(0xFC8) * 108, 108)}
    assert [rows[sid(n)] for n in ("walk-hurt", "run-fast-hurt", "run-hurt", "run")] == [1, 1, 0, 0]
    assert w(0x9188 + 4) == sid("run") and w(0x90B0 + 4) == sid("run-idle")
    assert w(0x1F2B0 + 236) == w(0x1EE08 + 236) == 1
    assert u(u(0xD7D4B8 + 8)) == 0x63B840
    dt = 0.016
    stats = {
        "walk_to_idle_fields": ["weight", "align_dz", "speed"],
        "controls": 0,
        "clip_steps": 0,
        "two_node_steps": 0,
        "speed_error": 0.0,
        "channel_error": 0.0,
        "fade_error": 0.0,
        "walk_to_idle": {},
    }

    a, move, src, vt, clock, game, dst, custom = (
        0x2300000,
        0x2310000,
        0x2320000,
        0x2330000,
        0x23B0000,
        0x2350000,
        0x2360000,
        0x2370000,
    )
    inp, code, table, motion = 0x2380000, 0x2008000, 0x2390000, 0x2391000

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
    g.word(a + 6388, move)
    g.word(move, 0xD7D448)
    g.word(move + 172, a)
    setf(move + 308, 1.0)
    g.word(a + 348, dst)
    g.word(dst, vt)
    g.word(vt + 0x58, vt + 0x100)
    g.word(vt + 0x100, code + 0x100)
    g.word(vt + 0x104, 0xE17D38)
    emit(code + 0x100, 0xC0230004, 0x4E800020)
    g.word(src, 0xD7D718)
    g.word(src + 48, a)
    g.word(a + 1296, sid("run"))
    # The speed source reads a supplied input float at +4; the module
    # resolver returns installed movement rows for 644CE8. The custom
    # record load in 527EB8 must succeed instead of using that fallback.
    # Use actual 2D2CB0 → 2E77B0 (newest state) and 2E4850 (+64 record).
    result(0x1581BC, table)
    g.word(table, motion)
    g.word(table + 4, w(0xFC8))
    g.write(motion, b[w(0xFC4) : w(0xFC4) + w(0xFC8) * 108])
    g.word(a + 292, 0x233C000)
    # No markers, event handlers or outside requests. Both actor transforms
    # are identity. The outgoing/incoming nodes are supplied; only their
    # name, flags, custom data and selected leaves are needed here.
    emit(0x6B6380, 0x4E800020)
    g.write(u(u(0xE10574) - 31992), bytes(1))
    g.write(a + 160, pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0) * 2)
    names = ["walk-hurt-long", "run-hurt-long", "walk-hurt-l^idle", "idle-hurt", "idle-hurt^walk-r"]
    periods, sample, _ = original_channels(g, execute, bank, names, base=0x3600000)
    refs = {}
    pages = [bank.u32(44 + 12 * i) for i in range(bank.u32(16))]
    for p in bank.items["ANIM"]:
        n = bank.text(max(x for x in pages if x <= p) + bank.u32(p - 28))
        if n in names:
            refs[n] = 0x3600000 + p - 32
    assert periods == dict(zip(names, [10.5, 5.1, 4.0 / 3.0, 0.0, 1.0]))
    info, keys, tmp, base = 0x2210000, 0x2345000, 0x2292000, 0x2009000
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
        g.write(layer + 800, pack(">4I", layer + 800, layer + 800, ordered[-1], ordered[0]))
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
        x, y = [sample(name, 0x76655CC5, phase + i * 0.016 / periods[name]) for i in [0, 1]]
        launch(0x2E4318, 0.016)
        execute(code, node, 0, 0, 0)
        return tuple(v - u for u, v in zip(x[8:11], y[8:11])), read(u(node + 100), 8)

    g.ok("Z0,640b94,4")

    def drive(n, walk, previous, nominal):
        before = read(a + 592, 3)
        target = math.dist(before, (0.0, 0.0, 0.0)) / dt if rows[sid(n)] else nominal
        start = min(previous, 2.5) if n == walk else previous
        delta = (3.0 if n == walk else 15.0) * dt
        expected = min(max(target, start - delta), start + delta)
        setf(move + 372, previous)
        launch(0x640B58, nominal)
        g.ok(f"P1f={move:016x}")
        g.ok(f"P1b={move:016x}")
        execute(code, move, stop_at=0x640B94)
        post = read(move + 372)[0]
        v = read(a + 576, 3)
        error = max(abs(post - expected), math.dist((0.0, 0.0, expected), v))
        assert error < 1e-5, (before, n, walk, previous, expected, post, v)
        stats["speed_error"] = max(stats["speed_error"], error)
        return post

    # Controls: break row flag and equality coupling, set a previous
    # speed above the clamp, test either side and the nominal path.
    for active in ["run-idle", "run"]:
        initnode(old, names[0], 0x9188 if active == "run" else 0x90B0)
        nodes([old])
        execute(0x638BC0, move)
        assert int(g.cmd("p3"), 16) == sid(active)
        execute(0x527EB8, a)
        assert int(g.cmd("p3"), 16) == custom
        execute(0x63A6FC, a)
        emit(code + 0x400, 0xD0230000, 0x4E800020)
        execute(code + 0x400, inp)
        assert read(inp) == (1.0,)
        for n, walk in [
            ("walk-hurt", "walk-hurt"),
            ("run-hurt", "walk-hurt"),
            ("run-fast-hurt", "walk-fast-hurt"),
            ("run-hurt", "run-hurt"),
        ]:
            g.word(a + 1296, 423834018)
            g.word(a + 1300, sid(n))
            g.word(a + 1304, sid(walk))
            g.word(a + 1308, sid(n))
            for pre in [0.0, 1.86, 5.0]:
                for vel in [0.0, 2.0, 6.0]:
                    setf(a + 592, 0.0, 0.0, vel * dt, 0.0)
                    drive(n, walk, pre, 1.87)
                    stats["controls"] += 1
    # Do not inject the channel here. Run the real clip and layer methods,
    # then pass the actor's published displacement into the same owner.
    for n, leaf in [("walk-hurt", "walk-hurt-long"), ("run-fast-hurt", "run-hurt-long")]:
        walk = n if n == "walk-hurt" else "walk-fast-hurt"
        g.word(a + 1296, 423834018)
        g.word(a + 1300, sid(n))
        g.word(a + 1304, sid(walk))
        g.word(a + 1308, sid(n))
        setf(src + 4, 1.0)
        setf(dst + 4, 0.0)
        execute(0x64A630, src)
        assert int(g.cmd("p3"), 16) == sid(n)
        launch(0x64A900, 0.0, 0.0, 0.0)
        execute(code, src)
        nominal = read(src + 96)[0]
        initnode(old, leaf, 0x9188)
        nodes([old])
        for start in [0.0, 0.25, 0.5, 0.75]:
            prev = 1.85 if n == walk else 4.377
            for k in range(6):
                phase = start + k * 0.016 / periods[leaf]
                g.write(tmp + 512, ident)
                raw, step = advance(old, leaf, phase)
                execute(0x2D6B60, ctl, 0x7339D08C, tmp + 512, tmp + 576, 0)
                local = read(tmp + 576, 3)
                setf(move + 372, prev)
                execute(0x52AE9C, a)
                obs = read(a + 592, 3)
                assert max(math.dist(v, raw) for v in [step[:3], local, obs]) < 1e-5, (
                    raw,
                    step,
                    local,
                    obs,
                )

                stats["channel_error"] = max(stats["channel_error"], math.dist(obs, raw))
                prev = drive(n, walk, prev, nominal)
                stats["clip_steps"] += 1
    assert (
        w(0x62DD4) == sid("run-idle")
        and w(0x62DD8) == 0x80
        and w(0x62DE0) == sid("run-idle")
        and w(0x62DEC) == 0x3E4CCCCD
    )
    # Same held input switches to neutral at the action boundary.
    n = "walk-hurt"

    g.word(a + 1296, 423834018)
    g.word(a + 1300, sid(n))
    g.word(a + 1304, sid(n))
    g.word(a + 1308, sid(n))
    setf(src + 4, 0.0)
    setf(dst + 4, 0.0)
    launch(0x64A900, 0.0, 0.0, 0.0)
    execute(code, src)
    nominal = read(src + 96)[0]
    assert abs(nominal) < 1e-6
    for start in [0.0, 0.25, 0.5, 0.75]:
        initnode(old, names[0], 0x9188)
        initnode(new, names[2], 0x90B0, 0.0)
        nodes([old, new])
        g.word(new + 204, 2)
        prev = 1.85
        for k in range(15):
            if u(head + 4) == old:
                raw1, step1 = advance(old, names[0], start + k * 0.016 / periods[names[0]])
            else:
                raw1, step1 = (0.0,) * 3, (0.0,) * 3
            raw2, step2 = advance(new, names[2], k * 0.016 / periods[names[2]])
            hold = 0
            for nd in [new, old] if u(head + 4) == old else [new]:
                launch(0x2E2A5C, 0.016)
                execute(code, nd, 0, hold, 0)
                hold = int(g.cmd("p3"), 16)
            execute(0x2E5010, layer)
            execute(0x638BC0, move)
            assert int(g.cmd("p3"), 16) == sid("run-idle")
            execute(0x527EB8, a)
            assert int(g.cmd("p3"), 16) == custom + 512
            g.write(tmp + 512, ident)
            execute(0x2D6B60, ctl, 0x7339D08C, tmp + 512, tmp + 576, 0)
            local = read(tmp + 576, 3)
            setf(move + 372, prev)
            execute(0x52AE9C, a)
            obs = read(a + 592, 3)
            assert math.dist(local, obs) < 1e-5, (raw1, step1, raw2, step2, local, obs)
            q = min(1.0, (k + 1) * 0.016 / 0.2)
            alpha = q * q * (3 - 2 * q)
            expect = tuple(x + (y - x) * alpha for x, y in zip(step1, step2))[:3]

            error = max(math.dist(expect, local), math.dist(local, obs))
            assert error < 1e-5, (step1, step2, local, alpha)
            stats["channel_error"] = max(stats["channel_error"], error)
            fade = read(new + 216)[0]
            assert abs(fade - alpha) < 1e-5
            stats["fade_error"] = max(stats["fade_error"], abs(fade - alpha))
            prev = drive(n, n, prev, nominal)
            stats["two_node_steps"] += 1
            if start == 0.25 and k in (0, 4, 12, 14):
                stats["walk_to_idle"][k + 1] = [fade, obs[2], prev]
    assert (
        w(0x61014) == sid("auto")
        and w(0x61018) == 0x200
        and w(0x61020) == sid("idle")
        and w(0x6102C) == 0x40000000
    )
    # 61014: normalized phase >= .9. At the earliest eligible point,
    # during the next step, and at the terminal key, check that the
    # outgoing root has stopped even though its *weight* is not zero.
    cond = w(0x6101C)
    bounds = w(cond)
    assert cond == 0xC9758 and bounds == 0xE6148 and w(cond + 4) == 1 and w(cond + 8) == 0
    edge = keys + 0x1000
    g.write(edge, b[0x61014 : 0x61014 + 36])
    g.word(edge + 8, edge + 64)
    g.write(edge + 64, pack(">3I", edge + 96, w(cond + 4), 0))
    g.write(edge + 96, b[bounds : bounds + 12])
    stats["stopping"] = {}
    for phase in [0.899, 0.9, 0.912, 1.0]:
        launch(0x2DFD50, phase, 0.0, 0.0)
        execute(code, edge, 0, 0, 0, 0)
        assert int(g.cmd("p3"), 16) == int(phase >= 0.9)
        if phase < 0.9:
            continue
        initnode(old, names[2], 0x90B0)
        initnode(new, names[3], 0x8BA0, 0.0, 2.0)
        nodes([old, new])
        g.word(new + 204, 4)
        prev = 0.137
        sequence = []
        for tick in range(24):
            for node, name in [(old, names[2]), (new, names[3])]:
                if tick == 0:
                    setf(node + 232, phase if node == old else 0.0)
                execute(0x2E27D0, node)
                launch(0x2E4318, dt)
                execute(code, node, 0, 0, 0)
            hold = 0
            for nd in [new, old]:
                launch(0x2E2A5C, dt)
                execute(code, nd, 0, hold, 0)
                hold = int(g.cmd("p3"), 16)
            execute(0x2E5010, layer)
            execute(0x52AE9C, a)
            prev = drive(n, n, prev, nominal)
            assert read(a + 592, 3) == (0.0, 0.0, 0.0)
            assert read(new + 216)[0] < 1.0
            if tick < 3:
                sequence.append(prev)
            if tick >= 2:
                assert prev == 0.0
        stats["stopping"][phase] = sequence
    # Same actor/owner, no outside impulse, body callback byte +4 set.
    # Bypass publication of the yaw to the world. Stop BEFORE the world
    # query; 546230 performs its own 16ms conversion of actor +576.
    assert w(0x8BA0 + 4) == sid("idle") and w(w(0x8BA0 + 64) + 236) == 1
    actor_map = u(u(0xE105A8) - 32724)
    g.word(actor_map, inp + 512)
    g.word(actor_map + 4, 1)
    g.word(inp + 512, a)
    g.word(a + 56, 1)
    g.word(u(u(0xE1045C) - 32752), 1)
    execute(0x575744)
    assert int(g.cmd("p3"), 16) == a
    execute(0x4466F4)
    assert int(g.cmd("p3"), 16) == 0
    emit(0xF4B88, 0x4E800020)
    cb = inp + 1024
    g.word(cb, 0xD7D4B8)
    g.write(cb + 4, b"\x01")
    g.ok("Z0,545f7c,4")
    g.ok("Z0,63c314,4")
    entry = u(u(0xD7D4B8 + 8))
    g.word(a + 1304, sid("walk-hurt"))
    g.word(a + 1308, sid("walk-hurt"))
    stats["body_dispatch"] = {}
    for state_id, name in [(0x9188, "run"), (0x90B0, "run-idle"), (0x8BA0, "idle")]:
        initnode(old, names[0], state_id)
        nodes([old])
        execute(0x638BC0, move)
        assert int(g.cmd("p3"), 16) == sid(name)
        execute(0x527EB8, a)
        assert int(g.cmd("p3"), 16) == custom
        for on in (0, 1):
            g.write(cb + 4, bytes([on]))
            setf(a + 576, 0.0, 0.0, 0.137, 0.0)
            execute(entry, cb, a, stop_at=0x545F7C if on else 0x63C314)
            assert abs(read(a + 576, 3)[2] - 0.137) < 1e-7
            if on:
                assert int(g.cmd("p3"), 16) == a + 512
                assert int(g.cmd("p7"), 16) & 255 == 1
                stats["body_dispatch"][name] = hex(int(g.cmd("p43"), 16) - 4)
    # D7D4B8+8 → 63BF10..63C074. Cross the callback-byte gate,
    # distinguish the animation velocity from the ordinary one and
    # exercise the interior, not just the saturated ends of the mix.
    stats["start_dispatch"] = {}
    for i, suffix in enumerate(["f", "fr", "fl", "l", "r", "b", "bl", "br"]):
        state = 0x8E70 + i * 72
        name = "idle-run-" + suffix
        assert w(state + 4) == sid(name) and w(w(state + 64) + 236) == 1
        initnode(old, names[-1], state)
        nodes([old])
        execute(0x638BC0, move)
        assert int(g.cmd("p3"), 16) == sid(name)
        execute(0x527EB8, a)
        assert int(g.cmd("p3"), 16) == custom
        for on in (0, 1):
            g.write(cb + 4, bytes([on]))
            for phase in [0.0, 0.1, 0.2, 0.25, 0.3, 0.5, 1.0]:
                setf(old + 232, phase)
                setf(a + 576, 0.0, 0.0, 1.0, 0.0)
                setf(a + 592, dt, 0.0, 0.0, 0.0)
                execute(entry, cb, a, stop_at=0x545F7C)
                assert int(g.cmd("p3"), 16) == a + 512
                t = max(0.0, min((phase - 0.2) * 10.0, 1.0))
                assert math.dist(read(a + 576, 3), (1 - t, 0.0, t)) < 1e-5
        stats["start_dispatch"][name] = hex(int(g.cmd("p43"), 16) - 4)

    # 0x04: give 2D6408 a stationary animation anchor and feed back
    # the position each tick. Leaving the actor fixed would measure
    # the distance from the origin again, not the next body command.
    # Supplied idle predecessor (zero delta), 50 ms blend, no contacts
    # or steering. This is not a live perch or an inferred AP change.
    assert w(0x8E70 + 12) == 4
    initnode(old, names[3], 0x8BA0)
    initnode(new, names[-1], 0x8E70, 0.0, 0.05)
    nodes([old, new])
    g.word(new + 204, 2)
    stats["start_motion"] = []
    z = 0.0
    for k in range(12):
        g.write(tmp + 512, ident)
        setf(tmp + 520, z)
        execute(0x29CCC, a + 144, tmp + 512, 0)
        advance(new, names[-1], k * dt)
        hold = 0
        for node in [new, old] if u(head + 4) == old else [new]:
            launch(0x2E2A5C, dt)
            execute(code, node, 0, hold, 0)
            hold = int(g.cmd("p3"), 16)
        execute(0x2E5010, layer)
        execute(0x52AE9C, a)
        action = read(a + 592, 3)
        setf(a + 576, 1.0, 0.0, 0.0, 0.0)
        execute(entry, cb, a, stop_at=0x545F7C)
        phase, weight = read(new + 232)[0], read(new + 216)[0]
        target = sample(names[-1], 0x76655CC5, phase)[10]
        assert abs((target - z) * weight - action[2]) < 1e-5
        assert math.dist(read(a + 576, 3), tuple(x / dt for x in action)) < 1e-5
        z += action[2]
        stats["start_motion"].append((phase, weight, action[2], z))
    assert abs(z - 0.253503) < 1e-5
    g.write(a + 160, ident * 2)
    setf(a + 592, 0.0, 0.0, 0.0, 0.0)
    assert u(u(0xD7D448 + 0x10)) == 0x641988
    # Ground owner vtable slot +16. Supply the installed table and
    # execute only the flag publication through 641B24. Run +38 ends
    # with the symbol 10B8 → 63B0: a + (b-a)*t; b=phase+rate*dt,
    # t=instance[32]. For flagged rows the selected result is the
    # node rate; use that result below, not a full script interpreter.
    assert w(0x10B8) == 0x63B0 and w(0x1F290) == 0x63330
    assert w(0x63BE0) == sid("lerp")
    assert b[0x63B0:0x63DC].hex() == (
        "160018001601190016021a001703000017040100170500000604040517050200070404050503030400030300"
    )
    stats["clock_flag"] = {}
    instance = 0x2482000
    g.word(u(a + 292) + 168, instance)
    for name in ["walk-hurt", "run-fast-hurt", "run-hurt", "run"]:
        g.word(a + 1308, sid(name))
        g.word(instance + 32, 0xDEADBEEF)
        g.ok(f"P1f={move:016x}")
        g.ok("Z0,641b28,4")
        execute(0x641ADC, stop_at=0x641B28)
        g.ok("z0,641b28,4")
        stats["clock_flag"][name] = read(instance + 32)[0]
        assert read(instance + 32)[0] == rows[sid(name)]
    g.word(a + 1308, sid("walk-hurt"))
    g.word(a + 1304, sid("walk-hurt"))
    # The full, ordered run-idle edge array; relocate its nine
    # conditions and link the auto edge to idle as the loader does.
    # 2E6EB8 is the caller just before installing the successor.
    tbase = 0x2400000
    array = w(0x90B0 + 48)
    assert w(array) == 9 and w(array + 4) == 0x60EF4
    assert w(0x8BA0 + 4) == sid("idle")
    for i in range(9):
        item = w(array + 4) + 36 * i
        cond = w(item + 8)
        bounds = w(cond)
        assert w(cond + 4) == 1 and w(cond + 8) == 0
        g.write(tbase + item, b[item : item + 36])
        g.word(tbase + item + 8, tbase + cond)
        g.write(tbase + cond, pack(">3I", tbase + bounds, 1, 0))
        g.write(tbase + bounds, b[bounds : bounds + 12])
    g.write(tbase + array, pack(">II", 9, tbase + 0x60EF4))
    g.write(tbase + 0x8BA0, b[0x8BA0 : 0x8BA0 + 72])
    g.word(tbase + 0x61014 + 16, tbase + 0x8BA0)
    initnode(old, names[2], 0x90B0)
    nodes([old])
    g.word(old + 156, tbase + array)
    g.word(old + 136, 40)
    g.word(layer + 792, info)
    g.word(layer + 772, 0)
    g.ok("Z0,2e6eb8,4")
    for phase in [0.0, 0.899, 0.9, 0.912, 1.0]:
        setf(old + 232, phase)
        execute(0x2E3A50, old, sid("auto"), info)
        assert int(g.cmd("p3"), 16) == (tbase + 0x61014 if phase >= 0.9 else 0)
        execute(0x2E6C58, layer, stop_at=0x2E6EB8 if phase >= 0.9 else 0x2000100)
        if phase >= 0.9:
            assert int(g.cmd("p4"), 16) == tbase + 0x8BA0 and int(g.cmd("pa"), 16) == 4

    # No controller updates or collision feedback in this slice.
    # Accumulate longitudinal commands, *not* world displacement.
    # Start phase, stop entry within +6103C range and prior owner
    # speed are supplied. Probe the pre-tick gate before each advance.
    stats["release"] = []
    n = "walk-hurt"
    ident_name = sid(n)
    g.word(a + 1296, 423834018)
    g.word(a + 1300, ident_name)
    g.word(a + 1304, ident_name)
    g.word(a + 1308, ident_name)
    for start, enter, v0, exit_tick, total in [
        (0.0, 0.0, 1.85, 76, 0.723602),
        (0.25, 0.05, 1.85, 72, 0.555712),
        (0.5, 0.1, 1.85, 68, 0.555712),
        (0.75, 0.0, 0.0, 76, 0.092703),
    ]:
        record = dict(phase=start, entry=enter, prior=v0, steps={})
        stats["release"].append(record)
        initnode(old, names[0], 0x9188)
        initnode(new, names[2], 0x90B0, 0.0, 0.2)
        nodes([old, new])
        g.word(new + 156, tbase + array)
        g.word(new + 136, 40)
        g.word(new + 204, 2)
        setf(old + 232, start)
        setf(new + 232, enter)
        prev = v0
        distance = 0
        for k in range(92):
            execute(0x2E3A50, new, sid("auto"), info)
            if int(g.cmd("p3"), 16):
                assert k + 1 == exit_tick and abs(distance - total) < 2e-6 and prev == 0.0
                execute(0x2E6C58, layer, stop_at=0x2E6EB8)
                assert int(g.cmd("p4"), 16) == tbase + 0x8BA0 and int(g.cmd("pa"), 16) == 4
                record.update(
                    exit_tick=k + 1,
                    exit_phase=read(new + 232)[0],
                    requested_m=distance,
                    final_speed=prev,
                )
                break
            active = [new, old] if u(head + 4) == old else [new]
            for nd in active:
                execute(0x2E27D0, nd)
            hold = 0
            for nd in active:
                launch(0x2E2A5C, 0.016)
                execute(code, nd, 0, hold, 0)
                hold = int(g.cmd("p3"), 16)
            for nd in active:
                launch(0x2E4318, 0.016)
                execute(code, nd, 0, 0, 0)
            execute(0x2E5010, layer)
            execute(0x52AE9C, a)
            prev = drive(n, n, prev, 0.0)
            distance += prev * 0.016
            if k in (0, 4, 12, 13, 24, 36, 39, 48, 62, 66, 69):
                record["steps"][k + 1] = dict(
                    phase=read(new + 232)[0],
                    weight=read(new + 216)[0],
                    dz=read(a + 592, 3)[2],
                    speed=prev,
                    requested_m=distance,
                )
        else:
            raise RuntimeError("no auto")
    return stats


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("elf", "player", "hurt"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    b = args.player.read_bytes()
    bank = PAK(args.hurt)
    print(json.dumps(run(args.elf, args.qemu, lambda g, u, e: fixture(g, u, e, b, bank)), indent=2))
