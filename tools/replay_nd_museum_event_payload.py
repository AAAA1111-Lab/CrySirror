#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise BCAS20097's SS event encoder and event-arg-symbol reader.
Owner-supplied retail ELF only. Dispatch to the real game is not executed.
Supply the rows to the original reader in an isolated SS context.
"""
import argparse
import json
from pathlib import Path
import shutil
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run


def probe(g, u, execute):
    packet, argv, arena, manager, group, out = range(0x2100000, 0x2160000, 0x10000)
    toc = u(0xE0FE30)
    g.word(toc - 32672, arena)
    g.word(toc - 32720, manager)
    g.word(manager + 256, 0)
    g.word(manager + 12, group)

    def encode(raw, expected):
        g.word(packet + 32, 0)
        g.word(packet + 36, 0)
        g.word(arena + 4, arena + 0x100)
        for i, val in enumerate(raw):
            g.word(argv + 4 * i, val)
        execute(0x82FF0, packet, len(raw), argv, 0)
        records = u(packet + 32)
        n = u(packet + 36) >> 16
        assert n == len(expected) and records == arena + 0x100
        assert u(arena + 4) == records + n * 16
        g.word(group + 16, n << 24)
        decoded = []
        for i, (ty, val) in enumerate(expected):
            row = records + 16 * i
            tag = u(row + 12)
            payload = u(row) if ty != 1 else u(row) >> 24
            assert (tag, payload) == (ty, val), (i, tag, payload, ty, val)
            g.write(group + 24 + i * 16, g.read(row, 16))
            decoded.append(dict(tag=tag, value=f"{payload:08x}"))
            if tag == 3:
                g.word(argv, i)
                g.word(out, 0)
                execute(0x82E4C, out, 1, argv)
                assert u(out) == val, (i, hex(val), hex(u(out)))
                decoded[-1]["symbol"] = f"{u(out):08x}"
        return decoded

    receipt = {}
    for guard in ("npc-courtyard-4", "npc-courtyard-5"):
        symbols = [
            sid(guard),
            sid(f"pos-flynn-{guard}-kill-1"),
            sid("ss-museum-courtyard-1-flynn-controller-1"),
        ]
        receipt[guard] = encode(
            [w for value in symbols for w in (4, value)],
            [(3, value) for value in symbols],
        )
    receipt["mixed"] = encode(
        [
            0,
            0,
            0,
            7,
            1,
            0xFFFFFFFE,
            2,
            0xCAFE,
            3,
            0x3F800000,
            4,
            0xFEED,
            5,
            0,
            6,
            group,
            8,
            7,
        ],
        [
            (1, 0),
            (1, 1),
            (2, 0xFFFFFFFE),
            (3, 0xCAFE),
            (6, 0x3F800000),
            (3, 0xFEED),
            (11, group),
        ],
    )
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
