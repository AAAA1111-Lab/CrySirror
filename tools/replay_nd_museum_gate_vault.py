#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolate BCAS20097 6F0D70's normal static vault at the first Museum gate.

Supply the owner's EBOOT.elf and museum-courtyard-1-ingame10.pak. The
ten nearby edges come from Continue T6123. We supply a minimal actor with
a false veto, filter settings, no dynamic props and the three sweep replies
measured on the static level (HavokWwsSpherecast, #14935 PAT 1). This is
an offline, isolated guest request, not a frame from an original console.
"""
from pathlib import Path
from struct import pack, unpack
import argparse, math, json, shutil

from audit_nd_particle_post import PAK
from replay_nd_message_button import run


def probe(g, u, execute, pak):
    foot = (-116.53571, 12.5, 47.38348)
    aim = (-0.9037307, 0.0, -0.42810148)
    edges = (459, 460, 461, 462, 842, 843, 844, 1045, 1500, 1501)
    (h,) = pak.items["FEATURE_DB_2"]
    off, count = pak.u32(h), pak.u32(h + 4)
    assert (h, count, off + 462 * 64) == (0x97270, 1962, 0x1CAD0)
    s, raw, r, arr = 0x2300000, 0x2800000, 0x2320000, 0x2330000
    for j in range(0, count, 16):
        g.write(raw + 64 * j, pak.b[off + 64 * j : off + 64 * min(j + 16, count)])
    raw_flag = raw + 462 * 64 + 60
    assert g.read(raw_flag, 2) == bytes.fromhex("8016")
    g.write(arr, pack(">3I", len(edges), len(edges), r))
    g.write(s + 512, pack(">4f", *foot, 1.0))
    # Load root in v2 and tail call the original query-point provider.
    g.write(s + 528, pack(">II", 0x7C4020CE, 0x48000000 | ((0x4F6924 - s - 532) & 0x3FFFFFC)))
    for j, i in enumerate(edges):
        g.write(r + 24 * j, pack(">3I3f", raw + 64 * i, 0, 0, 0.0, 0.0, 0.0))
        execute(s + 528, r + 24 * j, s + 512)

    def reg(i):
        return int(g.cmd(f"p{i:x}"), 16)

    def xyz(v):
        return unpack(">3f", g.read(v, 12))

    ctl, actor, ptr, matrix = 0x2400000, 0x2410000, 0x2420000, 0x2430000
    g.word(ctl + 172, actor)
    g.write(actor + 160, pack(">4f", *foot, 1.0))
    g.word(ptr, arr)
    for j in [4, 16, 32]:
        g.word(ptr + j, ptr + 4096)
    desc = ptr + 128
    for table in (0xE17D38 - 30608, 0xE105A8):
        glob = u(u(table) - 32724)
        g.word(glob, ptr + 64)
        g.word(glob + 4, 42)
    g.word(ptr + 64, actor)
    g.word(actor + 56, 42)
    g.word(actor + 6408, ptr + 2000)
    g.word(ptr + 2000, ptr + 2300)
    g.word(ptr + 2300 + 92, ptr + 2560)
    g.word(ptr + 2560, ptr + 2576)
    g.write(ptr + 2576, bytes.fromhex("386000004e800020"))
    for func in [0x3F8808, 0x3FB58C]:
        g.word(func, 0x4E800020)
    # Supply v2, v3, f1 to 6F0D70 and pass sweep fractions back via f1.
    g.write(
        s + 256,
        pack(
            ">4I",
            0x7C4028CE,
            0x7C6030CE,
            0xC0270000,
            0x48000000 | ((0x6F0D70 - s - 268) & 0x3FFFFFC),
        ),
    )
    g.write(s + 152, bytes.fromhex("c02300004e800020"))
    settings = u(u(0xE106E8) - 32472)
    assert settings == 0xF503FC
    rows = []
    for mode, stick, expected in (
        ("observed", aim, 2),
        ("inside", (-0.965925826, 0.0, -0.258819045), 2),
        ("outside", (-0.8660254038, 0.0, -0.5), 2),
        ("forced", aim, 1),
        ("disabled-force", aim, 2),
        ("local", aim, 1),
        ("threshold", aim, 2),
        ("bit5", aim, 1),
    ):
        for addr in (0x6C8168, 0x6CEB5C, 0x700BC8):
            execute(addr, 1, 65535)
        g.write(settings + 36, pack(">f", {"threshold": 10.0, "local": 10.125}.get(mode, 0.0)))
        g.write(settings + 173, bytes([mode == "disabled-force"]))
        g.write(settings + 313, bytes([mode in ("forced", "disabled-force")]))
        g.write(raw_flag, pack(">H", 0x8036 if mode == "bit5" else 0x8016))
        yaw = math.atan2(stick[0], stick[2])
        g.write(actor + 144, pack(">4f", 0.0, math.sin(yaw / 2), 0.0, math.cos(yaw / 2)))
        g.write(matrix, pack(">4f4ff", *foot, 1.0, *stick, 0.0, 1.0))
        g.write(desc, pack(">3IfII", 0xD82FB8, 0, 0, 1.0, ctl, 0))
        casts = []
        g.ok("Z0,6c5258,4")
        execute(
            s + 256, desc, actor, matrix + 16, matrix + 16, matrix + 32, 0, ptr, 0, stop_at=0x6C5258
        )
        for lr, mask, t in [
            (0x702C98, 474, -1.0),
            (0x702D00, 474, -1.0),
            (0x702D88, 282, 0.486711979),
        ]:
            assert reg(64) == 0x6C5258 and reg(67) == lr and u(reg(7)) == mask
            origin, delta, hit = xyz(reg(3)), xyz(reg(4)), reg(6)
            casts.append(dict(call=hex(lr), origin=origin, delta=delta, mask=mask, t=t))
            if hit:
                g.write(hit, pack(">4f", 0.0, float(t >= 0.0), 0.0, 0.0))
                g.word(hit + 32, int(t >= 0.0))
                g.word(hit + 44, 0)
            g.write(s + 128, pack(">f", t))
            g.ok(f"P3={s+128:016x}")
            g.ok(f"P40={s+152:016x}")
            g.ok(f"P43={lr:016x}")
            g.cmd("c")
        g.ok("z0,6c5258,4")
        assert reg(64) == 0x2000100
        winner = u(desc + 20)
        assert winner == 0xF75750 and u(winner) == 0xD836F8
        assert u(winner + 160) == expected
        aps = []
        for base in (48, 192):
            execute(0x29B6C, s + 0x1780, winner + base)
            aps.append(xyz(s + 0x1780))
        normal = mode == "inside"
        assert (
            math.dist(
                aps[0],
                (-117.41924, 13.506984, 47.38348) if normal else (-117.45049, 13.506984, 46.956913),
            )
            < 2e-5
        )
        assert math.dist(aps[1], (-117.752754, 13.506984, 47.38348 if normal else 46.815964)) < 2e-5
        assert (
            math.dist(
                casts[-1]["delta"], (-1.0, -7.0, 0.0) if normal else (-0.9063078, -7.0, -0.4226183)
            )
            < 1e-5
        )
        rows.append(
            dict(
                mode=mode, stick=stick, casts=casts, entry=aps[0], exit=aps[1], dest=u(winner + 160)
            )
        )
    return rows


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("pak", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    a = p.parse_args()
    pak = PAK(a.pak)
    print(json.dumps(run(a.elf, a.qemu, lambda g, u, e: probe(g, u, e, pak)), indent=2))
