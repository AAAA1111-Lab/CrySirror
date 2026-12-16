#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify BCAS20097 menu heading and common-catalog provider gates without drawing."""
from pathlib import Path
import argparse
import hashlib
import json
import shutil

from replay_nd_menu_text import CATALOGS, MENU_HASH, u32
from replay_nd_message_button import run


MESSAGE_HASH = "6ac7e9072304a8570696b4df0c6185b35275bc99dfbd8e08ef8f7464bb4abc90"
MISSING, NONE = 0x11223344, 0xF114B39D


def fixtures(g, u, go, menu, messages, language):
    assert hashlib.sha256(menu).hexdigest() == MENU_HASH
    assert hashlib.sha256(messages).hexdigest() == MESSAGE_HASH
    title_provider = u(0xE1042C)
    menu_toc = u(0xE10444)
    card_toc = u(0xE0FEC4)
    catalog = u(title_provider - 32740)
    assert catalog == u(card_toc - 32624) == 0x109A940
    empty = u(title_provider - 32768)
    assert g.read(empty, 1) == b"\0"
    basic = u(menu_toc - 32648)
    dynamic = u(menu_toc - 32400)
    difficulty = u(menu_toc - 32368)
    assert (u(u(basic + 16)), u(u(basic + 28))) == (0x41B67C, 0x41B618)
    assert (u(u(dynamic + 16)), u(u(dynamic + 28))) == (0x41FC38, 0x41FE48)
    assert (u(u(difficulty + 16)), u(u(difficulty + 28))) == (0x41B67C, 0x41AF5C)
    assert u(u(u(u(0xE10428) - 32672) + 12)) == 0x417F10
    buf, provider, page, defn, card, mgr = (0x2200000, 0x2240000, 0x2250000,
                                           0x2260000, 0x2270000, 0x2280000)

    def reg(n):
        return int(g.cmd(f"p{n:x}"), 16) & 0xFFFFFFFF

    g.word(page + 16, provider)
    # Isolate the real D0448 text-selection block, after independent
    # eligibility/clock admission, before any layout or rendering.
    for site in (0xD0800, 0xD0910):
        g.ok(f"Z0,{site:x},4")
    g.write(mgr + 152, b"\1")
    for i, v in [(24, defn), (27, mgr), (30, card_toc), (31, card)]:
        g.ok(f"P{i:x}={v:016x}")

    result = []
    for locale, file in language.items():
        blob = file.read_bytes()
        assert hashlib.sha256(blob).hexdigest() == CATALOGS[locale]
        n = u32(blob, 0)
        pool = 4 + n * 8
        base = buf + pool
        offsets = {u32(blob,i): u32(blob,i+4) for i in range(4,pool,8)}
        assert not any(id_ in offsets for id_ in (0, MISSING, NONE))
        for i in range(0, len(blob), 1024):
            g.write(buf + i, blob[i:i+1024])
        for offset, value in [(0,n), (4,buf+4), (8,base), (56,0)]:
            g.word(catalog + offset, value)
        g.write(catalog + 36, b"\1")

        def pointer(id_):
            return base + offsets.get(id_, 0)

        for loc, header, sub in [(0x4C, 0, 0xC313D6F2),
                                 (0x1E4, 0x7ACAD242, 0),
                                 (0x2F4, 0x5CC2F09F, 0)]:
            assert [u32(menu,loc+x) for x in (12,20,40)] == [header, sub, 0]
            # 435120's plain page provider initialization, with
            # pointers restricted to the authentic default vtable.
            for off, value in [(0,basic), (4,header), (8,sub)]:
                g.word(provider + off, value)
            go(0x41A9D8, provider)
            assert reg(3) == bool(header)
            go(0x3FE77C, page)
            assert reg(3) == (pointer(header) if header else empty)
            go(u(u(basic + 28)), provider, 0, 0)
            assert reg(3) == (pointer(sub) if sub else empty)
            result.append([locale, "heading/footer", hex(loc), hex(header), hex(sub)])

        for vt, provider_site, off, selector in [(basic, 0x41B67C, 4, 0),
                                                 (basic, 0x41B618, 8, 0),
                                                 (difficulty, 0x41AF5C, 44, 1)]:
            g.word(provider, vt)
            for id_ in (0, MISSING, 0xED7FC910, 0xBDB14168):
                # Raw zero stays missing, and the installed MENU_BLANK
                # string remains whitespace, not a reason to fall back.
                if id_ == 0xBDB14168:
                    assert id_ in offsets and blob[pool + offsets[id_]:][:2] == b" \0"
                g.word(provider + off, id_)
                go(provider_site, provider, 0, selector)
                expected = empty if id_ == 0 and vt == basic else pointer(id_)
                assert reg(3) == expected, (locale, provider_site, id_, reg(3), expected)
                result.append([locale, "provider", hex(provider_site), hex(id_),
                               "no-query" if expected == empty else "pool" if expected == base else "entry"])
            if vt == difficulty:
                go(provider_site, provider, 0, 0)
                assert reg(3) == empty

        for loc, row, defined in [(0x2A8,0x3F633210,0xE8C5E1A8),
                                   (0xED8,0x5E6C478B,0x9E52A078),
                                   (0x1148,0xC0FB07F5,0)]:
            assert [u32(messages,loc+i) for i in (0,4)] == [row,defined]
            g.write(defn, messages[loc:loc+0x34])
            for override in (0, MISSING, 0xE8C5E1A8, NONE):
                g.word(card + 24, override)
                key = override or defined
                go(0xD07A8, stop_at=0xD0800 if key else 0xD0910)
                if key:
                    assert reg(28) == pointer(key)
                result.append([locale, "registered-card", hex(row), hex(override),
                               "no-query" if not key else "pool" if pointer(key) == base else "entry"])

        g.word(defn + 4, NONE)  # controlled authored sentinel, not an installed row
        g.word(card + 24, 0)
        go(0xD07A8, stop_at=0xD0910)
        g.word(card + 24, NONE)
        go(0xD07A8, stop_at=0xD0800)
        assert reg(28) == base
        go(0x9293B0, catalog, MISSING)
        assert reg(3) == 0
        go(0x92949C, catalog, MISSING)
        assert reg(3) == base and g.read(base,18) == b"UNKNOWN STRING!!!\0"
        result.append([locale, "authored-none-no-query", "explicit-none-pool", "raw-miss-null"])

    return {"scope": "menu providers and admitted D0448 key selection, before drawing",
            "checks": result}


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("menu", type=Path)
    p.add_argument("message", type=Path)
    p.add_argument("catalog_directory", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    a = p.parse_args()
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    locale_paths = {n: a.catalog_directory / f"{n}.common" for n in CATALOGS}
    print(json.dumps(run(a.elf, a.qemu, lambda g,u,f: fixtures(
        g,u,f,a.menu.read_bytes(),a.message.read_bytes(),locale_paths)), indent=2))
