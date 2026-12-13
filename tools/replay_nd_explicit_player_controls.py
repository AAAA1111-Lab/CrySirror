#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run the retail explicit-controls producer and digital/axis filters in isolation."""
import argparse,json,shutil
from pathlib import Path
from replay_nd_message_button import run

def witness(g, u, go):
    arg=0x2240000; pad=0x2250000; cfg=0x2020000+0x450; stop=0x5b693c
    g.ok(f'Z0,{stop:x},4')
    outputs=[]
    for bit in [0]+[1<<n for n in range(16)]+[0x41b7,0xffff]:
        g.write(cfg,b'\x00'*20);g.word(arg,bit)
        g.ok('P8='+f'{arg:016x}');go(0x5b6750,stop_at=stop)
        flags=g.read(cfg,20); mask=u(cfg+16)
        assert flags[0]==0 and flags[12:16]==bytes((1,1,int(bool(bit&0x4000)),int(bool(bit&0x8000))))
        # Follow 93448's explicit-config path. 1459E8 calls AD2BC(0/1),
        # sourcing axes at +72/+80 (two floats each). ACD30 masks four button words.
        g.write(pad+72,bytes.fromhex('3f800000')*4)
        for off in (148,152,156,160):g.word(pad+off,0x1fffff)
        if flags[14]:go(0xacd98,pad)
        if flags[15]:go(0xacda8,pad)
        go(0xacd30,pad,mask)
        final=[u(pad+i)for i in (148,152,156,160)]
        assert final==[0x1fffff&mask]*4
        outputs.append({'explicit':hex(bit),'digital_and':hex(mask),'left_preserved':bool(u(pad+72)), 'right_preserved':bool(u(pad+80)), 'square_rise':bool(final[0]&0x40)})
    expected=[0x10,0x80,0x20,0x40,0x100,0x100200,0x4000,0x400,0x800,0x8000,1,2,4,8,0,0]
    assert [int(row['digital_and'],16)^0xffffffff for row in outputs[1:17]]==expected
    tutorial=outputs[-2];assert tutorial['square_rise'] and not tutorial['left_preserved'] and tutorial['right_preserved']
    return {'producer':'5B6750..5B693C','consumer':'93448 -> ACD98 / ACDA8, ACD30','scope':'retail configuration/filters in PPC guest; not a full console in-game capture', 'rows':outputs}
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);p.add_argument('--qemu',default=shutil.which('qemu-system-ppc64'));a=p.parse_args(); print(json.dumps(run(a.elf,a.qemu,witness),indent=2))
