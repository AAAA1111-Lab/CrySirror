#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run the retail D0E08 dismissal with the lower balcony card's 0x101
flags and a controlled physical pad. No emulator world or gameplay capture."""
import argparse,json,shutil
from pathlib import Path
from replay_nd_message_button import run

def fixture(g,u,execute):
    pad=u(u(0xe0fec4)-32736)
    rows=[]
    for name,rising,held,expect in [('neutral',0,0,0),('square',0x40,0x40,0),
            ('cross',0x20,0x20,0),('triangle',0x10,0x10,0),
            ('circle-held',0,0x80,0),('circle',0x80,0x80,1),('both',0xc0,0xc0,1)]:
        g.word(pad+0x814,rising);g.word(pad+0x818,0);g.word(pad+0x81c,held)
        execute(0xd0e08,0x2190000,0x101);got=int(g.cmd('p3'),16)
        assert got==expect,(name,got,expect)
        rows.append(dict(input=name,rising=rising,held=held,original_return=got))
    return dict(profile='message.bin 5E6C478B, flags 0x101; isolated input gate',results=rows)
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('elf',type=Path);ap.add_argument('--qemu',default=shutil.which('qemu-system-ppc64'))
    a=ap.parse_args()
    if not a.qemu:ap.error('qemu-system-ppc64 required')
    print(json.dumps(run(a.elf,a.qemu,fixture),indent=2))
