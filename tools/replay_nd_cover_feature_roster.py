#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Audit native selectable cover feature registrations. Unmodified original
registration and virtual methods run against an isolated manager in guest RAM.
The guest heap allocator alone is replaced with deterministic distinct slots."""
import argparse,shutil,sys,struct,json
from pathlib import Path
from replay_nd_message_button import run
def fixture(g,u,execute):
 manager=0x23d0000
 # All actual constructors, virtual registration methods and ordinals run.
 # Only allocator replaced: distinct zeroed aligned slots in private guest RAM.
 # PPC r3 <- static heap cursor; advance one 4096-byte slot; return.
 cell=0x23e0000; g.word(cell,0x2400000)
 ops=[0x3d60023e,0x806b0000,0x39831000,0x918b0000,0x4e800020]
 g.write(0x910630,struct.pack('>5I',*ops));g.word(manager,0xd73348)
 caps=[];rows=[]
 for pc in (0x54b26c,0x5704c8,0x56493c):
  execute(pc,manager)
  caps.append(dict(pc=hex(pc),candidate_count=u(manager+180),other_count=u(manager+16)))

 count=u(manager+180);assert 0<count<=64,count
 for i in range(count):
  p=u(manager+184+4*i);vt=u(p);name=u(p+16)
  st=''
  if 0x10000<=name<0xd5b000: st=g.read(name,104).split(b'\0',1)[0].decode('ascii',errors='backslashreplace')
  rows.append(dict(index=i,id=hex(u(p+12)),name=st,vt=hex(vt),score=hex(u(u(vt+28)))))
 assert [r['candidate_count'] for r in caps]==[14,30,58]
 assert [rows[i]['name']for i in (0,1,14,15,32,33)]==['CornerEnterLeft','CornerEnterRight','SplineEnterLeft','SplineEnterRight','EdgeEnterLeft','EdgeEnterRight']
 return dict(scope='original feature entries, neutral manager and deterministic fixture allocator; not proof of selection at planter',stages=caps,rows=rows)
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('elf',type=Path);ap.add_argument('--qemu',default=shutil.which('qemu-system-ppc64'));a=ap.parse_args()
    if not a.qemu:ap.error('qemu-system-ppc64 is required')
    print(json.dumps(run(a.elf,a.qemu,fixture),indent=2))
