#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run BCAS20097 1D9010 then 1D60B8 on controlled contact samples.
Replays nine 30-step trajectories. Fixed world positions, ambient profile,
opposing factions and unit detection modifier, neutral eye, no alert callbacks.
Tests original accumulators and status-transition math, not a gameplay oracle.
"""
from replay_nd_message_button import run
import argparse,shutil,json,struct
from pathlib import Path
def witness(g,u,call):
 owner=0x2520000;target=0x2530000;table=0x2510000;cell=0x2540000;timer=0x2550000;profile=0x2560000
 def words(at,*vs):g.write(at,struct.pack('>%dI'%len(vs),*vs))
 def floats(at,*vs):g.write(at,struct.pack('>%df'%len(vs),*vs))
 def f(at):return struct.unpack('>f',g.read(at,4))[0]
 def ret(at,v):words(at,0x38600000|v,0x4e800020)
 def pose(obj,at):
  floats(obj+0xa0,*at,1.);floats(obj+0xb0,0,0,0,1.);floats(obj+0xc0,*at,1.)
 words(table,cell,10);words(cell,owner,target);g.word(owner+0x38,10);g.word(target+0x38,11);g.word(owner+0x50,timer);g.word(table+0x1450,0)
 toc=u(0xe1002c);g.word(owner,0xd67568);g.word(target,0xd67568)
 # Profile/rate are explicit inputs. All confirmation and accumulator math
 # still runs in the original functions. Clamp helper multiplier to a stated
 # 1.0 instead of guessing what the original guard currently receives.
 words(0x251490,0x3c600256,0x4e800020);floats(profile,15,30,35,1.5,45,120,50,4.)
 # Known world-space transforms isolate contact integration from animation.
 pose(owner,(0.,0.,0.))
 # Fixture model transforms are already in world space. Return their
 # stored world translation+rotation directly instead of invoking a scene graph.
 words(0x29b6c,0xe9040010,0xf9030000,0xe9040018,0xf9030008,0xe9040020,0xf9030010,0xe9040028,0xf9030018,0x4e800020)
 words(0x299e4,0x3c600256,0x38630080,0x4e800020);floats(profile+128,0,0,0,1,0,0,0,1)
 # Feed last-seen position to the two contact position getters. Set eye
 # getter to a known origin; no gameplay camera/global scene needed.
 for pc in (0x23aa38,0x23a840):
  words(pc,0x3d600256,0x396b0040,0x7c4058ce,0x4e800020)
 words(0x1a6b84,0x3d600256,0x396b0080,0x7c4058ce,0x7c4019ce,0x38630010,0x396b0010,0x7c4058ce,0x7c4019ce,0x4e800020)
 words(0x1d8ce0,0x3c600256,0xc0230020,0x4e800020);floats(profile+32,1.)
 ret(0xf36fc,2);ret(0x85a58,2);ret(0x1c27e8,0);ret(u(u(toc-32440)),0);ret(u(u(toc-32436)),0)
 # Freeze cached sight frame with ordinary neutral orientations.
 floats(owner+0x1510,0,0,0,1);floats(owner+0x1520,0,0,0,1);floats(owner+0x16e0,0,0,100,1)
 out=[]
 for distance in (2.,8.,14.):
  pose(target,(0.,0.,distance));floats(profile+64,0,0,distance,1);rc=table+16
  for sample in (1,2,3):
   g.write(rc,bytes(224*16));words(rc,cell+4,11);g.write(rc+8,struct.pack('>QII',1<<30,1,sample));
   # Last sampled contact in contact's two frame stores; getter takes it
   # from the local frame's +48. Put the same point in both for this test.
   for p in (rc+64,rc+144):
    floats(p,0,0,distance,1);floats(p+16,0,0,0,1);floats(p+48,0,0,distance,1)
   steps=[]
   for i in range(1,31):
    g.word(timer+12,10*i);g.word(timer+24,10)
    try:call(0x1d9010,table);call(0x1d60b8,table)
    except Exception as e:
     g.word(0x2600000,0x7c7a02a6);g.ok("P40=0000000002600000");g.cmd("s");raise RuntimeError(f"{i=} {sample=} pc="+g.cmd("p3")+" LR="+g.cmd("p43")+" CTR="+g.cmd("p44")) from e
    row=[i,u(rc+16),round(f(rc+52),6),round(f(rc+56),6)]
    if i<4 or not steps or row[1]!=steps[-1][1] or i%10==0:steps.append(row)
   out.append(dict(distance=distance,sample=sample,steps=steps))
 for d in (2.,8.,14.):
  by_sample={c['sample']:c['steps'] for c in out if c['distance']==d}
  assert by_sample[1][0][1]==0
  assert all(r[1]<3 for r in by_sample[2])
  assert by_sample[3][0][1]==2 and by_sample[3][-1][1]==3
  assert 0<by_sample[3][0][3]<1
 return out

if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);a=p.parse_args()
 print(json.dumps(run(a.elf,shutil.which('qemu-system-ppc64'),witness),indent=2))
