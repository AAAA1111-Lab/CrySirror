#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run isolated BCAS20097 overhead-jump and hand receiver gates.

Uses only the owner's hash-checked EBOOT.elf. Synthetic actor, geometry
and collision inputs are identified below. No proprietary bytes are bundled.
This is NOT an original console run, a PS3 frame trace or a physics oracle.
"""
import argparse
import json
import math
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid


def original_channels(g, execute, pkg, names, *, base=0x2500000):
    """Load just the named original channel headers and data into offline RAM."""
    pages = [pkg.u32(44 + i * 12) for i in range(pkg.u32(16))]
    items = {pkg.text(max(x for x in pages if x <= at) + pkg.u32(at - 28)): at
             for at in pkg.items["ANIM"]}
    # Preserve packaged layout and relocation targets in QEMU, while
    # loading only the requested ANIM headers, CD headers and raw channels.
    shim, out = 0x2001000, 0x2392000

    def relocate(at, size):
        g.write(base + at, pkg.b[at:at + size])
        for slot, target in pkg.pointers.items():
            if at <= slot < at + size:
                g.word(base + slot, base + target)

    periods = {}
    for name in names:
        at = items[name]
        cd, raw = pkg.u32(at + 8), pkg.u32(at + 12)
        relocate(at - 32, 60)
        relocate(cd, 48)
        relocate(raw, 8 + 4 * pkg.u32(raw))
        for i in range(pkg.u32(raw)):
            header = pkg.u32(raw + 8 + 4 * i)
            data = pkg.u32(header + 4)
            relocate(header, 8)
            relocate(data, 100)
            stride = pkg.u16(data + 92)
            if stride:
                relocate(pkg.u32(data + 88), stride * pkg.u16(data + 98))
        fps = unpack(">f", pkg.b[cd + 28:cd + 32])[0]
        periods[name] = (pkg.u16(cd + 34) - 1) / fps

    def shim_to(pc, fn):
        g.write(pc, pack(">2I", 0xC02B0000, 0x48000000 | ((fn - pc - 4) & 0x3FFFFFC)))

    def with_f1(value):
        g.write(out + 64, pack(">f", value))
        g.ok(f"Pb={out + 64:016x}")

    shim_to(shim, 0x2EB898)
    shim_to(shim + 16, 0x2E291C)

    def sample(name, key, phase, *, mirrored=False):
        with_f1(phase)
        execute(shim, base + items[name] - 32, key, 0, out, int(mirrored), 0, 0)
        assert int(g.cmd("p3"), 16) == 1
        return unpack(">12f", g.read(out, 48))

    def update(node, dt):
        with_f1(dt)
        execute(shim + 16, node)
        return unpack(">f", g.read(node + 216, 4))[0]

    return periods, sample, update


def jump_boundary(g, execute, pkg, phase, entry, start_tick):
    """Replay the launch through the first fall sample, not a PS3 frame trace."""
    swing, jump, fall = "swing-bars-swing", "swing-bars-jump", "swing-bars-jump^fall"
    periods, sample, update = original_channels(g, execute, pkg, (swing, jump, fall))

    def target(name, phase):
        v = sample(name, 0xEB87513F, phase)
        # Identity rotations on these particular nodes: inverse of the
        # action reference is simply its negative translation.
        assert math.dist(v[4:8], [0., 0., 0., 1.]) < 1e-5
        return [-x for x in v[8:11]]

    # Controlled host phases, not measured retail launch conditions.
    # anim-player.bin +B517C: cubic fade .1. +B5438: in-place.
    node = 0x2392100
    g.word(node + 204, 2)
    g.write(node + 208, pack(">2f", .1, .1))
    g.write(node + 216, pack(">f", 0.))
    nominal = math.dist(target(jump, 1.), target(fall, 0.))
    mixed = []
    last_jump = math.floor(periods[jump] * (1. - entry) / .016)
    for tick in range(1, last_jump + 2):
        weight = update(node, .016)
        elapsed = entry * periods[jump] + .016 * tick
        old = target(swing, phase + .016 * tick / periods[swing])
        new = (target(jump, elapsed / periods[jump]) if elapsed < periods[jump]
               else target(fall, (elapsed - periods[jump]) / periods[fall]))
        local = [(1. - weight) * a + weight * b for a, b in zip(old, new)]
        mixed.append(dict(tick=start_tick + 1 + tick, weight=weight, target=local))
    # Preserve the boundary metric, and report earlier launch motion
    # separately: the largest step need not coincide with state change.
    deltas = [(math.dist(a["target"], b["target"]), b["tick"]) for a, b in zip(mixed, mixed[1:])]
    step = deltas[-1][0]
    peak, peak_tick = max(deltas)
    assert abs(nominal - .175009) < 1e-5
    return dict(scope="original AP and fade functions, host phases and weighted sum",
                endpoint_gap_m=nominal, samples=mixed, mixed_step_m=step,
                peak_step_m=peak, peak_tick=peak_tick)


def load_proto(path):
    from hashlib import sha256
    from audit_nd_particle_post import PAK
    expected = "d3cbb55449bbd9a6557139bb853f386c2de33e6b65379392321634903578acfe"
    if path.stat().st_size != 8320864 or sha256(path.read_bytes()).hexdigest() != expected:
        raise ValueError("unexpected actor27 proto.pak revision")
    return PAK(path)


def probe(g, u, execute, pkg=None):
    result = {"scope": "isolated predicates only, controlled inputs"}
    # 6F5F24 registers the receivers. Use its own chosen vtables.
    execute(0x6F5F24, 1, 65535)
    execute(0x6F11EC)
    table = int(g.cmd("p3"), 16)
    n = u(table + 388)
    assert n == 12
    item = u(table + 7 * 4)
    receiver = g.read(u(item + 16), 24).split(b"\0")[0].decode()
    methods = [u(u(u(item + 32) + offset)) for offset in (4, 8, 12, 16)]
    assert receiver == "HandLanding"
    assert methods == [0x6F82D8, 0x6F4CB0, 0x6F9258, 0x6F8ABC]
    result["6F5F24"] = dict(count=n, index=7, name=receiver, methods=list(map(hex, methods)))

    # The owner's primary controller and a single synthesized live node.
    owner, actor, anim, ctrl, node, skill, jump = range(0x2310000, 0x2380000, 65536)
    for addr, value in (
        (owner + 172, actor), (actor + 292, anim), (anim + 152, 1), (anim + 8, ctrl),
        (ctrl + 4, 2), (ctrl + 12, 1933168780), (ctrl + 808, node), (node, ctrl + 808),
        (skill + 4, actor), (skill + 184, jump),
    ):
        g.word(addr, value)
    g.write(ctrl + 48, b"\1")
    g.write(skill + 144, pack(">4f", 0., 0., 1., 0.))
    gates = {}
    for vtable in (0xD82C68, 0xD82CF8):
        g.word(jump, vtable)
        execute(0x6EEE08, skill)
        gates[hex(vtable)] = int(g.cmd("p3"), 16) & 255
    assert not any(gates.values())
    result["6EEE08"] = gates

    allowed = {}
    for phase in (.03999, .04, .2, .7, .70001):
        g.write(node + 232, pack(">f", phase))
        execute(0x5A83D8, skill)
        bit = int(g.cmd("p3"), 16) & 255
        assert bit == int(.04 <= phase <= .7)
        allowed[str(phase)] = bit
    result["5A83D8_only_not_launch"] = allowed

    # 5ABE90: primary node ID controls entry to the swing skill's
    # input branch (not the approximate timestamp of the next graph edge).
    # 5AA904: after the unrelated directional query, exercise its real
    # normalized-phase and pressed-input tests, not the launch physics.
    g.word(owner, 0xD74AD8)
    g.word(actor + 6656, owner)
    assert u(u(0xD74AD8 + 0x38)) == 0x5A8130
    pad = u(u(0xE105BC) - 32168)
    assert pad == 0xE60200
    stops = (0x5AC190, 0x5AC564, 0x5AA95C)
    for pc in stops:
        g.ok(f"Z0,{pc:x},4")
    presses = []
    for mode, phase, hit, held, accepted in (
        ("swing-enter", .38, 32, 32, 0), ("swing-180", .38, 32, 32, 0),
        ("swing", .03999, 32, 32, 0), ("swing", .04, 32, 32, 1),
        ("swing", .38, 0, 32, 0), ("swing", .38, 64, 64, 0),
        ("swing", .7, 32, 32, 1), ("swing", .70001, 32, 32, 0),
    ):
        g.word(node + 112, sid("ledge-overhead-" + mode))
        g.write(node + 232, pack(">f", phase))
        g.word(pad + 0x928, hit)
        g.word(pad + 0x930, held)
        g.word(skill + 64, 0)
        g.ok(f"P18={actor:016x}")
        g.ok(f"Pa={owner:016x}")
        stop = 0x5AC564 if mode == "swing" else 0x5AC190
        execute(0x5AC160, stop_at=stop)
        if stop == 0x5AC564:
            for reg, value in ((27, skill), (30, u(0xE105BC)), (31, skill)):
                g.ok(f"P{reg:x}={value:016x}")
            execute(0x5AAAA0, stop_at=0x5AA95C)
        actual = u(skill + 64)
        assert actual == accepted
        presses.append([mode, phase, hit, held, actual])
    result["5AC160_5AAAA0_mode_phase_hit_held_request"] = presses
    for pc in stops:
        g.ok(f"z0,{pc:x},4")

    # Run only the normal swing integration (requests 0 and 1). The
    # timer pointer is synthetic. Initial values: 5AA6B8, negative
    # entry path. +44, +48 are controlled zero, not the console pose.
    game, clock = 0x23A0000, 0x23B0000
    timer_ptr = u(u(0xE17D38 - 30276) - 32768)
    original_game = u(timer_ptr)
    original_skill = g.read(skill + 16, 52)
    g.word(timer_ptr, game)
    g.word(game + 80, clock)
    toc = u(0xE105BC)
    stops = (0x5AA724, 0x5AA7C4, 0x5AC0EC, 0x5AC278, 0x5AC48C, 0x5AC7B0, 0x5AC8A4, 0x5ACBC8)
    for pc in stops:
        g.ok(f"Z0,{pc:x},4")
    sampled = {}
    for dt in (.016, 1/30., 1/60.):
        g.write(clock + 20, pack(">f", dt))
        # Original constructor stores velocity, angle and fade duration.
        # Skip the branch to alternate entry and the unrelated callbacks.
        execute(0x5AA6B8, skill, stop_at=0x5AA724)
        execute(0x5AA7BC, stop_at=0x5AA7C4)
        assert g.read(skill + 32, 8) == pack(">ff", 0., -3.4)
        assert g.read(skill + 52, 8) == pack(">ff", 0., .5)
        g.write(skill + 44, pack(">ff", 0., 0.))
        g.word(skill + 64, 1)
        g.ok(f"P19={ctrl:016x}")
        for reg, value in ((30, toc), (31, skill)):
            g.ok(f"P{reg:x}={value:016x}")
        rows = []
        for n in range(1, int(1.3 / dt)):
            execute(0x5AC0C0, stop_at=0x5AC0EC)
            execute(0x5AC1C8, stop_at=0x5AC278)
            a, v, _, old, old_v, weight = unpack(">6f", g.read(skill + 32, 24))
            match = v > 0 and weight * a + (1 - weight) * old > 0 and weight > .9
            rows.append([n, a, v, weight, match])
            execute(0x5AC454, stop_at=0x5AC7B0 if match else 0x5AC48C)
            if match:
                break
        assert match and n == {0.016: 69, 1/30.: 33, 1/60.: 66}[dt]
        sampled[str(dt)] = [*rows[:2], *rows[-2:]]
    result["5AC1C8_5AC788_only_tick_angle_velocity_weight_gate"] = sampled
    # Supply the prediction bit at the return from 6F1224. A pass here
    # still only reaches the next query; no receiver result is supplied.
    predictions = []
    for phase, prediction, allowed in ((.19999, 0, 0), (.19999, 1, 1), (.20001, 0, 1)):
        g.write(node + 232, pack(">f", phase))
        execute(0x5AC454, stop_at=0x5AC7B0)
        execute(0x5AC888, prediction, stop_at=0x5AC8A4 if allowed else 0x5ACBC8)
        predictions.append([phase, prediction, allowed])
    result["5AC888_phase_predict_reach_query"] = predictions
    for pc in stops:
        g.ok(f"z0,{pc:x},4")
    # Interpret the clip argument at host phases and the two saturation
    # boundaries. +164 is the animation-info pointer returned by 2D2BB8.
    info = 0x23C0000
    g.word(anim + 164, info)
    g.ok(f"P18={actor:016x}")
    g.ok("Z0,5ac160,4")
    arguments = {}
    for phase in (.2, .204, .233538684, .65):
        g.write(node + 232, pack(">f", phase))
        execute(0x5AC0C0, stop_at=0x5AC160)
        arg = unpack(">f", g.read(info + 128, 4))[0]
        assert abs(arg - min(1., max(0., (phase - .2) / .15)) * .833) < 1e-6
        arguments[phase] = arg
    result["5AC10C_phase_to_info128"] = arguments
    g.ok("z0,5ac160,4")
    g.word(timer_ptr, original_game)
    g.write(skill + 16, original_skill)

    # Skip unrelated debug drawing at 6ED564. Start at 6ED250 in the
    # update, stop at return/dispatch, before executing the scene query.
    for pc in (0x6ED2E8, 0x6ED408):
        g.ok(f"Z0,{pc:x},4")
    updates = []
    for state, weight, armed, stop in (
        ("ledge-overhead-swing-jump-long", 1., 0, 0x6ED2E8),
        ("ledge-overhead-swing-jump^fall", .99999, 0, 0x6ED2E8),
        ("ledge-overhead-swing-jump^fall", 1., 1, 0x6ED2E8),
        ("ledge-overhead-swing-jump^fall", 1., 1, 0x6ED408),
    ):
        g.word(node + 112, sid(state))
        g.write(node + 228, pack(">ff", weight, .24))
        for reg, value in ((31, skill), (17, owner), (15, skill), (14, owner), (30, u(0xE106D4))):
            g.ok(f"P{reg:x}={value:016x}")
        execute(0x6ED250, stop_at=stop)
        assert g.read(skill + 242, 1)[0] == armed
        updates.append(dict(state=state, weight=weight, armed=armed, stopped=hex(stop)))
    result["6ED250"] = updates

    # These two calling shims load vector and floating-point arguments
    # from a scratch block, then tail-call unchanged EBOOT instructions.
    shim, base, out = 0x2000800, 0x2380000, 0x2382000
    for addr, fn, n in ((shim, 0x6F3230, 5), (shim + 128, methods[2], 2)):
        words = [0xC02B0050]
        for i in range(n):
            words.extend([0x38000000 | i * 16, 0x7C0000CE | ((2 + i) << 21) | (11 << 16)])
        words.append(0x48000000 | ((fn - addr - len(words) * 4) & 0x3FFFFFC))
        g.write(addr, pack(f">{len(words)}I", *words))
    projected = []
    for x, width, expect in (
        (-.365, 1., None), (-.36, 1., .1), (0., 1., 0.), (.05, 1., .05),
        (.99, 1., .99), (1., 1., 1.), (1.34, 1., .9), (1.365, 1., None),
        (-.15, 10., .5), (10.15, 10., 9.5), (.151, .001, 0.), (.0005, .001, .0005),
    ):
        vectors = [(x, 0., 0.), (0., 0., 1.), (0., 2., 1.), (width, 2., 1.), (0., 1., 0.)]
        g.write(base, b"".join(pack(">4f", *v, 0.) for v in vectors) + pack(">f", 20.))
        g.write(0x2020000 + 112, pack(">Q", out))
        g.ok(f"Pb={base:016x}")
        execute(shim)
        value = unpack(">f", g.read(out, 4))[0] if int(g.cmd("p3"), 16) & 255 else None
        assert value is None if expect is None else abs(value - expect) < 1e-5
        projected.append([x, width, value])
    result["6F3230_actor_x_width_result_x"] = projected

    accepted = {}
    for dist in (.649, .651):
        g.write(base, pack(">8f", 0., 0., 0., 0., 0., 0., 1., 0.))
        g.ok(f"Pb={base:016x}")
        execute(shim + 128, 0, 0, *unpack(">2Q", pack(">4f", dist, 0., 0., 0.)), 0, 0)
        bit = int(g.cmd("p3"), 16) & 255
        assert bit == int(dist < .65)
        accepted[str(dist)] = bit
    result["6F9258"] = accepted

    # Generate the actual eight requests, then replace only the collision
    # result fractions (including the no-hit sentinel) before the classifier.
    frame, rays = 0x2390000, 0x2390100
    g.write(frame, pack(">8f", 0., 0., 0., 0., 0., 0., 0., 1.))
    execute(0x507860, frame, rays, 8)
    for i in range(8):
        cast = unpack(">9f", g.read(rays + 144 * i, 36))
        if i < 7:
            a = math.radians((3 - i) * 20)
            start = [0., -.23094013 - .5 * math.cos(a), .5 * math.sin(a)]
            offset = [0., -1.4 * math.cos(a), 1.4 * math.sin(a)]
        else:
            start, offset = [0., -1.2, 0.], [0., .75, 0.]
        assert math.dist(cast[:3], start) < 1e-5 and math.dist(cast[4:7], offset) < 1e-5
        assert abs(cast[8] - .2) < 1e-5
    selected = {}
    stop = 0x6F7368
    g.ok(f"Z0,{stop:x},4")
    for hit in range(-1, 8):
        for i in range(8):
            g.write(rays + 144 * i + 132, pack(">f", .5 if i == hit else -1.))
        execute(0x506F9C, frame, rays, 8, frame + 32)
        kind = int(g.cmd("p3"), 16) & 255
        g.ok(f"P1f={frame:016x}")
        execute(0x6F7344, kind, stop_at=stop)
        state_id = int(g.cmd("p1c"), 16) & 0xFFFFFFFF
        expected = "1-hand-grab-hang" if hit < 0 else "2-hand-grab"
        assert state_id == sid(expected)
        selected[str(hit)] = [kind, hex(state_id), expected]
    result["507860_506F9C_6F7344_single_hit_minus_one_means_none"] = selected
    if pkg is not None:
        for phase, tick, expected in ((.233538684, 15160, .317666), (.204, 15156, .274444)):
            check = jump_boundary(g, execute, pkg, phase, arguments[phase], tick)
            assert abs(check["mixed_step_m"] - expected) < 1e-5
            result[f"2EB898_2E291C_at_{phase}"] = check
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument("--proto", type=Path, help="Optional unpacked proto.pak from actor27.psarc")
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 is required")
    pkg = load_proto(args.proto) if args.proto else None
    print(json.dumps(run(args.elf, args.qemu, lambda g, u, execute: probe(g, u, execute, pkg)), indent=2))
