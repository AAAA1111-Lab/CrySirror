#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Validate BCAS20097's goal-to-transition search on the original anim-player graph.
No render or pad state is implied; separately witness its caller and the normal player."""
import argparse,json,shutil,struct
from pathlib import Path
from replay_nd_message_button import run
from audit_nd_campaign_tasks import sid
P=argparse.ArgumentParser(description=__doc__);P.add_argument('elf',type=Path);P.add_argument('anim',type=Path);a=P.parse_args()
raw=a.anim.read_bytes()
U=lambda i:struct.unpack_from('>I',raw,i)[0]
base=0x3000000
blob=bytearray(raw[:U(8)])
for i in range(U(len(blob))):
 at=U(len(blob)+4+4*i);struct.pack_into('>I',blob,at,base+U(at))
rt=U(16); vals=[U(rt+12+8*i)for i in range(U(rt+4))]
actor=next(p for p in vals if U(p-4)==sid('anim-actor'))
tab={U(st+4):st for i in range(U(actor+48))for st in (U(actor+52)+i*72,)}
for st in tab.values():
 group=U(st+48)
 if not group:continue
 for i in range(U(group)):
  ptr=U(group+4)+i*36;dst=U(ptr+12)
  if dst in tab:struct.pack_into('>I',blob,ptr+16,base+tab[dst])
def witness(g,u,exe):
 g.write(base,bytes(blob)); node=0x2500000
 cases=[
 ('edge-cover-left','edge-move-left',0.,'edge-move-left'),('edge-cover-left','edge-move-right',0.,'edge-cover-left->edge-move-right'),
 ('edge-cover-right','edge-move-right',0.,'edge-move-right'),('edge-cover-right','edge-move-left',0.,'edge-cover-right->edge-move-left'),
 ('edge-move-left','edge-cover-left',.1,'edge-move-1->edge-cover-left'),('edge-move-right','edge-cover-right',.1,'edge-move-1->edge-cover-right'),
 ('edge-move-1->edge-cover-left','edge-cover-left',.4,None),('edge-move-1->edge-cover-left','edge-cover-left',.51,'edge-cover-left')]
 out=[]
 for start,end,phase,expect in cases:
  st=tab[sid(start)];g.write(node+108,bytes(blob[st:st+72]));g.write(node+232,struct.pack('>f',phase));g.word(node+136,30)
  exe(0x2e398c,node,sid(end),node+0x400);p=int(g.cmd('p3'),16)&0xffffffff
  assert (not p and expect is None) or (p and expect and u(p+12)==sid(expect)),(start,end,phase,expect,hex(p),hex(u(p+12)) if p else None)
  out.append(dict(start=start,goal=end,phase=phase,transition=None if not p else hex(u(p)),next=expect))
 return out
print(json.dumps(run(a.elf,shutil.which('qemu-system-ppc64'),witness),indent=2))
