#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Probe only BCAS20097's dispatch eligibility for registered level groups.
Use the owner's retail ELF in isolated RAM. Receiver bodies are observers:
they store enable and deactivate arguments instead of touching assets.
Supplied flags do not establish which ordinary scene sets them, whether a
spawner's skill or task allows it, or the actor creation time.
"""
from pathlib import Path
import argparse, json, shutil, struct
from replay_nd_message_button import run


def probe(g, u, execute):
    level, group = 0x2180000, 0x2181000
    toc = u(0xE17D38 - 32416)
    g.write(u(toc - 32752) + 114, b"\1")
    g.word(u(toc - 32740) + 292, 1000)
    g.word(level + 1252, group)
    for pc in [0xB4B68, 0x816C0]:
        g.write(pc, struct.pack(">4I", 0x90830024, 0x90A30028, 0x38600000, 0x4E800020))
    g.word(0xB4DE0, 0x4E800020)
    rows = []
    for age in [25, 26]:
        for enabled in [0, 1]:
            for second in [0, 1]:
                for caller in [0, 1]:
                    for despawn in [0, 1]:
                        g.word(level + 1188, 1000 - age)
                        g.word(level + 16, (enabled | second << 3) << 24)
                        for a in [level, group]:
                            g.write(a + 36, b"\xff" * 8)
                        execute(0xB4E40, level, caller, despawn, 16)
                        values = [
                            tuple(u(a + k) for k in [36, 40]) for a in [level, group]
                        ]
                        if age <= 25:
                            assert values == [(0xFFFFFFFF, 0xFFFFFFFF)] * 2
                        else:
                            assert values == [
                                (caller & enabled, int(not enabled or despawn)),
                                (
                                    caller & enabled & second,
                                    int(not enabled or despawn),
                                ),
                            ]
                        rows.append(
                            dict(
                                age=age,
                                enable=enabled,
                                spawner_bit3=second,
                                caller=caller,
                                despawn=despawn,
                                region=values[0],
                                spawner=values[1],
                            )
                        )
    return rows


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 not found; provide --qemu")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
