#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 Hint property / owner / region state transitions in bare PPC RAM.

Caller supplies their own extracted retail level PAKs and message.bin.  Player
region membership is a controlled published native cache (F7D94 uses the
real 116898), not a game/scene replay or a probe of collision geometry.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct

from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run

INPUTS = (
    ("train-wreck-climb-fg-ingame10",
     "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc",
     0x18EF0, "hint-climb-1", (0x109B0, "rs-hint-climb-1"),
     None, (0xCB10, "rs-hint-jump-1")),
    ("museum-sewer-start-ingame10",
     "9482fa080d0fb05d408ec29c4a3a9b8da23d802ec7310fa09c543bbf72647fe7",
     0x2F7F0, "hint-x-climb-1", (0x3E840, "rs-hint-x-climb-1"),
     (0x406D0, "rs-hint-x-climb-2"), (0x3E520, "rs-flynn-well-climb-1")),
)
MSG_DIGEST = "6ac7e9072304a8570696b4df0c6185b35275bc99dfbd8e08ef8f7464bb4abc90"


def extract(path, item):
    package, digest, at, owner, enter, stop, wrong = item
    assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
    p = PAK(path)
    assert p.u32(at + 0x30) == 0x9711BC65
    assert p.text(p.u32(at + 0x20)) == owner
    d = p.u32(at + 0x44)
    props = {}
    for i in range(p.u32(d + 4)):
        pair = p.u32(d) + 8 * i
        key, val = p.u32(pair), p.u32(pair + 4)
        kind, pos = p.u16(val), p.u32(val + 4)
        if kind == 5:
            props[key] = p.text(p.u32(pos))
        elif kind == 1:
            props[key] = p.u32(pos)
        elif kind == 4:
            props[key] = struct.unpack_from(">f", p.b, pos)[0]
    for row in (enter, stop, wrong):
        if row:
            offset, name = row
            assert p.text(p.u32(offset)) == name and p.u32(offset + 4) == sid(name)
    assert props[sid("on-region")] == enter[1]
    assert props.get(sid("off-region")) == (stop[1] if stop else None)
    assert props[sid("message")] == "HINT_X_CLIMB"
    assert props[sid("on-timer")] == 0.0 and props[sid("off-leave-region")] == 1
    return package, owner, sid(enter[1]), sid(stop[1]) if stop else 0, sid(wrong[1]), props


