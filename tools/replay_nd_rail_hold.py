#!/usr/bin/env python3
"""BCAS20097 rail/ledge side selector, animation record, lens and pivot.

Use local EBOOT.elf, anim-player.bin and camera.bin. This probes original
instruction windows in offline PPU RAM, not gameplay. It supplies the live
rail classification, ledge clearance, chest transform, camera and sweep hit.
See replay_nd_overhead_request.py for a separate query of the rail class.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack_from

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run


def symbol(data, key, kind):
    def word(at):
        return unpack_from(">I", data, at)[0]
    assert data[:4] == b"DC00"
    root = word(16)
    for i in range(word(root + 4)):
        if word(root + 8 * i + 8) == key:
            at = word(root + 8 * i + 12)
            assert word(at - 4) == kind
            return at
    raise ValueError(f"Missing {key:08x}")


def fixture(g, u, execute, anim, camera):
    def reg(index):
        return int(g.cmd(f"p{index:x}"), 16) & 0xffffffff

    def put(index, value):
        g.ok(f"P{index:x}={value:016x}")

    def resume(pc, stop):
        put(64, pc)
        g.cmd("c")
        assert reg(64) == stop

    def floats(*values):
        return pack(f">{len(values)}f", *values)

    def read3(addr):
        return unpack_from(">3f", g.read(addr, 12))

    def close(actual, expected):
        assert math.dist(actual, expected) < 2e-5, (actual, expected)

    def code(at, target, load):
        g.word(at, load)
        g.word(at + 4, 0x48000000 | ((target - at - 4) & 0x3fffffc))

    for stop in (0x5A1CF0, 0x5A1DD4, 0x5A33D4, 0x660888, 0x660C78,
                 0x660E90, 0x65FCE8, 0x65FD48, 0x65FDCC):
        g.ok(f"Z0,{stop:x},4")

    actor, ctl, state, walk = 0x2410000, 0x2420000, 0x2430000, 0x2440000
    assert u(u(0xD74AD8 + 88)) == 0x5ADB6C
    g.word(actor + 6656, ctl)
    g.word(ctl, 0xD74AD8)
    g.word(walk + 1296 + 12, 0)  # not a balance locomotion row
    decisions = []
    for kind in (2, 4, 5):
        for hang in (0, 1):
            g.word(ctl + 520, kind)
            g.write(state + 256, bytes([hang]))
            put(25, actor)
            put(26, state)
            put(21, walk)
            execute(0x5A1CAC, stop_at=0x5A1CF0)
            override = reg(27) & 255
            assert override == int(hang and kind in (4, 5))
            for clear in (0, 1):
                dst = 0x5A33D4 if clear and not override else 0x5A1DD4
                execute(0x5A1DBC, clear, stop_at=dst)
                decisions.append([kind, hang, clear, hex(dst)])

    ap, hero, action, ref, tmp = (0x2480000, 0x2490000, 0x24A0000, 0x24B0000, 0x24C0000)
    cam, ctrl, record = 0x2450000, 0x2460000, 0x2470000
    obj = u(u(0xE102F0) - 8185 * 4)
    g.word(obj, cam + 64)
    g.word(obj + 4, 173)
    g.word(cam + 64, cam)
    g.word(cam + 56, 173)
    grip = u(u(0xE17D38 - 30592) - 32768)
    view = u(u(0xE0FF58) - 32768)
    base = u(u(0xE10658) - 32768)
    assert base == u(u(0xE17D38 - 30432) - 32768)
    symbols = []
    pivots = 0
    for hang in (0, 1):
        g.write(base + 256, bytes([hang, 0, 0, 0]))
        put(25, base)
        execute(0x660864, stop_at=0x660888)
        key = reg(3)
        assert key == (0x1DC965FD if hang else 0x9F13F8BD)
        row = symbol(anim, key, 0x01EB57C6)
        g.write(record, anim[row:row + 64])
        g.word(ctrl + 208, record)
        names = "hang-aim" if hang else "edge-aim"
        assert u(record + 40) == sid("ledge-grab")
        for yaw in (-0.25, 0., 0.25):
            g.write(cam + 784, floats(0., math.sin(yaw / 2), 0., math.cos(yaw / 2)))
            execute(0x660C04, ctrl, record, stop_at=0x660C78)
            g.write(0x2020000 + 208, floats(0., 0., 0., 1.))
            execute(0x660D50, stop_at=0x660E90)
            assert u(ctrl + 176) == reg(28) == sid(names if yaw < 0 else names + "-m")

        execute(u(u(0xD7ECC8 + 0x30)))
        mode = reg(3)
        assert mode == 8 + hang
        execute(0x36DE78, mode, 0, 0, 0, 0, 0, 0, 0)
        assert reg(3) == (0x06DE4014 if hang else 0x71E276F5)
        row2 = symbol(camera, reg(3), 0xD0759C7B)
        close(unpack_from(">3f", camera, row2), (0., -0.53 if hang else -1.75, 0.))
        symbols.append([mode, hex(row), hex(row2)])

        # AP +Z, stationary chest. Supply virtual held-side result in r3,
        # initialize f31 as at 65FAA4, then supply cast t=0 or t=.63.
        root, point = (4., 11., 17.), ap + 256
        g.word(action + 4, hero)
        g.write(point, floats(*root, 1., 0., 0., 0., 1.))
        execute(0x29CCC, grip, point, 0)
        g.write(hero + 640, floats(*root, 1., 0., 0., 0., 1., 0., 0., 0., 1.))
        g.word(hero + 688, ref)
        g.word(hero + 692, 173)
        g.word(ref, tmp + 256)
        g.word(tmp + 312, 173)
        for primary in (0, 1):
            for dot in (-0.2, 0., 1.):
                x = math.sqrt(1 - dot * dot)
                g.write(view + 368, floats(x, 0., dot, 0.))
                g.write(view + 336, floats(dot, 0., -x, 0.))
                g.write(view + 352, floats(0., 1., 0., 0.))
                shift = 0.63 if primary ^ (dot > (0. if hang else -0.34)) else -0.63
                for hit in (False, True):
                    g.write(0x2020000 + 176, floats(*root, 1.))
                    execute(0x2932C, ap, grip)
                    for n, value in [(23, ap), (24, ap), (26, 1), (27, action),
                                     (28, action), (30, u(0xE10658)), (29, ap)]:
                        put(n, value)
                    code(tmp, 0x65FB14, 0xC3FE80D8)
                    execute(tmp, primary, stop_at=0x65FCE8)
                    resume(0x65FCF0, 0x65FD48)
                    close(read3(reg(3)), root)
                    close(read3(reg(4)), (1.5 * shift * dot, 0., -1.5 * shift * x))
                    code(tmp, 0x65FD50, 0xC03E81D0 if hit else 0xC03E80D8)
                    resume(tmp, 0x65FDCC)
                    execute(0x29B6C, point, ap)
                    dx = shift if not hit else (0.63 * shift if hang else 0.)
                    close(read3(point), (4 + dx * dot, 9.5 if hit and not hang else 9.7, 17 - dx * x))
                    pivots += 1
    return dict(decisions=decisions, lens_and_pose_rows=symbols, pivots=pivots)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("animation", type=Path)
    p.add_argument("camera", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 required")
    print(json.dumps(run(args.elf, args.qemu, lambda *env: fixture(
        *env, args.animation.read_bytes(), args.camera.read_bytes())), indent=2))
