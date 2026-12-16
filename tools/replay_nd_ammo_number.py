#!/usr/bin/env python3
"""BCAS20097 ordinary ammo number: actual PPU formatter and glyph command.
Supply the installed retail ELF, extracted DC modules, and retail main.fnt.
Only the named functions run; no task loop, textures/RSX calls, or gameplay.
"""
import argparse
import hashlib
import json
import shutil
from pathlib import Path
from struct import pack, unpack, unpack_from
from replay_nd_message_button import run


def probe(g, u, ex, b, font, weapons, settings):
    h, panel, stage, record, shim, temp = (
        0x2400000,
        0x2410000,
        0x2420000,
        0x2430000,
        0x2009000,
        0x2450000,
    )
    base = 0x2700000
    word = lambda pos: unpack_from(">I", b, pos)[0]

    def ret(at, x):
        g.write(at, pack(">3I", 0x3C600000 | (x >> 16), 0x60630000 | (x & 65535), 0x4E800020))

    def r(n):
        return int(g.cmd(f"p{n:x}"), 16) & 0xFFFFFFFF

    raw = bytearray(b)
    end = word(8)
    for i in range(word(end)):
        src = word(end + 4 + i * 4)
        dst = word(src)
        if dst and dst < len(b):
            raw[src : src + 4] = pack(">I", base + dst)
    g.write(base, raw)
    ex(0x8B83F8)
    assert unpack(">4f", g.read(0x1024910, 16)) == (1.0, 0.0, 0.0, 1.0)
    root = base + 0x83C
    hud = u(u(0xE10A28) - 32564)
    g.word(hud + 300, 0)
    g.word(hud + 304, 0)
    g.word(u(u(0xE10A28) - 32768), h)
    g.word(h + 56, stage)
    g.word(h + 60, record)
    g.word(stage + 40, 0)
    ret(0x1581BC, root)
    g.word(u(root + 68), 0)
    for pc in (0x8A2CE8, 0x8B1FB0, 0x8B2B78, 0x8B3048):
        g.word(pc, 0x4E800020)
    ret(0x8A4C28, temp)
    # Stub the PS3 locale decoder only for this ASCII integer format.
    # The actual stock %3d parser, padding/number writer and UTF16
    # conversion still run.
    g.write(
        0xAD3984,
        pack(
            ">8I",
            0x88040000,
            0xB0030000,
            0x2C000000,
            0x4182000C,
            0x38600001,
            0x4E800020,
            0x38600000,
            0x4E800020,
        ),
    )

    # Measure four real float arguments without relying on GDB FP regs.
    # Keep the text wrapper's original formatter and UTF-16 conversion.
    ins = (0xD0230000, 0xD0430004, 0xD0630008, 0xD083000C, 0x4E800020)
    # Reconstruct the native records produced by 7326C8 from main.fnt,
    # whose selection is captured in the retail startup TOC entry.
    assert g.read(u(u(0xE0FDAC) - 31184), 9) == b"main.fnt\0"
    attrs = []
    for line in font.splitlines():
        if not line.startswith("char "):
            continue
        f = {k: int(v) for k, v in (x.split("=") for x in line.split()[1:])}
        if f["id"] not in map(ord, " 0123456789"):
            continue
        chans = [0] * 4
        chans[{4: 0, 2: 1, 1: 2, 8: 3}[f["chnl"]]] = 255
        attrs.append(
            pack(
                ">5HhhHH4B",
                f["id"],
                f["x"],
                f["y"],
                f["width"],
                f["height"],
                f["xoffset"],
                f["yoffset"],
                f["xadvance"] + 2,
                0,
                *chans,
            )
        )
    assert len(attrs) == 11
    face, records, caps, vertices, copy, buf = (
        0x2480000,
        0x2481000,
        0x2482000,
        0x2483000,
        0x2484000,
        0x2485000,
    )
    ft = u(u(0xE107B4) - 32656)
    t = u(0xE107CC)
    g.word(ft + 4, face)
    g.write(records, b"".join(attrs))
    g.word(face, records)
    g.word(face + 4, len(attrs))
    g.word(u(t - 32744), caps)
    g.word(caps + 4, 16)
    g.word(u(t - 32756) + 8, vertices)
    config1 = u(t - 32696) + 76
    g.write(
        config1 + 8,
        pack(">4f6I5f", 1280, 720, 1, 1, 1280, 720, 256, 128, 11, 17, 0, 0, 0, 1 / 256, 1 / 128),
    )
    g.word(u(t - 32652) + 4, 0)
    rows = []
    for key, cap, definition_offset, settings_offset in [
        (0xFA98D21C, 8, 0x9E10, 0x63D0),
        (0xF7DBF4C5, 15, 0x9CF0, 0x6120),
    ]:
        definition, config, process = 0x2490000, 0x2491000, 0x2492000
        g.write(definition, weapons[definition_offset : definition_offset + 256])
        g.write(config, settings[settings_offset : settings_offset + 704])
        # Isolated resolved inputs, authored bytes. DDA not active in this
        # controlled default column; 460378's genuine inactive guard returns 1.
        ret(0x86FC88, definition)
        ret(0x86F5E0, config)
        ex(0x872D94, process)
        assert unpack(">h", g.read(process + 1208, 2))[0] == cap
        ex(0x8723B8, process, 0)
        assert r(3) == cap, r(3)
        limit = u(definition + 240)
        assert limit == 0xFFFFFFFF
        g.word(panel + 64, 1)
        g.word(panel + 68, key)
        g.word(stage + 64, key)
        for loaded, total, slots in [
            (4, cap, cap),
            (4, 24, cap),
            (0, 0, cap),
            (4, cap - 1, cap),
            (4, 14, cap),
            (0, 0, 0),
        ]:
            # This is the single-player class-0 51A4D0 comparison, with the
            # fallback threshold from the actual controlled 8723B8 result.
            eligible = int(total < cap)
            ex(0x8A27B4, h, key, eligible, 0, loaded, total, slots)
            assert [u(stage + 64 + x) for x in (12, 20, 28)] == [loaded, total, slots]
            g.ok("Z0,8a2ca8,4")
            ex(0x8B6D88, panel, stop_at=0x8A2CA8 if slots else 0x2000100)
            g.ok("z0,8a2ca8,4")
            if not slots:
                rows.append(dict(weapon=hex(key), slots=slots, submit=False))
                continue
            color, fmt, total_arg = [r(i) for i in range(7, 10)]
            assert total == total_arg and g.read(fmt, 4) == b"%3d\0"
            g.write(shim, pack(">5I", *ins))
            ex(shim, temp)
            f = unpack(">4f", g.read(temp, 16))
            g.ok("Z0,73dd3c,4")
            ex(0x8B6D88, panel, stop_at=0x73DD3C)
            g.ok("z0,73dd3c,4")
            props = g.read(r(3), 136)
            txt = g.read(r(4), 8)
            text = txt.decode("utf-16-be").strip("\0")
            assert text == f"{total:>3}" and f == (102.0, 74.0, 0.75, 0.75)
            g.write(copy, props)
            g.write(buf, txt)
            g.word(u(t - 32656) + 4, 0)
            raw_xy = []
            g.ok("Z0,73d0b0,4")
            ex(0x73DD3C, copy, buf, 0, 0, stop_at=0x73D0B0)
            for char in text.replace(" ", ""):
                assert r(64) == 0x73D0B0, r(64)
                sp = r(1)
                raw_xy.append([unpack(">ff", g.read(sp + 240 + 44 * n, 8)) for n in range(4)])
                g.ok("z0,73d0b0,4")
                g.cmd("s")
                g.ok("Z0,73d0b0,4")
                g.cmd("c")
            assert r(64) == 0x2000100, hex(r(64))
            g.ok("z0,73d0b0,4")
            count = u(u(t - 32656) + 4)
            assert count == len(text.replace(" ", "")), (count, text)
            quads = []
            for index in range(count):
                quad = []
                for point in range(4):
                    q = g.read(vertices + 176 * index + 44 * point, 44)
                    quad.append(
                        dict(
                            uv=unpack_from(">ff", q, 16),
                            color=q[28:32].hex(),
                            channels=q[32:36].hex(),
                        )
                    )
                quads.append(quad)
            rows.append(
                dict(
                    weapon=hex(key),
                    slot_total=total,
                    loaded=loaded,
                    slots=slots,
                    pickup_possible=eligible,
                    color=hex(color),
                    font_rgba=hex(unpack_from(">I", props, 16)[0]),
                    face=unpack_from(">I", props, 40)[0],
                    text=text,
                    xy_scale=f,
                    raw_xy=raw_xy,
                    quads=quads,
                )
            )
    return rows


def verified(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"{path.name}: wrong BCAS20097 asset")
    return data


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument(
        "modules", type=Path, help="directory containing the three dc1.psarc inputs"
    )
    parser.add_argument("font", type=Path, help="original retail data/fonts/main.fnt")
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 is required")
    hud = verified(
        args.modules / "hud-settings.bin",
        "224a31a9a289dcd2c6b9327ee72b6483cb4ddfaad0aebec97429ac6c019c7bf8",
    )
    weapons = verified(
        args.modules / "weapons.bin",
        "48eecc17e314870d39cce61bc0a975edac0791108a8c83d4c95fec22da022189",
    )
    settings = verified(
        args.modules / "player-weapon-settings.bin",
        "f1a214e7fa32dd83c97b27851bc421c2adb47b245cb7b6883a462cea59dffbdd",
    )
    font = verified(
        args.font, "edcdce937e06f9cc6eb885cb8ebae9e595fb8af0755f3f0b75a28e97a95f8f98"
    ).decode()
    results = run(args.elf, args.qemu, lambda g, u, e: probe(g, u, e, hud, font, weapons, settings))
    print(json.dumps(results, separators=(",", ":")))
