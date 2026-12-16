#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: verify the inverse action-point and two blend clocks for Vault.

Give the local EBOOT.elf, dc1/anim-player.bin, actor27/proto.pak and
anim-proto-hurt.pak. QEMU runs the original node updates and transition
mixer against supplied leaves, flags and poses. The fixture uses unrotated,
non-parented anchors and supplied outgoing movement or grip leaves, not graph selection,
skill arbitration, event delivery, collision or a live console frame.
No game code or art is written out.
"""
from pathlib import Path
from replay_nd_bar_hand_landing import original_channels
from audit_nd_particle_post import PAK
from struct import pack, unpack, unpack_from
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
import math, argparse, json, shutil


def inverse_key(sample):
    """Translation of the inverse rigid action-pack reference transform."""

    def cross(a, b):
        x, y, z = a
        u, v, w = b
        return (y * w - z * v, z * u - x * w, x * v - y * u)

    q = [-x for x in sample[4:7]]
    p = [-x for x in sample[8:11]]
    a = cross(q, p)
    b = cross(q, a)
    return [v + 2 * (sample[7] * i + j) for v, i, j in zip(p, a, b)]


def fixture(g, u, execute, b, bank, hurt):
    w = lambda i: unpack_from(">I", b, i)[0]
    dt = 0.016
    a, clock, game, custom = 0x2300000, 0x23B0000, 0x2350000, 0x2370000
    code = 0x2008000

    def emit(pc, *insn):
        g.write(pc, pack(f">{len(insn)}I", *insn))

    def result(pc, val):
        emit(pc, 0x3C600000 | (val >> 16), 0x60630000 | (val & 0xFFFF), 0x4E800020)

    def read(p, n=1):
        return unpack(f">{n}f", g.read(p, 4 * n))

    def setf(p, *vals):
        g.write(p, pack(f">{len(vals)}f", *vals))

    g.word(u(u(0xE106F4) - 32768), game)
    g.word(game + 80, clock)
    g.word(clock + 12, 1000)
    setf(clock + 20, dt)
    # Ordinary layer, no markers, event handlers or outside requests.
    # Keep the actor transform distinct from its identity local offset.
    g.word(a + 292, 0x233C000)
    emit(0x6B6380, 0x4E800020)
    g.write(u(u(0xE10574) - 31992), bytes(1))
    ordinary = ["idle^vault", "run^vault", "vault^run", "vault^idle", "vault^fall"]
    ordinary += ["ledge-grab^vault", "ledge-hang^vault", "ledge-grab-base", "ledge-hang-idle-base"]
    ordinary += ["vault^ledge-grab", "vault^ledge-hang"]
    injured = ["walk-hurt", "idle^vault-hurt", "vault^idle-hurt"]
    periods, sample, _ = original_channels(g, execute, bank, ordinary, base=0x3600000)
    hp, hurt_sample, _ = original_channels(g, execute, hurt, injured, base=0x2500000)
    periods.update(hp)
    refs = {}
    for pak, names, base in ((bank, ordinary, 0x3600000), (hurt, injured, 0x2500000)):
        pages = [pak.u32(44 + 12 * i) for i in range(pak.u32(16))]
        for p in pak.items["ANIM"]:
            n = pak.text(max(x for x in pages if x <= p) + pak.u32(p - 28))
            if n in names:
                refs[n] = base + p - 32
    states = {
        "ledge-grab": 0x9890,
        "edge^vault": 0x13DA8,
        "run": 0x9188,
        "idle^vault": 0x13D60,
        "run^vault": 0x13DF0,
        "vault^run": 0x13EC8,
        "vault^idle": 0x13E80,
        "vault^fall": 0x13F58,
        "vault^edge": 0x13F10,
    }
    for name, address in states.items():
        assert w(address + 4) == sid(name)
    info, keys, tmp = 0x2210000, 0x2345000, 0x2292000
    layer, old, new = 0x2340000, 0x2341000, 0x2342000
    head = layer + 808
    ident = pack(">8f", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    setf(layer + 0x800 + 72, 1.0)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, ident)
    # Already-bound leaves; skip descriptor resolution, not sampling.
    result(0x2E06E0, 1)
    g.write(info, b[w(0x1310 + 40) : w(0x1310 + 40) + 648])
    setf(tmp, dt)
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

    # Bound layer. Stop the phase walk before unrelated job emission.
    g.word(layer + 4, layer + 0x800)
    g.word(layer + 780, 648)
    g.word(layer + 792, info)
    g.write(
        code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E7FC8 - code - 4) & 0x3FFFFFC))
    )
    g.ok("Z0,2e81c0,4")
    xyz = lambda ptr: read(ptr, 3)
    val = lambda ptr: read(ptr)[0]
    results = {}
    for out_state, in_state, outgoing, incoming in [
        ("run", "idle^vault", "walk-hurt", "idle^vault"),
        ("idle^vault", "vault^fall", "idle^vault", "vault^fall"),
        ("run", "run^vault", "walk-hurt", "run^vault"),
        ("idle^vault", "vault^run", "idle^vault", "vault^run"),
        ("run^vault", "vault^idle", "run^vault", "vault^idle"),
        ("run", "idle^vault", "walk-hurt", "idle^vault-hurt"),
        ("idle^vault", "vault^idle", "idle^vault-hurt", "vault^idle-hurt"),
        ("ledge-grab", "edge^vault", "ledge-grab-base", "ledge-grab^vault"),
        ("ledge-grab", "edge^vault", "ledge-hang-idle-base", "ledge-hang^vault"),
        ("edge^vault", "vault^edge", "ledge-grab^vault", "vault^ledge-grab"),
        ("edge^vault", "vault^edge", "ledge-grab^vault", "vault^ledge-hang"),
        ("edge^vault", "vault^run", "ledge-grab^vault", "vault^run"),
        ("edge^vault", "vault^idle", "ledge-hang^vault", "vault^idle"),
    ]:
        entry = out_state == "run"
        # 700EC0 binds two absolute nodes, .2 s for both fades.
        # Keep the old ground fixture's .3 m lip and .4 s motion.
        from_edge = in_state == "edge^vault"
        edge_exit = out_state == "edge^vault"
        prior = (0.0, 1.0, -0.25 if from_edge or edge_exit else -0.3)
        anchor = prior if entry or from_edge else (0.0, 1.0, 0.0)
        rows = []
        initnode(old, outgoing, states[out_state])
        initnode(new, incoming, states[in_state], 0.0, 0.2)
        fade = 0.4 if entry else 0.2
        setf(new + 220, fade, fade, 0.0)
        setf(old + 232, 0.2 if entry or from_edge else 0.80000007)
        setf(new + 232, 0.0)
        for node, ap in [(old, prior), (new, anchor)]:
            setf(node + 32, *ap, 0.0, 0.0, 0.0, 0.0, 1.0)
            g.word(node + 248, tmp + (0x1100 if node == old else 0x1500))
            g.word(node + 252, 648)
            execute(0x2E27D0, node)
        prev = [0, 0, -0.2]
        nodes([old, new])
        # The last high-drop frame before 6FFBB0 observes phase > .7.
        ticks = 27 if incoming == "vault^fall" else 26
        if from_edge or edge_exit:
            threshold = 0.8 if from_edge else 0.6 if in_state == "vault^edge" else 0.3
            ticks = int(periods[incoming] * threshold / dt) + 1
        for t in range(1, ticks + 1):
            setf(tmp + 512, *prev, 0.0, 0.0, 0.0, 0.0, 1.0)
            g.ok(f"P9={tmp:016x}")
            execute(code, layer, 0, 0, stop_at=0x2E81C0)
            execute(0x2D5C80, new + 0x800, new, tmp + 192)
            goal = xyz(tmp + 192)
            if u(head + 4) == old and not entry:
                execute(0x2D5C80, old + 0x800, old, tmp + 192)
                start = [p + d for p, d in zip(prior, xyz(tmp + 192))]
            else:
                start = [p + d for p, d in zip(prev, xyz(u(old + 100)))]
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            here = xyz(tmp + 544)
            weight, pose = val(new + 228), val(new + 216)
            phase = val(new + 232)
            raw = inverse_key(
                (hurt_sample if incoming in injured else sample)(
                    incoming, 0xEB87513F, phase
                )
            )
            predicted = [
                p + (q + r - p) * weight for p, q, r in zip(start, anchor, raw)
            ]
            error = math.dist(here, predicted)
            assert abs(weight - min(1, t * dt / fade)) < 1e-6
            assert abs(pose - min(1, t * dt / 0.2)) < 1e-6
            assert abs(phase - t * dt / periods[incoming]) < 1e-6
            assert math.dist(goal, raw) < 1e-6, (incoming, t, raw, goal)
            assert error < 1e-6, (incoming, t, here, predicted)
            rows.append(
                dict(
                    tick=t,
                    phase=phase,
                    pose=pose,
                    motion=weight,
                    position=here,
                    error=error,
                )
            )
            prev = here
        key = "edge/" + incoming if from_edge or edge_exit else incoming
        results[key] = dict(
            outgoing=outgoing, entry=entry or from_edge, seconds=periods[incoming], rows=rows
        )
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("elf", "player", "proto", "hurt"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    b = args.player.read_bytes()
    bank = PAK(args.proto)
    print(
        json.dumps(
            run(
                args.elf,
                args.qemu,
                lambda g, u, e: fixture(g, u, e, b, bank, PAK(args.hurt)),
            ),
            indent=2,
        )
    )
