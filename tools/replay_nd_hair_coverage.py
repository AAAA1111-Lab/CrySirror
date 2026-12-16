#!/usr/bin/env python3
"""Read the original BCAS20097 hair FP relocations and evaluate the two
coverage predicates on decoded BC1 green texels, without graphics or gameplay."""
import argparse
import hashlib
import json
import struct
from collections import Counter
from pathlib import Path

from audit_nd_particle_post import PAK


ART = {
    "hero-dirty-beatup.pak": (
        "f361dadadefbff87a7068b0b53f8ba0ae48131ffb6463a82aab689c63def9ff6",
        "objects/characters/hero/main/new-hair-frost/default",
        72,
        73,
        0x10A0,
        0xF86D3077,
    ),
    "hero-parka.pak": (
        "3ab20a17148943ee7987696bd6b65b3d4f774be8e6b6342688625e6039714b4f",
        "objects/characters/hero/main/new-hair-2/default",
        59,
        60,
        0xC20,
        0xF86D3077,
    ),
    "chloe-winter.pak": (
        "5bf4374d84095eb0f06369759ccf6b8d0f4ec5b1dbb7f061e7825a2c1d8e8b19",
        "objects/characters/chloe/chloe-hair/default",
        49,
        50,
        0xBC0,
        0xA2639972,
    ),
    "elena-winter-beatup-wet.pak": (
        "fd6c384475f47456d57d1ffe8e5ad17a124fc6be222aab3b27d61d3982a23650",
        "objects/elena/new_elena_hair/default",
        20,
        21,
        0xC30,
        0xD79DD5B1,
    ),
}
PARAM = "g_fAlphaTransValue_fAmbientScale_fNoiseRepeat_fHairShift1"


def fp_word(p, at):
    word = p.u32(at)
    return ((word << 16) | (word >> 16)) & 0xFFFFFFFF


def val32(bits):
    return struct.unpack(">f", bits.to_bytes(4, "big"))[0]


def val16(x):
    return struct.unpack(">e", struct.pack(">e", x))[0]


def coverage(p, table, material, pass_number, expected_fp, immediate, mask):
    u, h = p.u32, p.u16
    p_at = u(u(material + 16) + pass_number * 4)
    d = u(p_at + 16)
    fp = h(d)
    assert fp == expected_fp
    f = u(u(table + 28) + 16 * fp + 12)
    code = f + u(f + 16)
    instr = fp_word(p, code + immediate - 16)
    assert instr >> 24 == 0xBA and immediate % 16 == 0
    template = val32(fp_word(p, code + immediate))
    rows = [u(d + 20) + 16 * i for i in range(h(d + 10))]
    (b,) = [r for r in rows if h(r + 6) == 0x102 and p.text(u(r + 12)) == PARAM]
    slot = h(b)
    reloc = f + u(f + 24 + 4 * slot)
    patches = [16 * h(reloc + 2 + 2 * j) for j in range(h(reloc))]
    assert immediate in patches
    value = val32(u(u(d + 28) + u(b + 8)))
    (s,) = [r for r in rows if h(r) == 0 and h(r + 6) == 0x202]
    assert u(u(u(d + 24) + 16 * u(s + 12))) == mask
    cond = (immediate + 16) if pass_number == 2 else (immediate + 32)
    assert fp_word(p, code + cond) >> 24 & 0x3F == (0xA if pass_number == 2 else 0xB)
    threshold = val32(fp_word(p, code + cond + 16))
    return dict(
        fp=fp,
        slot=slot,
        patches=patches,
        immediate=immediate,
        authored=value,
        template=template,
        threshold=threshold,
    )


def bc1_greens(p, tex_id):
    """Level 0, RSX BC1 blocks; no image is written."""
    u = p.u32
    (d,) = [i for i in p.items["VRAM_DESC"] if u(i + 12) == tex_id]
    assert u(d + 20) >> 24 == 6
    w, h = u(d + 32), u(d + 36)
    assert w % 4 == h % 4 == 0
    off = len(p.b) - u(32) + u(d + 4)
    out = Counter()
    for i in range(off, off + w * h // 2, 8):
        a, b, selectors = struct.unpack_from("<HHI", p.b, i)
        x, y = ((s & 0x7E0) >> 3 | (s & 0x600) >> 9 for s in (a, b))
        pal = (x, y, (2 * x + y) // 3, (x + 2 * y) // 3) if a > b else (x, y, (x + y) // 2, 0)
        for j in range(16):
            out[pal[(selectors >> (2 * j)) & 3]] += 1
    return (w, h), out


def run(path):
    expected_sha, name, fp_blend, fp_depth, off_blend, mask = ART[path.name]
    assert hashlib.sha256(path.read_bytes()).hexdigest() == expected_sha
    p = PAK(path)
    u = p.u32
    (t,) = p.items["MATERIAL_TABLE_1"]
    (m,) = [m for i in range(u(t + 12)) if p.text(u(m := u(u(t + 32) + 4 * i))) == name]
    depth = coverage(p, t, m, 2, fp_depth, 0x20, mask)
    blend = coverage(p, t, m, 1, fp_blend, off_blend, mask)
    assert depth["template"] == 0.5 and depth["authored"] == blend["authored"] == 1.0
    dims, greens = bc1_greens(p, mask)
    kept, old_kept = 0, 0
    for g, n in greens.items():
        v = val16(g / 255)
        kept += n * (v / depth["authored"] >= depth["threshold"])
        old_kept += n * (min(v / depth["template"], 1.0) > 0.99)
    samples = []
    for g in [0, 64, 128, 252, 255]:
        if not greens[g]:
            continue
        v = val16(g / 255)
        alpha = val16(min(v / blend["authored"], 1.0))
        samples.append(
            dict(
                g=g,
                n=greens[g],
                depth=v >= depth["threshold"],
                thin_alpha=alpha if alpha <= blend["threshold"] else None,
            )
        )
    assert kept < old_kept and len(samples) >= 3
    return dict(
        art=path.name,
        mask=hex(mask),
        dims=dims,
        blend=blend,
        depth=depth,
        authored_core_texels=kept,
        old_promoted_texels=old_kept - kept,
        samples=samples,
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("packs", nargs="+", type=Path)
    args = ap.parse_args()
    print(json.dumps([run(p) for p in args.packs], separators=(",", ":")))
