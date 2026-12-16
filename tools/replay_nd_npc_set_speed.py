#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 NPC set-animation-speed recipient and replacement ownership.

Supply the owner's original ELF. Use synthetic controller storage and the
retail script-info accessors, not a live game. Stop the second request
after the rate write, before the unrelated actual playback side effects.
"""
import argparse
import json
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run


def probe(g, u, call):
    actor, ref, skills, who = 0x2310000, 0x2320000, 0x2330000, 0x2340000
    anim, info, evt, args, req = 0x2350000, 0x2360000, 0x2370000, 0x2380000, 0x2390000
    primary, accessory = 0x23A0000, 0x23B0000
    g.word(actor + 56, 89)
    g.word(actor + 292, anim)
    g.word(anim + 164, info)
    g.word(actor + 5352, skills)
    g.word(ref, actor)
    g.word(who, 0xD66388)
    g.word(who + 4, actor)
    # 1B1040: primary slot 24, accessories 25..28. 1B63A8 -> 2066F0
    # returns a skill's script-controller base, 244 bytes before the slot.
    for i, (obj, key) in enumerate(((primary, 0x7339D08C), (accessory, 0x090B11AF))):
        g.word(skills + 4 * (24 + i), obj + 244)
        g.word(obj, 0xD68C48)
        g.word(obj + 4, ref)
        g.word(obj + 8, 89)
        g.word(obj + 12, key)
        g.write(obj + 228, b"\x01")
    g.word(evt + 32, args)
    g.write(evt + 36, pack(">H", 2))

    def rates():
        return [unpack(">f", g.read(info + n + 4, 4))[0] for n in (216, 276)]

    before = 0xE23F5A2B
    after = 0xA2B5DAE1
    for off in (216, 276):
        g.write(info + off, pack(">If", before, 1.))
    tests = []
    for selector, speed, expected in ((0, .5, [.5, 1.]), (2, .25, [.5, .25]), (6, 0., [0., 0.])):
        g.write(args, pack(">f", speed))
        g.word(args + 16, selector)
        call(0x7C1330, evt, who)
        assert rates() == expected, (selector, rates())
        tests.append((selector, rates()))
    # Request constructor called by 2DA900. ss-museum+1847C omits key 1.
    call(0x7C0FB8, req)
    assert u(req + 8) == 0x3F800000
    g.word(req, after)
    g.write(req + 176, pack(">f", 4.6))
    # Elide name lookup and diagnostics. Break immediately after 7C1AF0.
    for pc in (0x84A540, 0x7BFB30):
        g.word(pc, 0x4E800020)
    g.ok("Z0,7c1af4,4")
    call(0x7C19B0, primary, req, stop_at=0x7C1AF4)
    assert u(info + 216) == after and u(info + 276) == before
    assert rates() == [1., 0.], rates()
    return {"selected_rates": tests, "after_primary_replacement": rates()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
