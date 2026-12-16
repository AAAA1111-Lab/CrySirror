#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 task movie admission, terminal cleanup, and task-owned drain only.

Original PPU code under the existing no-display isolated harness. Supply the
owner's installed ELF, extracted tasks.bin and actual movie1 directory.
Directory names/sizes are metadata; no film or audio data is opened by the
original decoder. Replacement callees isolate startup/error/transport controls.
"""
import argparse, hashlib, json, shutil, struct
from pathlib import Path
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run

p=argparse.ArgumentParser(description=__doc__)
p.add_argument("elf",type=Path)
p.add_argument("tasks",type=Path)
p.add_argument("movie_dir",type=Path)
p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
a=p.parse_args()
if not a.qemu:p.error("qemu-system-ppc64 is required")
raw=a.tasks.read_bytes()
assert hashlib.sha256(raw).hexdigest()=="ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"
U=struct.Struct(">I")
def word(b,at):return U.unpack_from(b,at)[0]
def dw(at):return word(raw,at)
def text(at):
    start=dw(at)
    return raw[start:raw.index(0,start)].decode() if start else ""
def array(at):return [(dw(dw(at+4)+8*i),dw(dw(at+4)+8*i+4)) for i in range(dw(at))]
dc=dw(16)
graph=next(dw(dc+12+8*i) for i in range(dw(dc+4)) if dw(dc+8+8*i)==sid("*task-graph*"))
media=[
    (text(node), text(sub), sub,dw(sub+64),text(dw(sub+64)+16))
    for _,node in array(dw(graph)) for _,sub in array(dw(node+24)) if dw(sub+64) and dw(dw(sub+64)+4)==sid("TaskManagerPlayMovie")
]
selected=[r for r in media if r[1] in ("movie-intro-cliffhanger","movie-wrk-find-dagger","kiosk-trailer")]
assert len(selected)==3
def words(g,at,*xs):g.write(at,struct.pack(">"+"I"*len(xs),*xs))
def skip(g,pc,ret=None):
    words(g,pc,0x4e800020) if ret is None else words(g,pc,0x38600000|ret,0x4e800020)
def observe(g,pc,log,value):
    words(g,pc,0x3d200000|(log>>16),0x61290000|(log&0xffff),0x39400000|value,0x91490000,0x90690004,0x4e800020)

def controls(g,u,go):
    mt=u(0xe0fed8); tt=u(0xe108f0)
    movie=u(tt-32724);meta=u(mt-32736);count=u(mt-32740);current=u(mt-32644)
    assert movie==0xe9bdf0 and meta==0xe9efb4
    game,mgr,holder,clock,base,path,log = range(0x2180000,0x218e000,0x2000)
    main_m2v = sorted(f.stem for f in a.movie_dir.glob("*.m2v"))
    assert len(main_m2v)+len(list(a.movie_dir.glob("*.divx")))<=96
    for i,name in enumerate(main_m2v):g.word(meta+352*i,sid(name))
    g.word(count,len(main_m2v))
    results=[]
    for node,task,sub,mat,name in selected:
        f=a.movie_dir/(name+".m2v")
        assert f.exists()==(task!="kiosk-trailer")
        g.write(path,name.encode()+b'\0')
        g.write(mgr,raw[mat:mat+20]);g.word(mgr+16,path)
        g.write(base,raw[sub:sub+68]);g.word(base+64,mgr)
        g.word(game,0xd84ab8);g.word(game+88,base);g.word(game+64,holder);g.word(game+80,clock)
        g.word(movie+28,0);g.word(movie+100,0);g.word(movie+104,0)
        g.word(current,0)
        stop=0xd948c if f.exists() else 0x2000100
        if f.exists():g.ok(f"Z0,{stop:x},4")
        go(0xd93b8,movie,path,0,stop_at=stop)
        if f.exists():
            g.ok(f"z0,{stop:x},4")
            assert u(current)==meta+352*main_m2v.index(name)
        else:
            assert int(g.cmd("p3"),16)==0 and u(current)==0 and g.read(movie+28,1)==b'\0'
        results.append(dict(test="directory_lookup",task=task,subnode=sub,manager=mat,basename=name,
                            has_m2v=f.exists(),bytes=f.stat().st_size if f.exists() else 0))
        observe(g,0x7eeb98,log,0x68)
        observe(g,0x7eb2f8,log,0x6c)
        observe(g,0x7eefb0,log,0xac)
        # Observe the true selected vslot with the original loaded task
        # descriptor fields and actual 70A0E4 holder-clock threshold.
        for active,latch,age,expect in ((1,0,299,0),(1,0,300,0xac),(1,1,1000,0),(0,1,1000,0x6c),(0,0,0,0x6c)):
            g.write(movie+28,bytes([active]));g.write(game+236,bytes([latch]))
            g.word(holder+20,1000);g.word(clock+12,1000+age);g.word(log,0);g.word(log+4,0)
            go(0x7eeab8,game)
            assert (u(log),u(log+4))==(expect,game if expect else 0)
            results.append(dict(test="task_poll",task=task,active=active,latched=latch,age=age,slot=expect))
        g.word(mgr+8,dw(mat+8)|2)
        g.write(movie+28,b'\0');g.word(log,0)
        go(0x7eeab8,game);assert u(log)==0x68 and u(log+4)==game
        results.append(dict(test="independent_alternate_manager_flag",task=task,slot=0x68))
    # Leave original teardown and field updates intact; block side-effect
    # callees (no files, display, audio, decoder or resource jobs).
    for pc in (0x9239a0,0x923fbc,0x875d8,0x873c8,0x15ef90,0x2f2d1c,0x16f154,0x2f04b8,0x315714,0x171678,0xd2470,0x16eb58,0x16b9b4,0x3f7e48,0x7986f4,0x15fa7c):
        skip(g,pc)
    skip(g,0xae27bc,0)
    g.word(current,0)
    g.word(movie,0)
    for stage,expected in ((0,1),(1,0),(4,0),(5,1)):
        g.word(movie+28,0x01000000);g.word(movie+100,stage);g.word(movie+104,0)
        g.word(movie+4,0);g.word(movie+8,0);g.word(movie+16,0);g.word(movie+20,0);g.word(movie+24,0)
        go(0xd9d60,movie)
        actual=int(g.cmd("p3"),16);active=g.read(movie+28,1)[0]
        assert (actual,active,u(movie+104))==(expected,int(stage!=0),int(stage>=5)),(stage,actual,active,u(movie+104))
        results.append(dict(test="stop_request",opening_stage=stage,returned=actual,active=active,cleanup=u(movie+104)))
        if stage==5:
            for expect in ((0,1,2),(1,0,3)):
                go(0xd9d88,movie)
                got=(int(g.cmd("p3"),16),g.read(movie+28,1)[0],u(movie+104))
                assert got==expect,(got,expect)
                results.append(dict(test="stop_drain",returned=got[0],active=got[1],cleanup=got[2]))
    # Registration and asynchronous file open are distinct receipts.
    # Accept a real installed name in the original decoder registry, then
    # isolate missing backing file by making only the path-provider return
    # absent; retain the original request/out-parameters.
    for pc in (0xd8dd0,0xac6614,0xac5ab4,0xd919c,0xd4788):
        skip(g,pc)
    for pc in (0x16bcd0,0x16e118):
        skip(g,pc,0)
    g.write(u(mt-32692)+8,b'\x01')
    name="intro-cliffhanger"
    g.write(path,name.encode()+b'\0')
    g.word(movie+28,0)
    go(0xd93b8,movie,path,0)
    assert (int(g.cmd("p3"),16),u(current),u(movie+4),u(movie+24),g.read(movie+28,1)[0])==(1,meta+352*main_m2v.index(name),0,0,1)
    results.append(dict(test="registered_start_after_missing_underlying_open",basename=name,
                        accepted=1,active=1,file=0,pending_open=0))
    g.word(movie+24,0)
    for pc in (0x78a5e4,0x3f8620,0x3f75b8):
        skip(g,pc,0)
    words(g,0xae287c,0x3c608061,0x60630101,0x4e800020)
    g.word(movie+100,3);g.word(movie+104,0);g.word(movie+28,0x01000000)
    go(0xd9d88,movie)
    assert (int(g.cmd("p3"),16),u(movie+100),g.read(movie+28,1)[0])==(1,4,1)
    go(0xd9838,movie)
    assert (int(g.cmd("p3"),16),u(movie+104),g.read(movie+28,1)[0])==(0,0,1)
    results.append(dict(test="decoder_setup_failure_requests_but_does_not_publish_stop",branch="AE287C",pump_return=1,
                        opening_stage=4,stop_return=0,cleanup=0,active=1))
    # A late M2V pump distinguishes a real PCM handle drain from a clock,
    # pending MPEG bytes, or pause. No decode callback is reached: we
    # deliberately have an empty coded-picture buffer and the original
    # nonempty completed-picture control has already been published.
    skip(g,0x9073b8,0)
    skip(g,0x2f26f4,1)
    g.word(u(mt-32756),3)  # nonempty already-completed picture control
    row=u(current)
    g.write(row+348,b'\0');g.word(row+20,99)
    audio=u(mt-32696)
    g.write(audio,b'\x01')
    g.word(audio+248,clock+0x100)
    g.write(audio+176+8,struct.pack(">Q",2))
    g.word(clock+0x100+912,1)
    for still_valid in (False,True):
        g.word(movie+28,0x01000000);g.word(movie+100,5);g.word(movie+104,0);g.word(movie+108,0x01000000)
        g.word(movie+40,base+0x800);g.word(movie+60,0x200004);g.word(movie+72,0);g.word(movie+76,0);g.word(movie+84,0)
        g.word(clock+0x100+912,1 if still_valid else 2)
        g.word(u(mt-32700),1)
        go(0x2f03b4,audio,1)
        assert int(g.cmd("p3"),16)==int(still_valid),(g.cmd("p3"),still_valid)
        # Stop at the start of original live audio seek/rate calculations,
        # while the invalid branch runs to its real terminal return.
        if still_valid:g.ok("Z0,dac90,4")
        go(0xd9d88,movie,stop_at=0xdac90 if still_valid else 0x2000100)
        if still_valid:g.ok("z0,dac90,4")
        else:assert int(g.cmd("p3"),16)==1 and u(u(mt-32700))==0
        assert g.read(movie+28,1)[0]==1
        results.append(dict(test="m2v_pump_audio_handle_gate",live_audio=still_valid,
                            terminal_request=not still_valid,active_until_cleanup=1))
    return results
print(json.dumps(run(a.elf,a.qemu,controls),indent=2))
