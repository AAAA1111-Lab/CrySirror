#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Conditional BCAS20097 intro root trace, following replay_nd_museum_ground_frame.

Usage: replay_nd_museum_entry_motion.py EBOOT.elf anim-player.bin proto.pak anim-fight-museum.pak player-combos.bin
All files are from the owner's installation. No game files are emitted.

The live Continue sample uses the stationary move^idle2 at 1.760 and a supplied
primary #5 contact. Both reachable intro rows are measured independently, not
a replay of the original target query, timing, RNG, collision, pose or AI.
5D3310 passes row +50 to 68BF70 -> 4FD72C -> 4FCE28 -> 2E7C38 (curve 1).
Construct those two nodes in isolated memory; bypass graph re-selection and
side effects 2E06E0 / 2E0FF0, supply the phases and leaf pointers explicitly.
2E27D0, 2E2A5C, 2E5010, 2D6408 execute original PPU instructions at 16 ms.
Output rows: tick, incoming motion weight, xyz, xyzw rotation, distance from idle.
With --running, supply the moving #9 sample from museum-lower-balcony-gate-contact.json.
The old leaf is move (phase +232), not a stationary rest pose. Also execute
2E4318 and carry each mixed world root into the next 2D6408 invocation.
Three old-node align delta components replace distance in the output. Only
the selected leaf pair is isolated, not a complete outgoing blend tree.

