#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise original BCAS20097 NPC nav initialization and feature-to-destination conversion.
Inputs are a real museum feature and controlled rotations/flags/radius. This does not
simulate contact selection, dynamic collision ordering, or completion of any task."""
import argparse
import json
import shutil
import struct
from pathlib import Path
from replay_nd_message_button import run

def check(g, u, go):
    block = 0x2480000
    def floats(addr, *v):
        g.write(addr, struct.pack('>'+str(len(v))+'f', *v))
    def read(addr, count):
        return struct.unpack('>'+str(count)+'f', g.read(addr, 4*count))
    def set_arguments_and_call(pc, *args):
        # Pass f1 and v2 without replacing any instructions of the original function.
        shim = 0x1800200
        g.ok('Pb=%016x'%block); g.ok('Pc=%016x'%(block+16))
        g.word(shim,0xc02b0000);g.word(shim+4,0x7c4060ce)
        g.word(shim+8,0x48000000|((pc-shim-8)&0x3fffffc));go(shim,*args)
    def vec_return():
        addr=block+0x100;code=block+0x300
        g.ok('Pb=%016x'%addr);g.word(code,0x7c4059ce);g.word(code+4,0x4e800020);go(code)
        return read(addr,4)[:3]
    nav=0x2140000;go(0x2ad9a4,nav)
    radii=[]
    for r in (0.10,0.25,0.375,0.5,0.75,2.):
        floats(block,r);set_arguments_and_call(0x2ae090,nav)
        radii.append(dict(request=r,cls=u(nav+116),final=read(nav+124,1)[0]))
    radius=radii[2]['final']
    assert abs(radius-.53027624)<1.e-6
    corner,fr,meta,out,el,obj=0x2190000,0x2190200,0x2190300,0x2190400,0x2190800,0x2190a00
    # Identity rotation and zero translation. The native corner packs each xyz
    # as three 32-bit floats; never infer a fourth homogeneous component.
    floats(fr,0,0,0,1,0,0,0,1)
    rows=[]
    for label,n0,flags,height in [('museum FEATURE_DB_2 corner 663',(4.768372e-7,0.,1.),0x62,1.),
            ('rotated peek right',(1.,0.,0.),0x10,1.0),('rotated peek left',(-1.,0.,0.),8,2.0),
            ('oblique peek over',(.6,0.,.8),0x20,1.)]:
        p=(-99.44017791748047,6.000258922576904,52.77899169921875)
        floats(corner,*p,p[0],p[1]+height,p[2],*n0,0.,1.,0.)
        g.write(corner+48,struct.pack('>HH',flags,663));go(0x197f10,fr,corner,meta,out)
        g.word(obj+4,0xac710200);g.write(obj+16,g.read(u(u(0xe10008)-32356),16))
        go(0x29ccc,el,out,0);go(0x2932c,obj+32,el)
        values=[]
        for c in (0.,radius,1.):
            floats(block+16,*[c]*4);set_arguments_and_call(0x192614,obj);v=vec_return()
            expected=tuple(p[i]+(.1+c)*n0[i] for i in range(3))
            assert max(abs(a-b) for a,b in zip(v,expected))<3e-5,(label,c,v,expected)
            values.append(v)
        rows.append(dict(label=label,flags=hex(flags),kind=u(meta+12),position=p,n0=n0,
                         rank_zero=values[0],nav_default=values[1],one=values[2]))
    return dict(grid_size=read(nav+8368,1)[0],radius_tests=radii,features=rows)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('elf',type=Path)
    print(json.dumps(run(parser.parse_args().elf,shutil.which('qemu-system-ppc64'),check),indent=2))
