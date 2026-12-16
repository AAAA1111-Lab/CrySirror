#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Installed BCAS20097 ordinary Fail self-retry and manager clock. No game/A/V."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import struct

from replay_nd_message_button import run

TASKS = "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"


def word(data, at):
    return struct.unpack_from(">I", data, at)[0]


def probe(g, u, go, tasks):
    def put(at, *words):
        g.write(at, struct.pack(f">{len(words)}I", *words))

    def r(n):
        return int(g.cmd(f"p{n:x}"), 16)

    def reg(n, val):
        g.ok(f"P{n:x}={val:016x}")

    def bp(pc):
        g.ok(f"Z0,{pc:x},4")

    def rm(pc):
        g.ok(f"z0,{pc:x},4")

    mgr, task, cont = 0x2440000, 0x2470000, 0x2480000
    tmp, node, mgr_data = 0x2490000, 0x24A0000, 0x24B0000

    # Independent actual ordinary terminal block. Preserve both original
    # checkpoint record capabilities, rather than assuming script Fail's source.
    result=[]
    for at in (0x67e8,0x3c44):
        cp=word(tasks,at+0x28)
        mm=word(tasks,at+0x40)
        g.write(task,tasks[at:at+0x4c])
        g.write(cont,tasks[cp:cp+0x70])
        g.write(mgr_data,tasks[mm:mm+0x18])
        g.write(node,bytes(0x100))
        put(node+0x1c,node+0x80)
        record=tmp+0x200
        g.write(record,bytes(0x100))
        put(task+0x28,cont)
        put(task+0x1c,record)
        put(task+0x40,mgr_data)
        put(task+0x44,node)
        put(mgr+88,task)
        put(record,2)
        reg(31,mgr)
        reg(30,u(0xE17D38-29776))
        bp(0x7E5058)
        go(0x7EB93C,stop_at=0x7E5058)
        assert (r(3),r(4),u(r(5)))==(task,0,0)
        rm(0x7E5058)

        # True normal Fail precondition, no authored continue capability.
        # Empty caller graph is expressly a control against choosing self;
        # not an implementation of original prior-checkpoint discovery.
        put(cont+0x68,word(tasks,cp+0x68)&~6)
        reg(31,mgr)
        reg(30,u(0xE17D38-29776))
        bp(0x7EB9B8)
        go(0x7EB93C,stop_at=0x7EB9B8)
        assert r(3)==0 and u(record)==2
        rm(0x7EB9B8)
        put(cont+0x68,word(tasks,cp+0x68))

        # Same original reason reaches actual record reset. Ignore
        # profiling and unrelated state-process teardown. A trap at
        # reason-1-only stage progress verifies reason 0 does not enter it.
        for pc in (0x9239a0,0x84a540,0x923fbc,0x7e2684,0x70a3d0):
            put(pc,0x4e800020)
        bp(0x67ba38)
        go(0x7E27A8,task,0)
        assert u(record)==0
        put(record,2)
        go(0x7E27A8,task,1,stop_at=0x67BA38)
        assert r(4)==word(tasks,at+0x18)
        rm(0x67ba38)
        result.append(dict(asset_offset=hex(at),reason=0,self_checkpoint=True,
                           lost_capability_refuses_self=True,running_to_unfinished=True,
                           reason_1_progress_control=True))
    return {"ordinary_terminal": result}


