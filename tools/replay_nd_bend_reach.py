#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 Chapter 1: test the moving-door reach gate, not a console run.

Given the disc ELF, train-wreck-climb-fg-ingame10.pak, wrk-car-b-door.pak and
anim-train-wreck-climb.pak, exercise unmodified 7FA3C, 71124C, FAED8, F64B4,
3E6754 and 14D574.
These are controlled inputs: the hinge is already posed; the actor and its
registered binding are fixtures. The game scheduler, external physics and
the Cross edge are not being tested. No user content is bundled.

Optional --contact reads a host capture taken with ND_CONTACT_LOCATOR=pos-reach-1
during the first bend and repeats only the stick test with those inputs.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack

from audit_nd_particle_post import PAK
from replay_nd_bar_hand_landing import original_channels
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def stick_fixture(g, u, execute):
    camera, player, arg, at, reply = 0x2230000, 0x2231000, 0x2232000, 0x2232100, 0x2232200
    # Registered camera and player handles for 352B84 and 575744.
    for ref, obj in [(u(u(0xE102F0) - 32740), camera), (u(u(0xE105A8) - 32724), player)]:
        g.write(ref, pack(">2I", obj + 60, 1))
        g.write(obj + 56, pack(">II", 1, obj))
    pad = u(u(0xE0FF74) - 25812)
    g.word(arg, at)

    def test(root, target, forward):
        # The predicate reads only the yaw of the camera forward vector.
        # Preserve +Z for the game camera (film views look down -Z).
        yaw = math.atan2(forward[0], forward[2]) * 0.5
        g.write(camera + 768, pack(">8f", 0, 0, 0, 1, 0, math.sin(yaw), 0, math.cos(yaw)))
        g.write(player + 160, pack(">16f", *root, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1))
        execute(0x29B6C, at, player + 144)
        assert math.dist(root, unpack(">3f", g.read(at, 12))) < 1e-5
        g.write(at, pack(">4f", *target, 1))
        rows = {}
        for key, x in [("D", 1.), ("A", -1.)]:
            g.write(pad + 72, pack(">2f", x, 0.))
            g.word(reply, 11)
            execute(0x14D574, reply, 1, arg)
            # 14D84C writes the splatted dot product at SP+224.
            dot, = unpack(">f", g.read(0x2020000 - 880 + 224, 4))
            dx, dz = target[0] - root[0], target[2] - root[2]
            fx, fz = forward[0], forward[2]
            host = x * (fx * dz - fz * dx) / math.hypot(fx, fz) / math.hypot(dx, dz)
            assert abs(host - dot) < 1e-4 and u(reply) == int(host > .7)
            rows[key] = {"dot": dot, "accept": bool(u(reply))}
        return rows
    return test


