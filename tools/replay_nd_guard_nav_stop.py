#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 original guard navigation final approach. The engine stop command
is distinct from the eventual world-space root pose after the stop animation.
Uses only the installed retail ELF and isolated RAM; no scene code modified."""
import argparse, json, math, shutil, struct
from pathlib import Path
from replay_nd_message_button import run

def check(g, u, go):
    nav,actor,clock,table,ctrl=0x2300000,0x2310000,0x2320000,0x2330000,0x2340000
    assert u(u(0xd68878+0x54)) == 0x219be0 and u(u(0xd68878+0x4c)) == 0x219ad4
    g.word(nav+236,actor);g.word(actor+80,clock);g.word(nav+228,table);g.word(table,ctrl);g.word(ctrl,0xd68878)
    g.word(nav+440,0xffffffff);g.word(nav+576,0);g.word(nav+580,5);g.word(clock+12,2000);g.word(nav+272,1800)
    # Recover exact state table string. Intercept the state setter at entry,
    # AFTER the actual guard controller has received the stop command.
    toc=u(0xe10210);label=g.read(u(toc-32704),24).split(b'\0')[0].decode()
    assert label=='Playing Stop Animation'
    assert u(u(0xd68878+0xc0)) == 0x21a380
    # Native controller updater 21C3C0 asks this method to resolve the
    # request; it subsequently sends the returned ID to 2CF4C0.
    go(0x21a380,ctrl,ctrl+16,0)
    assert int(g.cmd("p3"),16)==0x41c84248  # sid("idle")
    ret=0x2000100
    g.ok('Z0,2c6708,4')
    start=(-99.01428,6.00815,50.08027);end=(-97.38798,6.00815,51.61464)
    n=tuple((y-x)/math.dist(start,end) for x,y in zip(start,end))
    vec=lambda a,v:g.write(a,struct.pack('>4f',*v))
    vec(nav+416,(*end,1));vec(nav+944,(*n,0))
    out=[]
    for distance,radius,extra,expected in [(.30,0,0,False),(.281,0,0,False),(.279,0,0,True),(.05,0,0,True),(.35,.1,0,True),(.37,0,.1,True),(.40,.1,0,False)]:
        xyz=tuple(x-distance*t for x,t in zip(end,n));vec(actor+192,(*xyz,1))
        g.write(nav+432,struct.pack('>2f',radius,extra));g.word(ctrl+80,1);g.write(ctrl+145,b'\0')
        go(0x2c89e0,nav,0,0,0,0,stop_at=0x2c6708 if expected else ret)
        stop=g.read(ctrl+145,1)==b'\x01';drive=u(ctrl+80)
        state=int(g.cmd('p4'),16) if stop else None
        assert (stop,drive,state)==((True,0,7) if expected else (False,1,None)),(distance,stop,drive,state)
        out.append(dict(distance=distance,radius=radius,extra=extra,stop_requested=stop,requested_motion=drive,next_state=state))
    return dict(scope='original state handler, actual guard locomotion vtable, no action pack, straight script path. Proves stop command, not downstream root motion or paired gameplay.',stop_request='idle/0x41c84248',canaries=out)
if __name__=='__main__':
    ap=argparse.ArgumentParser();ap.add_argument('elf',type=Path);args=ap.parse_args()
    print(json.dumps(run(args.elf,shutil.which('qemu-system-ppc64'),check),indent=2))
