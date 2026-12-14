#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 offline NPC controller probes. Supply the original EBOOT.elf
and anim-train-wreck-a.pak. No game files are bundled.

Original controller selectors run on controlled spawner fields. The slices
avoid unrelated virtual registration and explicitly supply its inputs.
The placement test registers two original ANIM records (not the whole
archive) and calls 10889C, then 2DE550. It does not run the scheduler,
ragdoll physics, render the game or sample a live console.
"""
import argparse
import json
from pathlib import Path
import shutil
from struct import pack, unpack
from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def soldier_sets(g, u, go):
    # 200A88 writes the native class. 2020C0..202154 select the stack
    # just before registration. Two choices of skill mode; no alternate.
    result = {}
    actor, arch, skill = 0x2200000, 0x220A000, 0x220B000
    g.word(actor + 8468, arch)
    g.word(actor + 8472, skill)
    g.ok("Z0,202154,4")
    for name in ("light", "medium", "armored"):
        g.word(arch + 20, sid(name))
        go(0x200A88, actor)
        for mode in (0, 1):
            g.word(skill + 4, mode)
            g.word(skill + 16, 1)
            g.word(skill + 140, 0)
            for reg in (27, 28):
                g.ok(f"P{reg:x}={actor:016x}")
            g.ok(f"P1e={u(0xe10070):016x}")
            go(0x2020C0, stop_at=0x202154)
            result[f"{name} {mode}"] = [
                f'{int(g.cmd(f"p{r:x}"),16)&0xffffffff:08x}' for r in [4, 5, 6, 31]
            ]
    g.ok("z0,202154,4")
    assert result["light 0"] == ["95febf6d", "4c13b402", "304ae41c", "1047eeca"]
    return result


def soldier_states(g, u, go):
    # Provide the return slots for the two omitted virtual defaults,
    # then pass the resulting selectors to the idle-table lookup.
    result = {}

    def call(pc, stop, arg=0):
        g.ok(f"Z0,{stop:x},4")
        go(pc, arg, stop_at=stop)
        g.ok(f"z0,{stop:x},4")

    def reg(n):
        return int(g.cmd(f"p{n:x}"), 16) & 0xFFFFFFFF

    actor = 0x2200000
    for key in ("ambient", "aware", "combat"):
        for pose, present in [("gunout", True), ("gunout", False)]:
            g.ok(f"P19={actor:016x}")
            g.word(actor + 6072, sid(key))
            g.word(actor + 6076, sid(pose))
            g.word(actor + 6220, actor + 10000 if present else 0)
            call(0x1CFC0C, 0x1CFC48 if present else 0x1CFC90, 4)
            if present:
                call(0x1CFC6C, 0x1CFC90, 3)
            d, w = reg(28), reg(29)
            assert d == ["ambient", "aware", "combat"].index(key) and w == int(present)
            g.ok(f"P1e={u(0xe10044):016x}")
            g.ok(f"P1f={d:016x}")
            call(0x1EDA78, 0x1EDADC, w)
            state = "s_" + key + ("-gunout" if w else "") + "-idle"

            assert reg(3) == sid(state)
            g.word(actor + 6116, 0)
            go(0x1B5EF0, actor, d, w)
            assert u(actor + 6152) == sid(state)
            result[state] = f"{u(actor+6152):08x}"
    return result


def posed(g, u, execute, pkg):
    read = lambda k: int(g.cmd("p%x" % k), 16)

    def call(pc, *args, stop=0x2000100):
        execute(pc, *args, stop_at=stop)
        return read(3) & 0xFFFFFFFF

    names = ["dead-guy-w-gun", "post-cattle-car-guy"]
    symbols = [0x2A7CE590, 0x2C4024C2]
    pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
    items = {
        pkg.text(max(x for x in pages if x <= p) + pkg.u32(p - 28)): p
        for p in pkg.items["ANIM"]
    }
    original_channels(g, execute, pkg, names)
    first = items[names[0]]
    bank = pkg.u32(first + 20)
    hier = pkg.u32(pkg.u32(first + 8) + 4)
    assert (bank, hier) == (0x2628A5DC, 0x6077142A)
    assert sum(pkg.u32(off + 20) == bank for off in items.values()) >= 2
    result = {}
    model, ctrl, actor, table, cell, req, _pad, _opt, node, fg, output = [
        0x2110000 + 0x2000 * j for j in range(11)
    ]
    g.word(model + 172 + 84, bank)
    g.word(model + 172 + 88, hier)
    # The actor provides its registered model at +0x124.
    g.word(actor + 292, model)
    g.word(actor, 0)
    g.word(actor + 344, fg)
    count = u(u(0xE10260) - 32768)
    tbl = u(u(0xE10260) - 32764)
    g.word(count, 1)
    g.word(tbl, bank)
    g.word(tbl + 4, table)

    g.word(table + 16, 2)
    g.word(tbl + 8, len(names))
    for j, name in enumerate(names):
        at = items[name]
        sym = symbols[j]
        assert bank == pkg.u32(at + 20) and hier == pkg.u32(pkg.u32(at + 8) + 4)
        g.word(table + 20 + j * 8, sym)
        g.word(table + 24 + j * 8, cell + 4 * j)
        g.word(cell + 4 * j, 0x2500000 + at - 32)
    assert call(0x2E82C0, bank) > 1
    for j, sym in enumerate(symbols):
        assert call(0x2EAC18, model + 172, sym) == 0x2500000 + items[names[j]] - 32
    g.word(model + 8, ctrl)
    g.word(model + 152, 1)

    def list_init(start, parts):
        order = [start, *parts]
        for i, t in enumerate(order):
            g.word(t + 4, order[(i + 1) % len(order)])
            g.word(t + 8, order[i - 1])

    def reset():
        g.write(ctrl, bytes(256))
        g.write(fg, bytes(128))
        g.write(node, bytes(2048))
        g.write(ctrl + 48, b"\x01")
        # Native attach path: controller vtable +0xC -> 2DD734.
        g.word(ctrl, 0xD6A2F8)
        g.word(ctrl + 4, 1)
        g.word(ctrl + 8, model + 172)
        g.word(ctrl + 12, 0x711D8D5B)
        list_init(ctrl + 48, [])
        list_init(ctrl + 64, [node, node + 512])
        for n in [node, node + 512]:
            g.word(n + 108, model + 172)
        assert call(0x2D2C38, model, 0x711D8D5B) == ctrl
        g.write(actor + 144, bytes(80))
        g.write(output, pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1))
        call(0x29CCC, actor + 144, output, 0)
        call(0x29CCC, output + 192, output, 0)

    for j in [1, 0]:
        for flag in [1, 0]:
            reset()
            g.word(req + 1112, symbols[j])
            g.write(req + 1116, bytes([flag]))
            ok = call(0x10889C, actor, req)
            n = call(0x2DD280, ctrl)
            assert ok == 1 and n and g.read(actor + 485, 1) == bytes([flag])
            assert (u(n + 96) >> 30) & 1 == flag
            # Load f1 and branch directly to the actual controller update.
            shim = 0x2001040
            g.write(
                shim,
                pack(
                    ">2I", 0xC02B0000, 0x48000000 | ((0x2DE550 - shim - 4) & 0x3FFFFFC)
                ),
            )
            g.write(shim + 64, pack(">f", 0.2))
            phases = []
            for tick in range(22):
                if tick in (0, 1, 19, 20, 21):
                    phases.append(round(unpack(">f", g.read(n + 116, 4))[0], 4))
                if tick < 21:
                    g.ok(f"Pb={shim+64:016x}")
                    call(shim, ctrl, 0, 0)
            result[f"{names[j]} flag={flag}"] = phases
            expected = [0.0, 0.05, 0.95] + ([0.0, 0.05] if flag else [1.0, 1.0])
            assert phases == (expected if j == 1 else [0.0] * 5)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("animation", type=Path, help="anim-train-wreck-a.pak")
    args = parser.parse_args()
    checked(
        args.animation,
        "57c3e4646aeee3bfd3982b8ea7c78c57ccf393f9596bf8869978c5f384464bf7",
    )
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    result = {
        "sets": run(args.elf, qemu, soldier_sets),
        "states": run(args.elf, qemu, soldier_states),
        "pose_phases_t_0_0.2_3.8_4.0_4.2": run(
            args.elf, qemu, lambda g, u, go: posed(g, u, go, PAK(args.animation))
        ),
    }
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