def proof(g, u, go, samples, messages):
    toc = u(0xE0FE78)
    manager = u(toc - 32760)
    vtable = u(toc - 32756)
    component, proc, token, slot = 0x2400000, 0x2410000, 0x2420000, 0x2430000
    player, ptoken, cache, plvt = 0x2440000, 0x2450000, 0x2460000, 0x2470000
    object, clock = 0x2480000, 0x2490000
    ctl, event, current, peer = 0x24A0000, 0x24B0000, 0x24C0000, 0x24D0000
    template, zero, opd = 0x24E0000, 0x24F0000, 0x24F0010

    def return_zero(pc):
        g.word(pc, 0x38600000)
        g.word(pc + 4, 0x4E800020)

    return_zero(zero)
    g.word(opd, zero)
    g.word(opd + 4, 0xE17D38)
    for k in (0x128, 0xC4):
        g.word(plvt + k, opd)
    # External dialogue/callback/input and task resolution are unrelated to
    # this region-state fixture. The latter is not the off-task positive.
    for pc in (0x70F848, 0x820D0, 0x158288, 0x577B1C, 0x7E6D70):
        return_zero(pc)
    g.write(template, messages[0x11B0:0x11B0 + 52])
    primary = u(u(0xE105A8) - 32724)
    g.word(primary, ptoken)
    g.word(primary + 4, 11)
    g.word(ptoken, player)
    g.word(player + 56, 11)
    g.word(player, plvt)
    g.word(player + 300, cache)
    g.word(u(u(0xE106F4) - 32768), object)
    g.word(object + 80, clock)
    g.word(clock + 12, 10000)

    # These are the actual four original class descriptors, marked as
    # initialized to bypass the general string interner in isolated RAM.
    decl = {
        "Initial": (-32724, -32716, -32712, -32704, -32740),
        "WaitInitial": (-32656, -32652, -32648, -32644, -32744),
        "On": (-32672, -32668, -32664, -32660, -32748),
        "Off": (-32688, -32684, -32680, -32676, -32752),
    }
    descriptor = {}
    for name, (flag, label, at, ctor, table) in decl.items():
        where = u(toc + at)
        g.write(u(toc + flag), b"\x01")
        for i, val in enumerate((u(toc - 32708), u(toc + label), u(toc + ctor), sid(name), 5)):
            g.word(where + 4 * i, val)
        descriptor[name] = where

    def pc_for(state, at):
        return u(u(u(toc + decl[state][4]) + at))

    assert (pc_for("Initial", 12), pc_for("On", 12), pc_for("Off", 12)) == (0xA4EF8, 0xA6368, 0xA5394)
    assert (pc_for("Off", 4), pc_for("Off", 0)) == (0xA512C, 0xA5338)
    assert u(u(vtable + 0x78)) == 0xA43C4

    def membership(keys):
        root = cache + 12
        g.word(root, root if not keys else cache + 0x40)
        for j, key in enumerate(keys):
            item, reg = cache + 0x40 + 16 * j, cache + 0x200 + 32 * j
            g.word(item, root if j == len(keys) - 1 else item + 16)
            g.word(item + 8, reg)
            g.word(reg + 4, key)
            go(0xF7D94, player, key)
            assert int(g.cmd("p3"), 16) & 0xFF == 1

    def prepare(on, off, gen):
        g.write(proc, bytes(208))
        g.word(proc, vtable)
        g.word(proc + 48, token)
        g.word(proc + 56, gen)
        g.word(proc + 64, slot)
        g.word(proc + 104, on)
        g.word(proc + 108, off)
        g.write(proc + 164, b"\x01")
        g.word(proc + 140, 0xCDE4B742)  # retail default player speaker
        g.word(token, proc)
        g.write(component, bytes(32))
        g.word(component + 4, proc)
        g.word(slot + 4, 0)
        g.write(manager, bytes(0x200))
        for r, serial, handle in ((current, gen, token), (peer, 51, ctl)):
            g.write(r, bytes(64))
            g.word(r, template)
            g.word(r + 24, sid("HINT_X_CLIMB"))
            g.word(r + 28, sid("*hud-hint*"))
            g.word(r + 32, handle)
            g.word(r + 36, serial)
        g.word(ctl, ctl + 16)
        g.word(ctl + 16 + 56, 51)
        g.word(manager + 44, peer)

    def step(state, keys, expected):
        membership(keys)
        g.word(slot + 4, 0)  # the scheduler consumed the prior request
        go(pc_for(state, 12), component)
        assert u(slot + 4) == descriptor.get(expected, 0), (state, keys, expected, hex(u(slot + 4)))

    def requested_off():
        g.word(event, sid("turn-off"))
        go(0xA5C80, proc, event)
        assert u(manager + 52) == current and g.read(proc + 201, 1) == b"\x01"

    rows = []
    for package, owner, on, off, wrong, _ in samples:
        prepare(on, off, 31)
        step("Initial", [wrong], None)
        step("Initial", [on], "On")
        g.word(manager + 52, current)  # authored On entry supplied this owned row
        g.word(event, sid("turn-on"))
        g.word(slot + 4, 0)
        go(pc_for("On", 0), component, event)
        assert u(slot + 4) == 0 and u(manager + 52) == current
        step("On", [], "Initial")
        assert u(manager + 52) == 0 and u(manager + 44) == peer
        step("Initial", [on], "On")
        g.word(manager + 52, current)
        requested_off()
        step("On", [on], "Off")
        assert u(manager + 52) == current  # transition request is not the entry
        go(pc_for("Off", 4), component)
        assert u(manager + 52) == 0 and u(manager + 44) == peer
        step("Off", [], None)
        step("Off", [on], None)
        membership([])  # explicit On receiver does not ask the on-region
        g.word(event, sid("turn-on"))
        go(pc_for("Off", 0), component, event)
        assert u(slot + 4) == descriptor["On"]
        if off:
            prepare(on, off, 32)
            step("Initial", [on, off], "Off")
            prepare(on, off, 32)
            step("Initial", [on], "On")
            g.word(manager + 52, current)
            step("On", [on, off], "Off")
            go(pc_for("Off", 4), component)
            assert u(manager + 52) == 0 and u(manager + 44) == peer
        prepare(on, off, 33)
        step("Initial", [on], "On")
        rows.append({
            "asset": package, "owner": owner, "on_region": f"{on:08X}", "off_region": f"{off:08X}",
            "other_region": f"{wrong:08X}",
            "result": ["wrong does not arm", "inside arms", "leave -> Initial, own row removed",
                       "reenter arms", "TurnOff requests, Off entry removes own row",
                       "region cannot re-arm Off", "explicit TurnOn can re-arm Off outside",
                       "TurnOn while already On does not restart",
                       *(["off-region wins Initial and On"] if off else []),
                       "new owner starts Initial"],
        })
    return {"scope": "stock regional Hint transitions; controlled installed region-cache inputs", "rows": rows}


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("elf", "train_pak", "museum_pak", "messages"):
        p.add_argument(key, type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    a = p.parse_args()
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    rows = [extract(file, item) for file, item in zip((a.train_pak, a.museum_pak), INPUTS)]
    msg = a.messages.read_bytes()
    assert hashlib.sha256(msg).hexdigest() == MSG_DIGEST
    print(json.dumps(run(a.elf, a.qemu, lambda *args: proof(*args, rows, msg)), indent=2))
