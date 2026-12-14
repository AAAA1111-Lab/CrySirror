#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 script health write, recovery and death veto in isolation.

Provide the owner's local EBOOT.elf and ss-train-wreck.bin from dc1.
Run the unmodified native, constructor, virtual calls and clock math.
Supply only name and object resolution and a controlled single-player
clock in disposable emulator RAM. No retail data is included or saved.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def train_args(script):
    code, constants = unpack_from(">II", script, 0x12838)
    native, actor, one = unpack_from(">III", script, constants)
    assert native == sid("set-health-parameters")
    assert actor == sid("ai-propane-guy-1")
    assert one == 0x3F800000
    # Two literal loads, then the five argument transfers and the call.
    assert script[code + 16 : code + 18] == bytes([12, 4])
    assert script[code + 20 : code + 22] == bytes([12, 5])
    assert script[code + 24 : code + 44] == b"".join(
        bytes([22, 24 + i, i + 1, 0]) for i in range(5)
    )
    assert script[code + 44 : code + 48] == bytes([28, 0, 0, 5])
    maximum, current = (unpack_from("<H", script, code + x)[0] for x in (18, 22))
    assert current == maximum == 15000
    return actor, 1.0, 1.0, maximum, current


def probe(g, u, execute, args):
    actor, hp, clock, out, argv = 0x2400000, 0x2410000, 0x2420000, 0x2440000, 0x2450000
    for pc, value in ((0x84A540, 0), (0x46038, actor), (0x46964, clock)):
        g.write(
            pc,
            pack(
                ">3I",
                0x3C600000 | (value >> 16),
                0x60630000 | (value & 65535),
                0x4E800020,
            ),
        )
    g.word(u(u(0xE1045C) - 32752), 1)
    g.word(actor + 348, hp)
    execute(0xA2374, hp)
    assert u(hp) == 0xD62DE8
    assert [u(u(u(hp) + i)) for i in (28, 24, 20, 16)] == [
        0xA2430,
        0xA21F8,
        0xA21F0,
        0xA2720,
    ]
    g.word(clock + 12, 900)
    execute(0xA2214, hp, 0)

    def write(values):
        g.write(argv, pack(">Iffii", *values))
        g.word(out, 0xBAD)
        execute(0x221410, out, 5, argv)
        assert u(out) == 0
        tick, delay, rate, current, maximum = unpack(">Iffii", g.read(hp + 32, 20))
        assert (maximum, current) == values[3:]
        return dict(at=tick, delay=delay, rate=rate, maximum=maximum, current=current)

    train = write(args)
    assert train == dict(at=900, delay=1.0, rate=1.0, maximum=15000, current=15000)
    assert g.read(hp + 60, 1) == b"\0"
    execute(0xA297C, hp, 15020)
    assert u(hp + 44) == 1
    samples = {}
    for tick, expected in ((900, 1), (1200, 1), (1499, 1), (1500, 2), (2400, 5)):
        g.word(clock + 12, tick)
        execute(0xA2468, hp)
        samples[tick] = int(g.cmd("p3"), 16)
        assert samples[tick] == expected
    # Distinct values disambiguate the slots. This is a controlled input,
    # not an assertion that this actor receives a second write in gameplay.
    other = write((args[0], 0.126, 5.0, 100, 30))
    assert math.isclose(other["delay"], 37 / 300, abs_tol=1e-6)
    assert other["rate"] == 5 and other["at"] == 2400
    retained = write((args[0], -1.0, -1.0, 1000, 10000))
    assert retained["delay"] == other["delay"] and retained["rate"] == 5
    execute(0xA2214, hp, 1)
    execute(0xA297C, hp, 10001)
    assert u(hp + 44) == 0
    return dict(
        train=train, vetoed=samples, distinct=other, negative=retained, lethal=0
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("train", type=Path)
    args = parser.parse_args()
    script = checked(
        args.train, "8cc46d4f264862218930028b848135c52e8976c0f4a02ef96169f9c6deaa7c67"
    )
    values = train_args(script)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    result = run(args.elf, qemu, lambda g, u, go: probe(g, u, go, values))
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
