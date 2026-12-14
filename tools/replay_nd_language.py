#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Sample the BCAS20097 title-region gate and is-japan?; no PS3 OS calls."""
from pathlib import Path
import argparse
import json
import shutil

from replay_nd_message_button import run


def samples(g, u, go):
    toc = u(0xE0FE58)
    locale = u(toc - 32716)
    profile = u(u(0xE0FF74) - 32232)
    title, out = 0x2200000, 0x2202000
    # 9266C0 writes the internal id at +4 in each 40-byte record.
    for i in range(16):
        g.word(locale + 40 * i + 4, i)
    g.ok("Z0,97c24,4")
    result = []
    for game, system, region in [
        ("BCAS20097", 1, 5), ("BCAS20097", 9, 4), ("BCAS20097", 10, 5),
        ("BCJS37013", 1, 0), ("BCUS98123", 1, 1), ("BCES00727", 1, 2),
    ]:
        g.write(title, game.encode() + bytes(7))
        g.word(profile + 7980, 0xFFFFFFFF)
        g.word(profile + 4108, system)
        g.word(profile + 4104, 0xFFFFFFFF)
        go(0x97BD4, profile, title, stop_at=0x97C24)
        assert u(profile + 4104) == region, (game, system, u(profile + 4104))
        for mask in range(8):
            for i in range(3):
                g.word(locale + 920 + 4 * i, 8 if mask & (1 << i) else i)
            g.word(out, 0x55555555)
            go(0x140DC4, out)
            answer = u(out)
            assert answer == int(region == 0 or mask != 0), (game, mask, answer)
            result.append([game, system, region, mask, answer])
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    options = parser.parse_args()
    if not options.qemu:
        parser.error("qemu-system-ppc64 required")
    print(json.dumps(run(options.elf, options.qemu, samples), indent=2))
