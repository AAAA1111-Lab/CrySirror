#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: SimpleActor primary controller handoff with/without a fade.

Supply EBOOT.elf and anim-train-wreck-climb.pak from the local original.
No game files are bundled. Two entries from the car's 16-entry bank
select the same two-node capacity (160BEC tests 2E82C0 > 1). Actor,
registration, identity locator, initial phase and time step are controlled
inputs, not a live console capture. Run original 162BA8 via the event
handler, advance 2DE550, and stop at the actor's AP write to F4BB4.
The default exercises shift-03 → idle-04. --case idle-shift uses
idle-00 → shift-00 at the observed .072 phase; --case loop-seam
places the same transition one step before wrap. These are supplied
phases, not measured PlayStation timings. This does not run the
scheduler, physics, player or renderer.
"""
import argparse
import json
import shutil
from pathlib import Path
from struct import pack, unpack
from replay_nd_message_button import run
from replay_nd_bar_hand_landing import original_channels
from replay_nd_shimmy_stop import checked
from audit_nd_particle_post import PAK


def probe(g, u, execute, pkg, case="shift-idle"):
    phase = {"shift-idle": 0.8592, "idle-shift": 0.072, "loop-seam": 0.9984}[case]
    read = lambda k: int(g.cmd("p%x" % k), 16)

    def call(pc, *args, stop=0x2000100):
        execute(pc, *args, stop_at=stop)
        return read(3) & 0xFFFFFFFF

    if case == "shift-idle":
        names = ["shift-03-car-b", "idle-04-car-b"]
        symbols = [0xBEE1082E, 0xDB2190E4]
    else:
        names = ["idle-00-car-b", "shift-00-car-b"]
        symbols = [0xE2BD2D17, 0x6F18B01D]
    pages = [pkg.u32(44 + 12 * i) for i in range(pkg.u32(16))]
    items = {
        pkg.text(max(x for x in pages if x <= p) + pkg.u32(p - 28)): p
        for p in pkg.items["ANIM"]
    }
    original_channels(g, execute, pkg, names)
    first = items[names[0]]
    bank = pkg.u32(first + 20)
    hier = pkg.u32(pkg.u32(first + 8) + 4)
    assert (bank, hier) == (0xE432B3AE, 0x0E769314)
    assert sum(pkg.u32(off + 20) == bank for off in items.values()) == 16
    result = {}
    model, ctrl, actor, table, cell, req, _pad, opt, node, fg, output = [
        0x2110000 + 0x2000 * j for j in range(11)
    ]
    g.word(model + 172 + 84, bank)
    g.word(model + 172 + 88, hier)
    # SimpleActor virtual table registered in 0x160688. Use its actual events and update.
    g.word(actor + 292, model)
    g.word(actor, 0xD64D58)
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
        g.word(ctrl + 4, 1)
        g.word(ctrl + 8, model + 172)
        g.word(ctrl + 12, 0x7339D08C)
        list_init(ctrl + 48, [])
        list_init(ctrl + 64, [node, node + 512])
        for n in [node, node + 512]:
            g.word(n + 108, model + 172)
        assert call(0x2D2C38, model, 0x7339D08C) == ctrl
        g.write(actor + 144, bytes(80))
        g.write(output, pack(">8f", 0, 0, 0, 1, 0, 0, 0, 1))
        call(0x29CCC, actor + 144, output, 0)
        call(0x29CCC, output + 192, output, 0)

    def request(j, start, fade):
        # Original request initialized by 7C0FB8, locator via 7C0B58.
        # Option 2 goes at +12; option 4 is NOT the entry weight.
        # +28 is the initial normalized phase.
        g.write(req, bytes(208))
        call(0x7C0FB8, req)
        g.word(req, symbols[j])
        call(0x7C0B58, req, output + 192)
        g.write(req + 12, pack(">f", fade))
        g.write(req + 20, pack(">f", 0.30))
        g.write(req + 28, pack(">f", start))
        event, ptr = opt + 256, opt + 416
        g.write(event, bytes(128))
        g.word(event, 0x09A3F435)
        g.word(event + 32, ptr)
        g.word(ptr, req)
        g.write(event + 36, pack(">H", 1))
        g.ok("Z0,163118,4")
        call(u(u(u(actor) + 0x1C)), actor, event, stop=0x163118)
        g.ok("z0,163118,4")
        selected = call(0x2DD280, ctrl)
        assert selected == node + 512 * j and call(0x2DC308, selected) == 1

    def sample():
        # xyzw translation (ignore w), quaternion. Per-node phases,
        # rate, remaining fade time, duration and current weight. The
        # node itself can contain stale values after it leaves the list.
        g.ok("Z0,f4bb4,4")
        call(u(u(u(actor) + 0x80)), actor, stop=0xF4BB4)
        m = unpack(">8f", g.read(read(4), 32))
        g.ok("z0,f4bb4,4")
        return dict(
            m=m,
            nodes=[hex(u(ctrl + 52)), hex(u(ctrl + 56))],
            params=[
                tuple(
                    round(x, 5) for x in unpack(">6f", g.read(node + 512 * j + 116, 24))
                )
                for j in range(2)
            ],
        )

    for blend in [0, 0.30]:
        reset()
        request(0, phase, 0.0)
        prev = sample()
        request(1, 0.0, blend)
        snaps = [prev, sample()]
        result[str(blend)] = snaps
        if blend:
            # Load a single f1 = 16 ms and branch to 2DE550. The
            # controller's external pose/motion gains are both unity.
            shim = 0x2001040
            g.write(
                shim,
                pack(
                    ">2I", 0xC02B0000, 0x48000000 | ((0x2DE550 - shim - 4) & 0x3FFFFFC)
                ),
            )
            g.write(ctrl + 24, pack(">2f", 1.0, 1.0))
            g.write(shim + 64, pack(">f", 0.016))
            for _ in range(21):
                g.ok(f"Pb={shim+64:016x}")
                call(shim, ctrl, 0, 0)
                snaps.append(sample())
    overlap = result["0.3"]
    if case == "shift-idle":
        assert result["0"][0]["m"][1] - result["0"][1]["m"][1] > 0.63
    else:
        assert pkg.u32(first + 4) & 1
        assert not pkg.u32(items[names[1]] + 4) & 1
        if case == "idle-shift":
            assert result["0"][1]["m"][2] - result["0"][0]["m"][2] > 0.017
        else:
            assert [s["params"][0][0] for s in overlap[1:4]] == [0.9984, 1.0, 0.0016]
    assert overlap[0]["m"][:3] == overlap[1]["m"][:3]
    for tick, frame in enumerate(overlap[1:]):
        x = min(tick * 0.016 / 0.3, 1.0)
        assert abs(frame["params"][1][-1] - x * x * (3 - 2 * x)) < 1e-5
        assert (frame["nodes"][0] == frame["nodes"][1]) == (tick >= 19)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("animation", type=Path, help="anim-train-wreck-climb.pak")
    parser.add_argument(
        "--case", choices=("shift-idle", "idle-shift", "loop-seam"), default="shift-idle"
    )
    args = parser.parse_args()
    checked(
        args.animation,
        "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79",
    )
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    results = run(
        args.elf,
        qemu,
        lambda g, u, execute: probe(g, u, execute, PAK(args.animation), args.case),
    )
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
