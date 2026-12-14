# SPDX-License-Identifier: MPL-2.0
"""Probe BCAS20097 NPC eye registration, live target refresh and head controllers.

Uses the owner's hash-checked retail executable in isolated RAM. Injects two
world-space attachment records, a synthetic actor transform, a clock, the three
input directions and an animation-info destination. No assets, runtime patches,
binary extracts or in-game media are stored. The two controller paths are
exercised separately; no assumption is made about which path a live console
selects while, e.g., interrupting an animation.
"""
from pathlib import Path
import argparse, json, shutil, struct
from replay_nd_message_button import run


def probe(g, u, go):
    actor = 0x2180000
    player = 0x2190000
    handle = 0x21A0000
    eyes = 0x21B0000
    head = 0x21C0000
    ctrl = 0x2260000
    anim = 0x2267000
    info = 0x2269000
    world = 0x226B000
    clock = 0x226C000
    buf = 0x2270000

    def floats(addr, *v):
        g.write(addr, struct.pack(f">{len(v)}f", *v))

    def read(addr, n=1):
        return struct.unpack(f">{n}f", g.read(addr, 4 * n))

    g.word(u(u(0xE106F4) - 32768), world)
    g.word(world + 80, clock)
    floats(clock + 20, 0.016)
    g.word(actor, 0xD677D8)
    g.word(actor + 56, 1)
    g.word(ctrl + 4, actor)
    g.word(actor + 292, anim)
    g.word(anim + 164, info)
    g.word(handle, player)
    g.word(player + 48, handle)
    g.word(player + 56, 7)
    zero = (0, 0, 0, 1)
    floats(actor + 160, *zero, *zero)

    def attach(owner, row, pos, rot):
        g.word(owner + 324, 1)
        g.word(owner + 332, row)
        floats(row, *pos, *rot)
        g.write(row + 36, b"\xff")

    go(u(u(u(actor) + 0x25C)), eyes, actor)
    registered = read(eyes, 8)
    attach(actor, eyes, (0.125, 1.75, 0.25, 1), zero)
    attach(player, head, (2, 3, 4, 1), zero)
    for offset in (5696, 5776):
        g.word(actor + offset, 0xD660B8)
        g.word(actor + offset + 44, 255)

    def step():
        go(0x1A72C4, actor)
        return dict(
            position=read(actor + 5856, 3),
            velocity=read(actor + 5664, 3),
            enabled=[g.read(actor + i, 1)[0] for i in (5748, 5828)],
        )

    rows = [step()]
    go(0x1A2C88, actor, player, 0, 1)
    rows.append(step())
    floats(head, -4, 3, 5, 1)
    rows.append(step())
    go(0x1A2C88, actor, player, 0, 0)
    go(0x1A2BB4, actor, 1)
    rows.append(step())
    g.word(player + 56, 8)
    rows.append(step())
    # ABI-only thunk: load v2, v3 and v4 from input triples, then return.
    for i, ins in enumerate(
        [*(0x7C0000CE | k << 21 | (k + 2) << 11 for k in range(2, 5)), 0x4E800020]
    ):
        g.word(buf + i * 4, ins)
    z = (0.0, 0.0, 1.0)
    x = (1.0, 0.0, 0.0)

    def sample(eye, goal, body, initial=(0.5, 0.5), n=1):
        go(0x21F194, ctrl)
        assert u(ctrl) == 0xD68A18
        floats(info + 140, *initial, 0, 0)
        floats(
            buf + 16,
            *(eye if eye is not None else goal),
            0,
            *(goal if eye is not None else body),
            0,
            *body,
            0,
        )
        for _ in range(n):
            go(buf, ctrl, buf + 16, buf + 32, buf + 48)
            go(0x205B30 if eye is not None else 0x205CC8, ctrl)
        return dict(
            eye=eye,
            target=goal,
            body=body,
            start=initial,
            steps=n,
            phases=read(info + 140, 4),
            velocity=read(ctrl + 32, 2),
        )

    angular = []
    for target, base in [
        (z, z),
        ((1, 0, 1), z),
        ((0, 1, 1), z),
        ((-1, -1, 1), z),
        ((2, 0.1, -1), z),
        ((-2, 0.1, -1), z),
        (x, x),
        (z, x),
        ((0, 0, -1), z),
        ((0, 1, 0), z),
    ]:
        angular.append(sample(None, target, base))
    for eye, goal, base in [
        (z, (1, 0, 1), z),
        ((1, 0, 1), z, z),
        ((1, 0, 1), (-1, 1, 1), z),
        ((1, -0.2, -1), (-1, 0.2, -1), z),
        ((0, 0, 1), (0.001, -0.01, 1), x),
    ]:
        angular.append(sample(eye, goal, base))
        angular.append(sample(eye, goal, base, (0.3, 0.7), 5))
    # Resume exactly after the no-special-controller check in 1A9184.
    # Inject the already computed 0x10000 layer weight f31, body +Z v30,
    # desired diagonal v31, and a neutral cached eye. Stop before epilogue.
    # Registers 14,16,17,18 and the two local overrides are all clear.
    gate = buf + 0x100
    for i, ins in enumerate(
        [
            0x7C0000CE | 30 << 21 | 4 << 11,
            0x7C0000CE | 31 << 21 | 5 << 11,
            0xC0000000 | 31 << 21 | 6 << 16,
            0x4E800020,
        ]
    ):
        g.word(gate + i * 4, ins)
    floats(actor + 5968, *zero)
    floats(0x2020000 + 320, *zero)
    g.word(0x2020000 + 564, 0)
    floats(buf + 16, *z, 0, 1, 0, 1, 0)
    g.ok("Z0,1a9610,4")
    branches = []
    for w, override in [(0.0, False), (0.5, False), (1.0, False), (1.0, True)]:
        go(0x21F194, ctrl)
        floats(info + 140, 0.3, 0.7, 0, 0)
        floats(buf + 48, w)
        go(gate, ctrl, buf + 16, buf + 32, buf + 48)
        for reg, val in [
            (14, 0),
            (16, 0),
            (17, 0),
            (18, int(override)),
            (19, ctrl),
            (21, actor),
            (22, buf + 0x200),
            (30, u(0xE10024)),
        ]:
            g.ok(f"P{reg:x}={val:016x}")
        go(0x1A95C4, stop_at=0x1A9610)
        branches.append(dict(weight=w, override=override, phases=read(info + 140, 4)))
    g.ok("z0,1a9610,4")
    assert (
        branches[0]["phases"] == branches[1]["phases"] == branches[3]["phases"]
        and branches[0]["phases"] != branches[2]["phases"]
    )
    return dict(
        registered=registered,
        branches=branches,
        positions=rows,
        limits=read(ctrl + 12, 3),
        angular=angular,
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
