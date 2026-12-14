#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Replay original joint coverage and pose-command selection at the aware idle.
Input: owner's BCAS20097 EBOOT.elf, dc1/anim-npc.bin, actor27/anim-security-guard.pak.
Load the exact static nodes, then supply the post-bind descriptor(s) in guest
memory. This is not execution of the engine's resolver or the downstream SPU.
"""
import argparse
import hashlib
import json
import shutil
from pathlib import Path
from struct import unpack
from replay_nd_message_button import run


def read_file(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"unsupported revision of {path.name}")
    return data


def probe(g, u, execute):
    anim = read_file(
        args.tree, "4181d373c0474e9bc1980f41a6755358aad6a79a8bd70bc3f5024c016644f996"
    )
    pak = read_file(
        args.bank, "b07ad0be7564ba92d9e6f7851fb604e82ca7a422805ae7c5e53dd25b6f1e58e4"
    )
    base, cd, descriptor, scratch, queue, words, context = range(
        0x2100000, 0x21E0000, 0x20000
    )
    root, mid, body, left_right, up_down = (0x5684, 0xB9D8, 0x1704C, 0x17068, 0xB9F0)
    for off in (root, mid, body, left_right, up_down):
        g.write(base + off - 4, anim[off - 4 : off + 20])
        if off in (root, mid):
            for n in (0, 4):
                g.word(base + off + n, base + u(base + off + n))
    assert u(base + body) == 0xC777F305
    assert {u(base + left_right), u(base + up_down)} == {0x0FA531DC, 0x4D05AE1F}
    # 7902D96F, grd-idle-c-nw. Supply the original CD payload for mask queries.
    g.write(cd, pak[0x2E860 : 0x2E860 + 11600])
    g.word(descriptor + 40, cd)
    g.word(context + 16, 0)
    g.word(context + 20, 1 << 24)
    g.word(queue, words)
    result = {}
    for key, active in (
        ("guard", [body]),
        ("unbound", []),
        ("same-coverage-control", [body, left_right, up_down]),
    ):
        for off in (body, left_right, up_down):
            g.word(base + off + 8, descriptor if off in active else 0)
        masks = {}
        for off in (body, left_right, up_down, mid, root):
            execute(0x2E0C14, scratch, base + off, 0)
            masks[hex(off)] = g.read(scratch, 16).hex()
        g.word(queue + 8, 0)
        g.word(queue + 12, 0)
        execute(0x2E1044, queue, base + root, 0, context)
        count = u(queue + 8)
        assert count <= 100
        stream = list(unpack(f">{count}I", g.read(words, 4 * count)))
        null, decode = [0xA0002, 1], [0x60004, descriptor, 0, 0]
        mix = [0x70006, 0, 1, 0, 2, 0x3F800000]
        if key == "guard":
            assert masks[hex(root)] == masks[hex(mid)] == masks[hex(body)] != "0" * 32
            assert masks[hex(left_right)] == masks[hex(up_down)] == "0" * 32
            assert stream == decode + null + mix + null + mix
        elif key == "unbound":
            assert masks[hex(root)] == "0" * 32 and stream == [0xA0002, 0]
        else:
            assert masks[hex(body)] == masks[hex(up_down)] and stream == decode
        result[key] = dict(masks=masks, commands=[hex(w) for w in stream])
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("elf", "tree", "bank"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found")
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