def probe(g, u, execute, fg, door, clips, contact):
    stick = stick_fixture(g, u, execute)
    base, dst = 0x2420000, 0x2481000
    point, parent, car = 0x1E440, 0x1D9E0, 0x19320
    assert fg.u32(point + 36) == 0xA82506E5
    assert fg.u32(point + 64) == parent and fg.u32(parent + 64) == car
    assert fg.u32(parent + 36) == 0x36CF173D
    for p in (point, parent, car):
        g.write(base + p, fg.b[p:p + 72])
        g.write(base + p + 40, bytes(8))
        for k in (60, 64):
            g.word(base + p + k, base + fg.u32(p + k) if fg.u32(p + k) else 0)
    # Chapter-local coordinates, no level translation.
    g.write(base + fg.u32(point + 60) + 32, bytes(16))
    execute(0x7FA3C, dst, base + point)
    static = unpack(">3f", g.read(dst, 12))

    handle, obj, col, body, desc, skel, link, hier = range(0x26C0000, 0x26C8000, 0x1000)
    g.write(base + parent + 40, pack(">2I", handle, 1))
    g.word(handle, obj)
    g.word(obj + 56, 1)
    g.word(obj + 44, 1 << 15)
    # Select a retail +C8 slot dispatching to the foreground collection.
    g.word(obj, 0xD61550 - 200)
    assert u(u(u(obj) + 200)) == 0xF64B4
    g.word(obj + 132, col)
    g.word(col, 1)
    g.word(col + 32, 0)
    g.word(col + 36, body)
    g.word(body + 64, col)
    g.write(col + 12, b"\x01")
    g.write(body + 144, pack(">Q", 0x4000))
    g.word(body + 180, desc)
    group, = door.items["COLLISION_DATA_FOREGROUND"]
    assert door.u32(group + 4) == 1
    entry = door.u32(door.u32(group + 8))
    joint = door.u32(entry + 32)
    sk, = door.items["JOINT_HIERARCHY"]
    assert joint == 1 and door.text(door.u32(door.u32(sk + 16) + 8 * joint + 4)) == "hinge"
    g.word(desc + 32, joint)
    g.word(obj + 292, skel)
    g.word(skel + 4, link)
    g.word(link + 24, link + 256)
    g.word(link + 256 + 40, hier)
    jh = door.u32(sk + 8)
    ib = door.u32(jh + 68)
    g.write(hier, door.b[jh:jh + ib + 2 * 48])

    name = "shift-03-drake-rail-idle-1"
    durations, sample, _ = original_channels(g, execute, clips, [name])
    # The idle camera and hero pose, with no accepted reach transition.
    # The supplied hinge transforms at 5.712 and 6.672 s come from
    # shift-03-door using the AP at origin-position-1. They are NOT
    # captured console physics or acted-out frames of a whole game.
    rows = []
    for tick, q, pos in (
        (6, (-.120046265, .70262647, -.6862164, -.14495546), (18.15042, -.691579, 4.2697477)),
        (66, (.11007259, -.68459976, .70921224, .12737802), (18.247326, -.515974, 4.7388945)),
    ):
        g.write(body, pack(">8f", *pos, 1, *q))
        execute(0x7FA3C, dst, base + point)
        moving = unpack(">3f", g.read(dst, 12))
        # Invert apReference, then compose the lens transform.
        phase = tick * .016 / durations[name]
        values = sample(name, 0xEB87513F, phase)
        a, b, c, d, px, py, pz = values[4:11]
        x, y, z, w = 0x2425000, 0x2425200, 0x2425400, 0x2425600
        g.write(x, pack(">8f", 0, 0, 0, 1, -a, -b, -c, d))
        g.write(y, pack(">8f", -px, -py, -pz, 1, 0, 0, 0, 1))
        execute(0x1CF54, z, x, y)
        root = unpack(">3f", g.read(z, 12))
        cam = sample(name, 0x306C3455, phase)
        g.write(x, pack(">8f", *cam[8:11], 1, *cam[4:8]))
        execute(0x1CF54, w, z, x)
        a, b, c, d = unpack(">4f", g.read(w + 16, 16))
        forward = (-2 * (a * c + b * d), 2 * (a * d - b * c), 2 * (a * a + b * b) - 1)
        old = stick(root, static, forward)
        live = stick(root, moving, forward)
        assert old["D"]["accept"] and not old["A"]["accept"]
        assert live["A"]["accept"] and not live["D"]["accept"]
        rows.append(dict(bend_tick=tick, root=root, forward=forward, static=static,
                         bound=moving, static_test=old, bound_test=live))
    if contact:
        x = json.loads(contact.read_text())
        assert x["locator"]["name"] == "pos-reach-1"
        root, target, forward = x["root"], x["locator"]["position"], x["camera_view"][1]
        rows.append(dict(source="CrySirror contact", root=root, target=target,
                         owner=x["locator"]["owner"], forward=forward, test=stick(root, target, forward)))
    return rows


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("elf", "fg", "door", "clips"):
        p.add_argument(name, type=Path)
    p.add_argument("--contact", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 is required")
    checked(args.fg, "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc")
    checked(args.door, "6e6fd23786ded86e0aa886681d6ba639cd3e1d9308333cbd4754d4ebd0713f9a")
    checked(args.clips, "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79")
    print(json.dumps(run(args.elf, args.qemu, lambda g, u, execute: probe(
        g, u, execute, PAK(args.fg), PAK(args.door), PAK(args.clips), args.contact)), indent=2))
