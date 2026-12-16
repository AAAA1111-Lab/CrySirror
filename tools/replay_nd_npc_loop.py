#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise the installed BCAS20097 NPC animation request lookup and loop flag.

Synthetic controller, no graph or aliases, synthetic one-entry ANIM banks.
Only header metadata; no clip bytes and no playback. Run with owner's ELF.
"""
import argparse
import json
import shutil
from pathlib import Path
from struct import pack

from replay_nd_message_button import run


def probe(g, u, call):
    actor, ref, npc, anim, req = 0x2310000, 0x2320000, 0x2340000, 0x2350000, 0x2390000
    count, banks = 0x23A0000, 0x23B0000
    g.word(actor + 56, 89)
    g.word(actor + 292, anim)
    g.word(ref, actor)
    g.write(npc, pack(">IIII", 0xD68C48, ref, 89, 0x7339D08C))
    g.write(npc + 228, b"\x01")
    # 2D3C88 -> 2EAC18 -> 2E95C8 and 1CD48. Two banks to prove that
    # finding a key on an incompatible actor cannot load that clip.
    origin = u(0xE10260) - 32768
    g.write(origin, pack(">II", count, banks))
    g.word(count, 2)
    flynn = (0xAC559032, 0x1D20D07E)
    rescuer = (0x597C8551, 0xF29826CF)
    for i, (key, identity, flags) in enumerate(((0x31129A60, flynn, 1), (0x2B5FA6F5, rescuer, 0))):
        table = 0x23C0000 + 0x1000 * i
        clip, cd = table + 256, table + 512
        g.write(banks + 12*i, pack(">III", identity[0], table, 0))
        g.write(table + 16, pack(">IIII", 1, key, table + 28, clip))
        g.word(clip + 36, flags)
        g.word(clip + 40, cd)
        g.word(clip + 52, identity[0])
        g.word(cd + 4, identity[1])
        g.write(cd + 40, pack(">ff", 22., .1))
    for pc in (0x84A540, 0x7BFB30, 0x7CD788):
        g.word(pc, 0x4E800020)
    tests = []
    for identity, key, bits, expected in (
        (flynn, 0x31129A60, 0, (0, 1)),
        (flynn, 0x31129A60, 1<<28, (0, 0)),
        (flynn, 0x31129A60, 3<<28, (0, 1)),
        (flynn, 0x2B5FA6F5, 1<<28, (1, 0)),
        (rescuer, 0x2B5FA6F5, 0, (0, 0)),
        (rescuer, 0x2B5FA6F5, 1<<29, (0, 1)),
    ):
        g.write(anim + 256, pack(">II", *identity))
        # 2DA900: keys 11/12 set bits 29/28; key 7 calls 7C0B58
        # (bit 17). 230A04 selects different script states for AP.
        for ap in (False, True):
            call(0x7C0FB8, req)
            g.word(req, key)
            g.word(req + 76, u(req + 76) | bits | (ap << 17))
            call(0x7C0620, npc, req)
            result = int(g.cmd("p3"), 16) & 0xFF, g.read(req + 182, 1)[0]
            assert result == expected, (identity, key, bits, result)
            state = u(req + 168)
            states = (0xC16536EE, 0x4FC83B90) if ap else (0x75354064, 0xEFBD0734)
            assert state == states[result[1]], hex(state)
            tests.append((hex(identity[0]), hex(key), hex(bits), ap, result, hex(state)))
    return tests


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 required")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
