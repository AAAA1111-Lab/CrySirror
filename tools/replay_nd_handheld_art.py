#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Original BCAS20097 primary prop identity and look registration.

Pass EBOOT.elf, looks.bin and weapons.bin from a local install. Only the
key-copy and look-lookup PPU slices execute. The process selection and
table addresses are fixture inputs; this is not a live game attachment
trace. No game data is bundled or exported.
"""
import argparse
import json
from pathlib import Path
import shutil
import struct

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def word(blob, offset):
    return struct.unpack_from(">I", blob, offset)[0]


def table(blob, key):
    root = word(blob, 16)
    entries = dict(struct.iter_unpack(
        ">II", blob[root + 8:root + 8 + 8 * word(blob, root + 4)]
    ))
    return entries[key]


def relocate(g, blob, base):
    end = word(blob, 8)
    data = bytearray(blob[:end])
    for i in range(word(blob, end)):
        offset = word(blob, end + 4 + i * 4)
        ptr = word(blob, offset)
        if ptr:
            struct.pack_into(">I", data, offset, base + ptr)
    for offset in range(0, end, 256):
        g.write(base + offset, bytes(data[offset:offset + 256]))


def probe(g, u, go, looks, items):
    look_base, item_base = 0x2200000, 0x2300000
    owner, description = 0x2400000, 0x2410000
    relocate(g, looks, look_base)
    relocate(g, items, item_base)
    registry = look_base + table(looks, 0x9DBF0022)

    def reg(n, value):
        g.ok(f"P{n:x}={value:016x}")

    def execute(start, stop, arg):
        g.ok(f"Z0,{stop:x},4")
        go(start, arg, stop_at=stop)
        g.ok(f"z0,{stop:x},4")

    def lookup(name):
        reg(31, name)
        execute(0xC6450, 0xC6438, registry)
        return int(g.cmd("p9"), 16) & 0xFFFFFFFF

    result = []
    for definition, row in [(0x9E10, 0x38), (0x9CF0, 0x50)]:
        reg(29, item_base + definition)
        reg(31, owner)
        reg(26, description)
        reg(30, u(0xE109C8))
        execute(0x8741E0, 0x874218, item_base + definition)
        name = word(items, definition + 0x34)
        assert u(owner + 360) == u(description + 72) == item_base + name
        key = sid(items[name:items.index(0, name)].decode())
        entry = lookup(key)
        assert entry == look_base + row

        def names(offset):
            array = u(entry + offset)
            assert u(array) == 1
            return [hex(u(u(array + 4) + 4))]

        assert u(entry + 12) == 0xFA45DFC0
        assert names(16) == names(20) == [hex(key)]
        result.append(dict(
            art_key=hex(key), definition=hex(definition), look=hex(row),
            rig=hex(u(entry + 12)), sections=names(16), packages=names(20),
        ))
    assert lookup(0xDEADBEEF) == 0
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("looks", type=Path)
    parser.add_argument("items", type=Path)
    args = parser.parse_args()
    looks = checked(args.looks, "0d8db6c526cf4f0b922c5707e554f058ac92bd76f11f93cf7533d266664963cc")
    items = checked(args.items, "48eecc17e314870d39cce61bc0a975edac0791108a8c83d4c95fec22da022189")
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    result = run(args.elf, qemu, lambda g, u, go: probe(g, u, go, looks, items))
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
