#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 single-player gameplay card: catalogue, queue and opacity.

Supply the installed EBOOT.elf and decoded message.bin. Runs the original
D2E18 and D1AF0 through the renderer/remove call boundary. D0448 is
also invoked independently for the source-free alpha ramp, not a live frame.
The pre-bound record has no source and no element. We supply the player
queries, and the return from callbacks verified as constant true. No font,
live script VM, save, co-op or menu is simulated.
"""
import argparse
import hashlib
import json
import shutil
import struct
from pathlib import Path
from replay_nd_message_button import run


def probe(g, u, _execute, data):
    if hashlib.sha256(data).hexdigest() != '6ac7e9072304a8570696b4df0c6185b35275bc99dfbd8e08ef8f7464bb4abc90':
        raise ValueError('unsupported message catalogue')

    def word(index):
        return struct.unpack_from('>I', data, index)[0]

    toc = u(0xe17d38-32372)
    profile = u(toc-32544)
    assert profile == u(u(0xe17d38-32576)-32756)
    gameplay = u(toc-32752)
    manager, entry, row = 0x2190000, 0x2190800, 0x2191000
    stops = {0xd05ac: 'opacity', 0xd21b0: 'draw', 0xd1dd0: 'hidden', 0xd1e10: 'remove', 0xd2134: 'cancel'}
    callbacks = {0xd2ebc, 0xd1cfc, 0xd1f6c}
    for pc in (0xd1b68, 0xd2118, 0xd097c, 0xd053c, *callbacks, *stops):
        g.ok(f'Z0,{pc:x},4')

    def reg(i, value):
        g.ok(f'P{i:x}={value:016x}')

    def invoke(start, cancel=0, record=entry):
        for i, v in ((1, 0x2020000), (2, 0xe17d38), (3, manager), (4, record),
                     (64, start), (65, 1 << 63 | 1 << 25 | 1 << 13), (67, 0x2000100)):
            reg(i, v)
        for _ in range(10):
            g.sock.settimeout(4)
            g.cmd('c')
            pc = int(g.cmd('p40'), 16)
            if pc in stops or pc == 0x2000100:
                return pc
            if pc in (0xd1b68, 0xd097c, 0xd053c):
                reg(3, 0)
            elif pc in callbacks:
                g.word(int(g.cmd('p3'), 16), 1)
            elif pc == 0xd2118:
                reg(3, cancel)
            else:
                raise RuntimeError(f'unexpected stop {pc:x}')
            reg(64, pc + 4)
        raise RuntimeError('bounded trace exceeded')

    def one(offset, tick, hints, difficulty, cancel=0):
        g.write(row, data[offset:offset+52])
        g.write(manager, bytes(192))
        g.write(entry, bytes(56))
        g.word(entry, row)
        g.word(entry+8, word(offset+20))
        g.word(gameplay+12, 3600)
        g.word(profile+7660, hints)
        g.word(profile+7648, difficulty)
        assert invoke(0xd2e18) == 0x2000100 and int(g.cmd('p3'), 16) == 1
        assert u(manager+44) == entry and u(manager+48) == 3600
        g.word(gameplay+12, 3600+tick)
        pc = invoke(0xd1af0, cancel)
        return dict(ticks=tick, hints=hints, difficulty=difficulty, cancel=cancel,
                    reached=hex(pc), outcome=stops[pc])

    root = word(16)
    table = next(word(root+12+8*i) for i in range(word(root+4))
                 if word(root+8+8*i) == 0xa8ffda9e)
    offsets = []
    for i in range(word(table)):
        p = word(table+4) + i*52
        if [word(p+j) for j in (8,12,16,20,24,40,44,48)] != [
                0x40800000, 0, 0, 0xffffffff, 4, 0, 0x22, 0xbf800000]:
            continue
        if all(word(p+n) and data[word(word(p+n)):word(word(p+n))+8] ==
               bytes.fromhex('0c00ffff00000000') for n in (28,32,36)):
            offsets.append(p)
    assert len(offsets) == 22 and 0xf40 in offsets and word(0xf40) == 0x96ae1001
    checks = [(0,1,2,0), (1,1,2,0), (1199,1,2,0), (1200,1,2,0),
              (1201,1,2,0), (30,0,2,0), (30,1,4,0), (30,1,2,1)]
    expected = ['draw', 'draw', 'draw', 'remove', 'remove', 'hidden', 'hidden', 'cancel']
    samples = []
    for p in offsets:
        outcomes = [one(p, *args) for args in checks]
        assert [x['outcome'] for x in outcomes] == expected, (p, outcomes)
        if p == 0xf40:
            samples = outcomes
    # D2E18 inserts at +2C. Capture both pointers and stamps. These are
    # independent indexed arrays during compaction on the original PPU.
    g.write(manager, bytes(192))
    queue = []
    for index, slot in enumerate([0,1,2,1,3,4,5,6,7,8]):
        ptr = entry + slot*64
        addr = row + slot*64
        offset = offsets[slot]
        g.write(addr, data[offset:offset+52])
        g.write(ptr, bytes(56))
        g.word(ptr, addr)
        g.word(ptr+8, word(offset+20))
        g.word(gameplay+12, 4000+index)
        assert invoke(0xd2e18, record=ptr) == 0x2000100 and int(g.cmd('p3'), 16) == 1
        pointers = [u(manager+44+8*i) for i in range(8)]
        stamps = [u(manager+48+8*i) for i in range(8)]
        queue.append(dict(pushed=slot, order=[(p-entry)//64 if p else None for p in pointers],
                          timestamps=stamps))
    assert queue[3]["order"] == [1, 2, None, 0, None, None, None, None]
    assert queue[4]["order"] == [3, 1, 2, 0, None, None, None, None]
    assert queue[4]["timestamps"][:5] == [4004, 4003, 4002, 4001, 4000]
    assert queue[-1]["order"] == [8, 7, 6, 5, 4, 3, 1, 2]
    # D0448 for an unowned, source-free row. Supply the HUD-enable bit,
    # an active gameplay clock and no competing overlay. Skip the general
    # menu-state and extra-input queries, not CFD9C or alpha arithmetic.
    g.write(manager, bytes(192))
    g.write(entry, bytes(56))
    g.write(row, data[0xf40:0xf74])
    g.word(entry, row)
    g.word(u(toc-32648)+12, 1)
    g.word(u(toc-32608)+1460, 0)
    g.word(gameplay+20, 0x3f800000)
    opacity = []
    for delta in (0, 1, 36, 37, 1, 1):
        g.word(gameplay+24, delta)
        assert invoke(0xd0448) == 0xd05ac
        alpha = struct.unpack('>f', struct.pack('>I',u(entry+44)))[0]
        opacity.append([delta,alpha])
    for (_, actual), total in zip(opacity, (0, 1, 37, 74, 75, 75)):
        assert abs(actual - total/75) < 1e-6
    g.write(manager+125, b'\x01')
    assert invoke(0xd0448) == 0x2000100
    return dict(opacity=opacity, queue=queue, registration='D2E18', update='D1AF0', rows=len(offsets),
                checks=len(offsets)*len(checks), boxcar=samples)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('elf', type=Path)
    parser.add_argument('message', type=Path)
    args = parser.parse_args()
    print(json.dumps(run(args.elf, shutil.which('qemu-system-ppc64'),
                         lambda *a: probe(*a, args.message.read_bytes())), indent=2))
