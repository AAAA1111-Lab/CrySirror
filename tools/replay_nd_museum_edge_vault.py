#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolate BCAS20097 handhold Cross → group 4 → level vault or reverse catch.

Pass a local EBOOT.elf and museum-courtyard-N-ingame10.pak (N = 1 or 2). No game
code or art is written out. In isolated guest RAM we supply a steady hand
AP, the 17 nearby courtyard 1 candidates and three controlled sweep results
(previously checked with the local HavokWwsSpherecast job on the static
geometry); for courtyard 2 supply only the measured #2523/#2528 pair
and local static sphere hits (see installed_museum_edge_vault_window).
For --roof-balcony (courtyard 2), supply #298..301 and the three
installed static queries of installed_museum_edge_vault_roof. For
--stand-control (courtyard 1) only toggle #1635's +2 flag on in the
scratch copy. These validate choices among supplied candidates only. Other skills and dynamic props
are not simulated.
59F398 produces the request, then we supply the 5A2848 handler context
(no higher jump/transfer, no ordinary mantle or unrelated events). Stop
before dispatch at 700EC0, then supply its active state for the 703670
entry update. Not an end-to-end PS3 input trace.
"""
from pathlib import Path
from struct import pack, unpack
import argparse, math, json, shutil
from audit_nd_particle_post import PAK
from replay_nd_message_button import run


def probe(g, u, execute, pak, *, roof=False, stand=False):
    aim = (-1.0, 0.0, 0.0)
    (h,) = pak.items["FEATURE_DB_2"]
    off = pak.u32(h)
    count = pak.u32(h + 4)
    window = h == 0xB3368 and not roof
    source = 2523 if window else 1635
    if roof:
        source = 300
        aim = (0., 0., 1.)
        assert (h, count, off + source * 64, off + 298 * 64) == (
            0xB3368, 2547, 0x1B9F0, 0x1B970
        )
        foot = (-157.87367, 24.08185, 78.50121)
    elif window:
        assert (count, off + source * 64, off + 2528 * 64) == (2547, 0x3E5B0, 0x3E6F0)
        foot = (-195.80583, 13.52074, 48.24877)
    else:
        assert (h, count, off + source * 64) == (0x97270, 1962, 0x2F010)
        foot = (-94.91819, 12.069943, 40.057453)
    edges = (2523, 2528) if window else (
        888,
        889,
        923,
        924,
        925,
        926,
        927,
        928,
        1631,
        1632,
        1633,
        1634,
        1635,
        1636,
        1637,
        1638,
        1666,
    )

    if roof:
        edges = (298, 299, 300, 301)

    def reg(i):
        return int(g.cmd(f"p{i:x}"), 16)

    def a(v):
        return unpack(">4f", g.read(v, 16))

    s, raw, r, arr = range(0x2300000, 0x2340000, 65536)
    raw = 0x2800000
    for j in range(0, count, 16):
        g.write(raw + 64 * j, pak.b[off + 64 * j : off + 64 * min(j + 16, count)])
    flags = raw + source * 64 + 60
    if stand:
        assert not window and not roof and g.read(flags, 2) == bytes.fromhex("8014")
        g.write(flags, bytes.fromhex("8016"))
    if roof:
        assert g.read(flags, 2) == bytes.fromhex("8016")
    g.write(arr, pack(">3I", len(edges), len(edges), r))

    def select():
        ctl, actor, ptr = 0x2400000, 0x2410000, 0x2420000
        g.word(ctl + 172, actor)
        yaw = math.atan2(aim[0], aim[2])
        g.write(
            actor + 144, pack(">4f", 0.0, math.sin(yaw / 2), 0.0, math.cos(yaw / 2))
        )
        g.write(actor + 160, pack(">4f", *foot, 1.0))
        g.word(ptr, arr)
        for j in [4, 16, 32]:
            g.word(ptr + j, ptr + 4096)
        desc = ptr + 128
        g.write(desc, pack(">3IfII", 0xD82FB8, 4, 0, 1.0, ctl, 0))
        G = u(u(0xE17D38 - 30608) - 32724)
        g.word(G, ptr + 64)
        g.word(G + 4, 42)
        g.word(ptr + 64, actor)
        g.word(actor + 56, 42)
        G = u(u(0xE105A8) - 32724)
        g.word(G, ptr + 64)
        g.word(G + 4, 42)
        g.word(actor + 6408, ptr + 2000)
        g.word(ptr + 2000, ptr + 2300)
        g.word(ptr + 2300 + 92, ptr + 2560)
        g.word(ptr + 2560, ptr + 2576)
        g.write(ptr + 2576, bytes.fromhex("386000004e800020"))
        g.write(0xF5052E, bytes([collapse]))
        g.word(ctl, 0xD82EE8)
        g.word(actor + 6432, ctl)
        g.write(actor + 7844, pack(">3f", *aim))
        g.write(actor + 7816, pack(">f", 1.0))
        for z in (6392, 6404):
            g.word(actor + z, ptr + 2000)
        for z in (0x40, 0x2C, 0x30):
            g.word(ptr + 2300 + z, ptr + 2560)
        for z in (0x3ADE0, 0x17C9F8, 0x96038):
            g.write(z, bytes.fromhex("386000004e800020"))
        g.word(0xE60200 + 0x928, buttons)
        g.write(0xF504FC, bytes([released]))
        hand, out = ptr + 0x4000, ptr + 0x5000
        g.word(hand + 4, actor)
        g.write(out, bytes(256))
        g.word(0x2020000 + 116, out + 48)
        g.word(ctl + 184, 0)

        def setreg(j, v):
            g.ok(f"P{j:x}={v:016x}")

        if second:
            g.word(0xD7410, 0x4E800020)
            g.write(0x576AE0, bytes.fromhex("386000004e800020"))
            g.word(0x2020000 + 4580, 0)
            g.word(0x2020000 + 4548, 0)
            g.write(0x2020000 + 4584, pack(">Q", actor + 7844))
            g.write(0x2020000 + 180, saved)
            for j, v in [
                (17, arr),
                (19, hand),
                (24, 0xF406E8),
                (25, actor),
                (30, u(0xE105B8)),
            ]:
                setreg(j, v)
            call = (0x5A2848,)
        else:
            call = (0x59F398, hand, arr, 0, out, out + 4, out + 8, out + 12, out + 16)
        try:
            execute(*call, stop_at=0x6C5A10)
        except RuntimeError:
            if reg(64) not in (0x700EC0, 0x5A1610, 0x2000100):
                raise
        while reg(64) in (0x6C5A10, 0x6C5258):
            if reg(64) == 0x6C5258:
                # 701C4C -> 4F6BD8 -> 4F69D8 uses a separate clearance ray.
                origin, delta = a(reg(3))[:3], a(reg(4))[:3]
                assert window and reg(67) == 0x4F6AC8
                assert math.dist(origin, (-197.16745, 15.017406, 48.24877)) < 2e-5
                assert math.dist(delta, (-2.68, -10., 0.)) < 1e-5
                assert abs(a(u(0xE17D38 - 30728) - 32640)[0] - 0.15) < 1e-6
                clearance.append(dict(start=origin, delta=delta, radius=0.15, frac=0.5867209))
                g.ok(f"P40={0x2341100:016x}")
                g.cmd("c")
                continue
            w, ct, mask, lr = reg(3), reg(5), u(reg(4)), reg(67)
            assert (ct, mask, lr) == (3, 474, 0x701AA0)
            for j, (start, move, radius, frac) in enumerate(
                [
                    ((-196.05583, 15.25074, 48.24877), (-1.311615, 0.216666, 0.), 0.2, -1.),
                    ((-196.86745, 15.617406, 48.24877), (0.561615, 0., 0.), 0.2, -1.),
                    ((-197.26745, 15.517406, 48.24877), (0., -7., 0.), 0.1, 0.916769),
                ] if window else [
                    ((-157.87367,25.811905,78.75121), (0.,0.1500034,0.9223099), 0.2, -1.),
                    ((-157.87367,26.111908,79.17352), (0.,0.,-0.1723099), 0.2, -1.),
                    ((-157.87367,26.011908,79.57352), (0.,-7.,0.), 0.1, 0.20169042),
                ] if roof else [
                    ((-95.16819, 13.8, 40.057453), (-1.0, 0.15, 0.0), 0.2, -1.0),
                    ((-95.66819, 14.1, 40.057453), (0.25, 0.0, 0.0), 0.2, -1.0),
                    ((-96.06819, 14.0, 40.057453), (0.0, -7.0, 0.0), 0.1, 0.2),
                ]
            ):
                b = w + 144 * j
                origin = a(b)[:3]
                delta = a(b + 16)[:3]
                assert (
                    math.dist(origin, start) < 2e-5
                    and math.dist(delta, move) < 2e-5
                    and abs(a(b + 32)[0] - radius) < 1e-5
                )
                casts.append(dict(start=origin, delta=delta, radius=radius, frac=frac))
                if frac >= 0:
                    g.write(
                        b + 36,
                        pack(
                            ">3ff3fI",
                            0.0,
                            1.0,
                            0.0,
                            frac,
                            *(c + frac * v for c, v in zip(origin, delta)),
                            0,
                        ),
                    )
                    g.word(b + 68, 1)
                g.write(b + 132, pack(">f", frac))
            g.ok(f"P40={lr:016x}")
            g.cmd("c")
        if second:
            assert reg(64) in (0x700EC0, 0x5A1610)
            return reg(3) if reg(64) == 0x700EC0 else 0
        assert reg(64) == 0x2000100
        return u(ctl + 184) or (u(0x2020000 - 608 - 208 + 124) if buttons else 0)

    if window:
        # Return the matched static collision result in f1 without a world.
        g.write(0x2341100, pack(">3I", 0x3D200234, 0xC0291080, 0x4E800020))
        g.write(0x2341080, pack(">f", 0.5867209))
        g.ok("Z0,6c5258,4")
    for trap in (0x6C5A10, 0x2E4B5C, 0x700EC0, 0x5A1610):
        g.ok(f"Z0,{trap:x},4")
    for func in [0x3F8808, 0x3FB58C]:
        g.word(func, 0x4E800020)
    for j, i in enumerate(edges):
        g.write(r + 24 * j, pack(">3I3f", raw + 64 * i, 0, 0, 0.0, 0.0, 0.0))
        g.write(s + 512, pack(">4f", *foot, 1.0))
        g.write(
            s + 528,
            pack(">II", 0x7C4020CE, 0x48000000 | ((0x4F6924 - s - 532) & 0x3FFFFFC)),
        )
        execute(s + 528, r + 24 * j, s + 512)
    for addr in (0x6C8168, 0x6CEB5C, 0x700BC8):
        execute(addr, 1, 65535)
    assert u(0xF75870) == 0xD83798 and u(0xF75990) == 0xD83848
    grip = (-196.30583, 14.95074, 48.24877) if window else (-95.41819, 13.5, 40.057453)
    ap = pack(">8f", *grip, 0.0, 0.0, -(2**-0.5), 0.0, 2**-0.5)
    if roof:
        grip = (-157.87367, 25.511906, 79.00121)
        ap = pack(">8f", *grip, 0., 0., 0., 0., 1.)
    g.write(0xF40700, bytes(16) + ap + pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1))
    g.write(0xF406E8, pack(">III", raw + source * 64, 0, 0))
    rows = []
    for buttons, released, collapse, expect in [
        (0, 0, 0, 0),
        (32, 0, 0, 0xF75990),
        (32, 1, 0, 0 if window else 0xF75870),
        (32, 0, 1, 0),
    ]:
        second = False
        casts, clearance = [], []
        ok = select()
        saved = g.read(0x2425000 + 12, 1) + g.read(0x2425000 + 8, 1)
        assert ok == expect, (buttons, released, collapse, ok)
        if buttons:
            second = True
            again = select()
            assert again == ok, (again, ok)

        def world_ap(addr):
            execute(0x29B6C, s + 0x400, addr)
            return [a(s + 0x400 + j) for j in (0, 16)]

        obj = ok
        out = dict(
            ok=hex(ok), btn=buttons, hanging=released, collapse=collapse, casts=casts
        )
        if ok:
            assert len(casts) == 6 and u(obj + 160) == int(window)
            if window:
                assert len(clearance) == 2 and u(obj + 164) == raw + 2528 * 64
                out.update(receiver=2528, clearance=clearance, finish=1)
            out["entry"] = world_ap(obj + 48)
            out["exit"] = world_ap(obj + 192)
            g.write(0x6EFD38, bytes.fromhex("3c608d956063336f4e800020"))
            g.word(0xF3704, 0x4E800020)
            g.word(0x2D2CB0, 0x4E800020)
            execute(0x703670, obj, 0x2400000, stop_at=0x2E4B5C)
            g.write(s + 0x600, g.read(reg(4), 80))
            out["update"] = world_ap(s + 0x600)
            # 703670 rebinds the entry to face inward before motion.
            near = (-196.30583, 15.017406, 48.24877) if window else grip
            far = (-196.86745, 15.017406, 48.24877) if window else (-95.66819, 13.5, 40.057453)
            if roof:
                far = (-157.87367, 25.511908, 79.17352)
            for key, point, sign in (
                ("entry", near, 1), ("update", near, -1),
                ("exit", far, 1 if window else -1),
            ):
                pos, rot = out[key]
                assert math.dist(pos[:3], point) < 2e-5
                expected = (0, sign * 2**-0.5, 0, 2**-0.5)
                if roof:
                    expected = (0, 1, 0, 0) if key == "entry" else (0, 0, 0, 1)
                assert math.dist(rot, expected) < 1e-5
            g.ok("z0,2e4b5c,4")
            g.ok("Z0,2e4b5c,4")

        rows.append(out)
    return rows


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("pak", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--roof-balcony", action="store_true", help="Courtyard 2: rescue to balcony")
    mode.add_argument("--stand-control", action="store_true", help="Courtyard 1: scratch grip with stand bit")
    a = p.parse_args()
    pak = PAK(a.pak)
    def check(g, u, e):
        return probe(g, u, e, pak, roof=a.roof_balcony, stand=a.stand_control)

    print(json.dumps(run(a.elf, a.qemu, check), indent=2))