def probe_clock(g,u,go,tasks):
 def fw(a,v):g.write(a,struct.pack(">f",v))
 def f(a):return struct.unpack(">f",g.read(a,4))[0]
 def p(a,v):g.word(a,v)
 def bp(a):g.ok(f"Z0,{a:x},4")
 def rm(a):g.ok(f"z0,{a:x},4")
 t=0xe17d38; ct=u(t-0x7f54); ft=u(t-0x7eec)
 base=u(ct-0x7fe4); c=base+56
 assert c==0xe60238
 go(0x93438)
 initialcap=f(base+24)
 assert initialcap==10.
 # Target the exact real manager construction; take original name id from
 # 92AB8's init table. Do not invoke the other engine boot paths.
 p(0x15FD54,0x4e800020) # optional effect registration, not the constructor stores
 go(0x468DC,c,u(ft-32668),0)
 assert f(c+4)==1. and f(c+8)==initialcap and u(c+12)==0 and u(c+32)==0
 # Reset framerate-stat tick budget and generic peer rates for 93448's
 # isolated per-frame prefix. Raw f1 is an explicit synthetic input.
 p(base+12,0x40a00000)
 for i in range(1,10):
    peer=base+56*(i+1); fw(peer+4,1.);fw(peer+8,initialcap)
 # Exact externally produced scale/step is explicit, not inferred from
 # the zeroed title BSS at a PC reached without the rest of boot.
 for off in (-0x7f48,-0x7f3c,-0x7f38):
    g.write(u(ft+off),b"\0")
 g.write(u(ft-0x7f2c)+24,struct.pack(">d",1.))
 fw(u(ft-0x7f28)+0x1d64,0.)
 fw(u(ft-0x7f24),1.)
 g.write(u(ft-0x7f30)+9,b"\0")
 g.write(u(ft-0x7f30)+12,b"\0")
 p(0x9169a0,0x4e800020) # profiling entry; not timing code
 p(0x2000800,0xc0240000)
 p(0x2000804,0x48000000|((0x93448-0x2000804)&0x03fffffc))
 p(0x2000808,0x60000000)
 # "modal" D1AF0 emits the actual selector 0 for E60238. Narrow
 # controller helper 464B0/C0 implements authoritative reference counting.
 rows=[]
 def step(raw,mult=1.,frame_cap=initialcap,clock_cap=initialcap,label=None):
    fw(c+4,mult);fw(c+8,clock_cap);fw(base+24,frame_cap)
    fw(0x2000300,raw)
    bp(0x93654)
    go(0x2000800,base,0x2000300,stop_at=0x93654)
    rm(0x93654)
    refs=struct.unpack(">H",g.read(c+28,2))[0]
    rows.append(dict(label=label, raw=raw, rate=mult, frame_cap=frame_cap, clock_cap=clock_cap,
        pause=refs, step=u(c+24),tick=u(c+12),piece_bits=hex(u(c+32)),delta_bits=hex(u(c+20))))
 step(.016,label="first")
 step(.016,label="fraction carry")
 go(0x464B0,c);go(0x464B0,c)
 step(.040,label="two pause references")
 go(0x464C0,c)
 step(.040,label="one still held")
 go(0x464C0,c)
 step(.016,label="resumed carry")
 step(.016,.5,label="explicit clock scaling")
 step(.25,.5,10.,20.,label="master and per-clock cap")
 assert [r["step"] for r in rows]==[4,5,0,0,5,2,15],rows
 assert [r["tick"] for r in rows]==[4,9,9,9,14,16,31],rows
 assert rows[1]["piece_bits"]==rows[2]["piece_bits"]==rows[3]["piece_bits"]
 # New native TaskManager binds to the advancing object. Remove
 # the continue capability only to isolate clock binding, rather
 # than trigger the unrelated weak Player/scene setup in this test.
 mgr, out, selected = 0x2440000, 0x2450000, 0x2460000
 task, old_clock, cp = 0x2470000, 0x2480000, 0x2490000
 p(selected+12,task)
 rebind=[]
 for at in (0x67e8,0x3c44):
    g.write(mgr,bytes(0x1000))
    g.write(task,tasks[at:at+0x4c])
    orig_cp=word(tasks,at+0x28)
    g.write(cp,tasks[orig_cp:orig_cp+0x70])
    p(cp+0x68,word(tasks,orig_cp+0x68)&~6)
    p(task+0x28,cp)
    p(mgr,0xD84CE8)
    p(mgr+76,1)
    p(mgr+80,old_clock)
    p(old_clock+12,8000)
    tick=u(c+12); piece=u(c+32)
    go(0x7EB9D8,out,mgr,selected)
    assert u(mgr+80)==c and u(c+12)==tick and u(c+32)==piece
    rebind.append(dict(asset_offset=hex(at),clock=hex(c),unreset_tick=tick,unreset_piece=hex(piece)))
 return dict(scope="original boot constructor and frame-update slices; raw frame/control inputs supplied",
             cap=initialcap,clock=hex(c),rows=rows,rebind=rebind)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path)
    p.add_argument("tasks",type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    b=a.tasks.read_bytes()
    assert sha256(b).hexdigest()==TASKS
    result = run(a.elf, a.qemu, lambda *args: probe(*args, b))
    result["manager_clock_frame_controls"] = run(a.elf, a.qemu, lambda *args: probe_clock(*args, b))
    print(json.dumps(result, indent=2))