With --stairs, use the #6 sample at 137.728. Seed both phases once, then
let the original 2E7FC8 layer advance them until 2E81C0 (before the game
callback/update of the head). Append old normalized phase +232, previous phase +236,
excess +240 and still linked behind the active head. No manual old-node wrap.
"""
import sys, math, json, shutil
from pathlib import Path
from struct import pack, unpack, unpack_from
from replay_nd_bar_hand_landing import original_channels
from replay_nd_museum_ground_frame import (
    HERO,
    FIVE,
    YAW,
    RUNNER,
    RUN_YAW,
    NINE,
    MOVE_SECONDS,
    STAIR_RUNNER,
    STAIR_YAW,
    SIX,
    STAIR_SECONDS,
)
from replay_nd_message_button import run
from audit_nd_particle_post import PAK
from audit_nd_campaign_tasks import sid


def probe(g, u, execute):
    b = Path(sys.argv[2]).read_bytes()

    def w(at):
        return unpack_from(">I", b, at)[0]

    def setf(at, *v):
        g.write(at, pack(f">{len(v)}f", *v))

    info, keys, tmp, code = 0x2210000, 0x2345000, 0x2292000, 0x2008000
    layer, old, new = 0x2340000, 0x2341000, 0x2342000
    head = layer + 808

    def tr(p, y):
        return pack(">8f", *p, 1.0, 0.0, math.sin(y / 2), 0.0, math.cos(y / 2))

    ident = tr((0, 0, 0), 0)
    running = len(sys.argv) == 7
    initial, yaw, target = (RUNNER, RUN_YAW, NINE) if running else (HERO, YAW, FIVE)
    stairs = running and sys.argv[6] == "--stairs"
    if stairs:
        initial, yaw, target = STAIR_RUNNER, STAIR_YAW, SIX
    hero = tr(initial, yaw)
    anchor = tr(target, math.atan2(target[0] - initial[0], target[2] - initial[2]))
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(layer + 4, layer + 0x800)
    setf(layer + 0x800 + 72, 1.0)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.write(layer + 160, ident)
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    g.write(tmp + 512, hero)
    g.write(info, b[w(0x1310 + 40) : w(0x1310 + 40) + 648])
    g.word(layer + 792, info)
    g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))
    g.word(0x2E0FF0, 0x4E800020)
    setf(tmp, 0.016)
    g.write(code, pack(">II", 0xC0290000, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC)))
    move_code = code + 64
    if running:
        driver = 0x2E7FC8 if stairs else 0x2E4318
        if stairs:
            g.ok("Z0,2e81c0,4")
            g.word(layer + 780, 648)
        g.write(
            move_code,
            pack(">II", 0xC0290000, 0x48000000 | ((driver - move_code - 4) & 0x3FFFFFC)),
        )
    old_leaf, old_state, old_name = (
        ("move", 0x9188, "run") if running else ("move^idle2", 0x90B0, "run-idle")
    )
    intro = "hero-open-fw-rnh-haymaker-enter"
    back = "hero-open-fw-rnh-backhand-enter"
    refs, periods = {}, {}
    for pkg, bank, names in [
        (PAK(Path(sys.argv[3])), 0x2500000, (old_leaf,)),
        (PAK(Path(sys.argv[4])), 0x4600000, (intro, back)),
    ]:
        t, _, _ = original_channels(g, execute, pkg, names, base=bank)
        periods.update(t)
        pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
        for pos in pkg.items["ANIM"]:
            name = pkg.text(max(x for x in pages if x <= pos) + pkg.u32(pos - 28))
            if name in names:
                refs[name] = bank + pos - 32
    assert w(old_state + 4) == sid(old_name) and w(0xB1E0 + 4) == sid("fight-combo-state")
    assert w(old_state + 12) == 0 and w(0xB1E0 + 12) == 0x200004
    combo = Path(sys.argv[5]).read_bytes()
    assert unpack_from(">I", combo, 0x348)[0] == 0x875656B6
    sid0, off = unpack_from(">II", combo, 0xF8)
    count, rows_at = unpack_from(">II", combo, off)
    assert sid0 == 0x875656B6 and count == 2
    blends = {
        unpack_from(">I", combo, rows_at + 108 * i)[0]: unpack_from(
            ">f", combo, rows_at + 108 * i + 80
        )[0]
        for i in range(count)
    }
    assert set(blends) == {sid(intro), sid(back)}
    rows = {}
    for action in (intro, back):
        g.write(tmp + 512, hero)
        active = [old, new]
        g.write(layer + 800, pack(">4I", layer + 800, layer + 800, new, old))
        for i, node in enumerate(active):
            name, state = (old_leaf, old_state) if not i else (action, 0xB1E0)
            leaf = node + 0x400
            g.write(node, bytes(512))
            g.write(
                node, pack(">II", active[i - 1] if i else head, active[i + 1] if not i else head)
            )
            g.write(leaf - 4, pack(">5I", 0xEF949D7D, sid(name), 0, refs[name], 0))
            g.word(node + 112, w(state + 4))
            g.word(node + 120, w(state + 12))
            g.word(node + 124, leaf)
            if running:
                setf(node + 140, 1.0 / periods[name])
            g.word(node + 192, 0x10000000)
            g.word(node + 204, 1)
            g.word(node + 244, info)
            g.word(node + 256, tmp + 0x300)
            clock = (blends[sid(action)] if i else 0.0, blends[sid(action)], 0.0 if i else 1.0)
            setf(node + 208, *clock, *clock)
            g.write(node + 32, ident)
            g.write(node + 64, anchor if i else hero)
            g.write(node + 96, pack(">3I", keys, 0x2346000 + i * 0x400, 2))
        rows[action] = []
        for tick in range(16):
            if stairs:
                if tick:
                    g.ok(f"P9={tmp:016x}")
                    execute(move_code, layer, 0, 0, stop_at=0x2E81C0)
                else:
                    setf(old + 232, STAIR_SECONDS / periods[old_leaf])
                    setf(new + 232, 0.0)
                    for node in active:
                        execute(0x2E27D0, node)
            else:
                retiring = (
                    MOVE_SECONDS + max(0, tick - 1) * 0.016 if running else 1.76 + tick * 0.016
                )
                for node, name in zip(active, (old_leaf, action)):
                    phase = (
                        min(1.0, tick * 0.016 / periods[name])
                        if node == new
                        else retiring % periods[name] / periods[name]
                    )
                    setf(node + 232, phase)
                    execute(0x2E27D0, node)
                    if running and tick and node == old:
                        g.ok(f"P9={tmp:016x}")
                        execute(move_code, node, 0, 0, 0)
                if tick:
                    hold = 0
                    for node in reversed(active):
                        g.ok(f"P9={tmp:016x}")
                        execute(code, node, 0, hold, 0)
                        hold = int(g.cmd("p3"), 16)
                    execute(0x2E5010, layer)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            vals = unpack(">8f", g.read(tmp + 544, 32))
            weight = unpack(">f", g.read(new + 228, 4))[0]
            if running:
                g.write(tmp + 512, pack(">8f", *vals))
                extra = unpack(">3f", g.read(u(old + 100), 12))
                if stairs:
                    extra += unpack(">3f", g.read(old + 232, 12)) + (float(u(head + 4) == old),)
            else:
                extra = (math.dist(initial, vals[:3]),)
            rows[action].append([tick, weight, *vals[:3], *vals[4:], *extra])
    return rows


if __name__ == "__main__":
    if len(sys.argv) != 6 and not (len(sys.argv) == 7 and sys.argv[6] in ("--running", "--stairs")):
        raise SystemExit(__doc__)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        raise SystemExit("qemu-system-ppc64 is required")
    print(json.dumps(run(Path(sys.argv[1]), qemu, probe)))
