#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: one script setting vs the neutral, in-place jump.

Runs the installed hash-checked PPU in isolated RAM. Observe the setting at
the call boundary; the setting manager, scene query and allocations are not
a booted game. No claim about the separate ledge or moving-jump choices.
"""
import argparse
import json
from pathlib import Path
import shutil
import struct

from replay_nd_message_button import run


def probe(g, u, execute):
    obj, ctl, actor, scratch = 0x2110000, 0x2112000, 0x2114000, 0x2116000
    flag = u(u(0xe10674) - 32512)
    assert flag == 0xf504e7 == u(u(0xe106c0) - 32668) + 235
    assert u(0xdc0ecc) == 0xb52820 and g.read(0xb52820, 12) == b'InPlaceJump\0'
    table = u(0xdc0ed0)
    assert table == 0xd80948
    assert u(u(table + 8)) == 0x6c7f38 and u(u(table + 16)) == 0x6c6ebc
    g.word(ctl + 172, actor)
    g.word(obj, table)
    foot = [-13.947157, 11.213109, -67.826614]
    g.write(actor + 160, struct.pack('>16f', *foot, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1))

    def reg(i):
        return int(g.cmd(f'p{i:x}'), 16)

    def xyz(p):
        return list(struct.unpack('>3f', g.read(p, 12)))

    def resume(at, expect):
        g.ok(f'P40={at:016x}')
        g.cmd('c')
        assert reg(64) == expect, hex(reg(64))

    # 672124 → 15F480 sets true, no extension, not F504E4 (disable jump).
    pcs = [0x672170, 0x6c6efc, 0x6c6f10, 0x6c6f1c, 0x6c6f48, 0x6c5258]
    for pc in pcs:
        g.ok(f'Z0,{pc:x},4')
    execute(0x672124, scratch, stop_at=pcs[0])
    setting = [reg(3) & 0xffffffff, reg(4), g.read(reg(5), 1)[0], reg(6), u(reg(8))]
    assert setting == [0x8f89203b, flag, 1, 100, 0], setting
    resume(pcs[0] + 4, 0x2000100)
    # Skip velocity reset, clear queue and allocator. Capture the actual
    # animation requested from 4FD72C by the skill's action.
    execute(0x6c6ebc, obj, ctl, stop_at=pcs[1])
    assert reg(3) == actor + 512
    resume(pcs[1] + 4, pcs[2])
    resume(pcs[2] + 4, pcs[3])
    assert reg(3) == 28
    g.ok(f'P3={scratch:016x}')
    resume(pcs[3] + 4, pcs[4])
    state = reg(4) & 0xffffffff
    assert state == 0xeed96072  # sid("jump-in-place")
    # Supply the fraction returned from the single overhead query and
    # capture its radius. stfs f1,4(r3); lfs f1,0(r3); blr.
    rows = []
    g.write(scratch + 16, bytes.fromhex('d0230004c02300004e800020'))
    for enabled in (0, 1):
        for t in (-1., 0., .5, 1.):
            g.write(flag, bytes([enabled]))
            execute(0x6c7f38, obj, ctl, stop_at=pcs[-1])
            assert reg(67) == 0x6c8008
            at, delta, query = xyz(reg(3)), xyz(reg(4)), u(reg(7))
            assert max(abs(a - b) for a, b in zip(at, [foot[0], foot[1]+1, foot[2]])) < 1e-6
            assert delta == [0, 1, 0] and query == 474
            g.write(scratch, struct.pack('>ff', t, 0.))
            g.ok(f'P3={scratch:016x}')
            resume(scratch + 16, 0x2000100)
            radius, = struct.unpack('>f', g.read(scratch + 4, 4))
            assert abs(radius - .20) < 1e-6 and reg(3) == int(not enabled and t < 0)
            rows.append(dict(suppressed=enabled, at=at, delta=delta, query=query,
                             cast=t, radius=radius, result=reg(3)))
    return dict(setting=setting, state=f'{state:08x}', rows=rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('elf', type=Path)
    parser.add_argument('--qemu', default=shutil.which('qemu-system-ppc64'))
    args = parser.parse_args()
    if not args.qemu:
        parser.error('qemu-system-ppc64 is required')
    print(json.dumps(run(args.elf, args.qemu, probe), indent=2))
