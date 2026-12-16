#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 realtime scene-info, isolated PPC function calls only.

Pass the owner's own unmodified decrypted EBOOT ELF and locally extracted
scenes.bin from dc1.psarc. Only small result metadata is emitted. No original
clip, game executable/session, renderer, system audio or network is run.

Rows retain original 8BDDD8/8C17B0 and observe the synchronous callback
arguments. Actor controls keep the scene hash, both original weak lookups,
visibility native entries and 81FFC delivery guards. Replace only (1) absent
world lookup in the isolated harness, (2) event component body with receipt
observer. Controlled actors have no drawable; this is not a visual result.
"""
import argparse
import hashlib
import json
import math
import re
import shutil
import struct
import subprocess
from pathlib import Path

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run

SCENES_SHA256 = "5af85440e024c17b26702231fda807df9e664eb6366c674e34a069b96b0069f8"

class SceneDc:
    def __init__(self, raw):
        if hashlib.sha256(raw).hexdigest() != SCENES_SHA256:
            raise ValueError("requires matching BCAS20097 scenes.bin")
        self.b = raw
        assert raw[:4] == b"DC00" and self.u(4) == 1
        self.end = self.u(8)
        self.ptr = [self.u(self.end + 4 + 4*i) for i in range(self.u(self.end))]
        root = self.u(16)
        self.entries = {self.u(root+8+8*i):self.u(root+12+8*i) for i in range(self.u(root+4))}
    def u(self, at):
        return struct.unpack_from(">I", self.b, at)[0]
    def ff(self, at):
        return struct.unpack_from(">f", self.b, at)[0]

F=struct.Struct(">f");U=struct.Struct(">I")
def f32(x):return F.unpack(F.pack(x))[0]
def up(x):return F.unpack(U.pack(U.unpack(F.pack(x))[0]+1))[0]
def down(x):return F.unpack(U.pack(U.unpack(F.pack(x))[0]-1))[0]
EPS=F.unpack(U.pack(0x38d1b717))[0]
def interval_controls(g,u,go):
    toc=u(0xE10A2C)
    base=0x2170000; manager=0x2180000; ctrl=manager+0x1000; log=0x2190000
    raw=bytearray(scene.b[:scene.end])
    for i in scene.ptr:U.pack_into(raw,i,base+scene.u(i))
    for i in range(0,len(raw),0x1000):g.write(base+i,raw[i:i+0x1000])
    g.word(manager+360,ctrl)
    trampoline=ctrl+0x200
    floats=ctrl+0x220
    g.write(trampoline,struct.pack(">3I",0xc8240000,0xc8440008,0x48000000|((0x8BDDD8-trampoline-8)&0x3fffffc)))
    # 158180 native/DC table transport is the only replaced lookup; keep
    # 8C17B0 and the 8BDDD8 loop and pass real relocated scene-info records.
    # 158288 observer records original argv (no scene effects).
    g.write(0x158288,struct.pack(">17I",0x3d200219,0x81290000,0x3d400219,0x552b2036,
        0x7d6b5214,0x908b0004,0x90ab0008,0x81860000,0x918b000c,0x81860004,0x918b0010,
        0x81860008,0x918b0014,0x39290002,0x912a0000,0x38600000,0x4e800020))
    rows=[]
    for name in ["cs-war-cornered-12","cs-teaser-cliffhanger"]:
        key=sid(name); item=scene.entries[key]
        g.word(ctrl+100,key)
        dst=base+item
        g.write(0x158180,struct.pack(">3I",0x3c600000 | dst>>16,0x60630000 | dst&0xffff,0x4e800020))
        count=scene.u(item+8); table=scene.u(item+12)
        assert count==(12 if name.startswith("cs-war") else 2)
        times=[(-1.,-1.),(0.,0.),(-1.,0.),(0.,1.),(1.,1.),(0.,109.),(0.,301.),
            (0.,down(f32(301.-EPS))),(0.,f32(301.-EPS)),(0.,down(f32(1000.-EPS))),
            (0.,f32(1000.-EPS)),(0.,f32(10000.-EPS)),(0.,float("nan")),
            (109.,0.),(0.,-1.)]
        for prev,current in times:
            g.write(floats,struct.pack(">2d",prev,current))
            g.word(log,0)
            go(trampoline,manager,floats)
            assert u(u(toc-32756))==manager
            # Every row writes a fixed 32-byte record; count stored doubled.
            got=[]
            for m in range(0,u(log),2):
                q=log+16*m
                lf,num,r,ds,bits=[u(q+d) for d in (4,8,12,16,20)]
                assert num==3 and ds==dst and bits==U.unpack(F.pack(current))[0], (name,prev,current,m,[hex(x) for x in (lf,num,r,ds,bits,dst)],u(log))
                got.append([r-base,lf-base])
            expected=[]
            for j in range(count):
                r=table+12*j
                lo,hi=scene.ff(r),scene.ff(r+4)
                hit=(prev==current==0. if lo==hi==0. else
                    prev==current==-1. if lo==hi==-1. else
                    lo<=current<f32(hi-EPS))
                if hit:expected.append([r,scene.u(r+8)])
            assert got==expected,(name,prev,current,got,expected,u(log))
            rows.append(dict(name=name,previous=prev,current=(None if math.isnan(current) else current),calls=got))
    return rows

def asm(g,at,s):
    result=subprocess.run(["llvm-mc","-triple=powerpc64-unknown-linux","-show-encoding"],input=s.encode(),stdout=subprocess.PIPE,check=True)
    out=b"".join(bytes(int(x,16) for x in w.split(",")) for w in re.findall(r"encoding: \[(.*?)\]",result.stdout.decode()))
    g.write(at,out)

def actor_controls(g,u,go):
    manager,arr,table,node,spawner,s,wake_s,h,wake_g,replaced,ret,argv,log,watch = range(0x2180000,0x219c000,0x2000)
    ctl=u(u(0xe10a2c)-32756)
    go(0x8d22c0,0,0)
    assert int(g.cmd("p3"),16)==0, "missing argument is raw SID zero"
    ppu_gcontext=u(u(0xe17d38-30276)-32768)
    safe=u(0xe17d38-32524)
    g.word(ppu_gcontext,0)
    g.word(u(safe-32768)+4,0x21a5000)
    g.word(manager+372,table);g.word(manager+384,1);g.word(manager+416,arr)
    g.word(node+12,0);g.word(table+4,0);g.word(wake_s,s);g.word(wake_g,h)
    g.word(s+48,wake_s);g.word(h+48,wake_g);g.word(replaced+48,wake_g);g.word(replaced+56,509)
    g.word(spawner+40,wake_g)
    # Exact spawner name transport only; the original game resolver validates weak ids.
    asm(g,0xc0e60,f"lis 9,{(watch>>16)&0xffff}\n ori 9,9,{watch&65535}\n lwz 10,0(9)\n cmpw 4,10\n lwz 3,4(9)\n beqlr\n li 3,0\n blr\n")
    # Retain 825F0/820D0 and 81FFC's original null/retired guards.
    # Observe 709D10: Actor owner r3, native event id at *r4.
    asm(g,0x709d10,f"lis 9,{(log>>16)&0xffff}\n ori 9,9,{log&65535}\n lwz 10,0(9)\n slwi 11,10,3\n add 11,9,11\n stw 3,4(11)\n lwz 12,0(4)\n stw 12,8(11)\n addi 10,10,1\n stw 10,0(9)\n blr\n")
    HIDE,SHOW=0xf57ba7ff,0x271af020
    results=[]
    # Both keys checked against installed scene lambdas by P602 row/native audit.
    for name,key,game_bind_sid in [("cs-war-cornered-12",0xd94b6c47,0x1a4c5f4a),("cs-teaser-cliffhanger",0x1a4c5f4a,0xd94b6c47)]:
        assert sid(name) in scene.entries
        def preset(scene_generation=301, game_generation=501, scene_entry=True, game_entry=True, manager_present=True):
            g.word(ctl,manager if manager_present else 0)
            g.word(arr,wake_s);g.word(arr+4,301)
            g.word(s+56,scene_generation);g.word(h+56,game_generation)
            g.word(s+44,0);g.word(h+44,0)
            g.word(wake_g,h);g.word(spawner+44,501)
            g.word(table,node if scene_entry else 0);g.word(node+8,key)
            g.word(watch,key);g.word(watch+4,spawner if game_entry else 0)
            g.word(argv,key);g.word(argv+4,key)
            g.word(s+356,0);g.word(s+360,0)
        def invoke(label,pc,args,expected):
            g.word(log,0);go(pc,*args)
            actual=[(u(log+4+8*i),u(log+8+8*i)) for i in range(u(log))]
            assert actual==expected,(name,label,[(hex(a),hex(e)) for a,e in actual],[(hex(a),hex(e)) for a,e in expected])
            results.append(dict(scene=name,test=label,case_sid=f'{key:08X}',calls=[["scene" if a==s else "game" if a==h else "replacement",f"{e:08X}"] for a,e in actual]))
        hide=(ret,1,argv);show=hide;bind=(ret,2,argv)
        preset();invoke("same_name",0x8bba58,hide,[(s,HIDE),(h,HIDE),(h,HIDE)])
        preset(scene_entry=False);invoke("no_scene_actor",0x8bba58,hide,[(h,HIDE)]*2)
        preset(scene_generation=302);invoke("stale_scene_weak",0x8bba58,hide,[(h,HIDE)]*2)
        preset();g.word(s+44,1<<29);invoke("retired_scene_actor",0x8bba58,hide,[(h,HIDE)]*2)
        preset(game_generation=503);invoke("stale_game_weak",0x8bba58,hide,[(s,HIDE)])
        preset();g.word(h+44,1<<29);invoke("retired_game_actor",0x8bba58,hide,[(s,HIDE)])
        preset(manager_present=False);invoke("no_manager",0x8bba58,hide,[(h,HIDE)])
        preset(game_entry=False);invoke("no_game_actor",0x8bba58,hide,[(s,HIDE)])
        preset();invoke("explicit_show_same_name",0x8bb954,show,[(h,SHOW)])
        preset(game_entry=False);invoke("explicit_show_has_only_scene_actor",0x8bb954,show,[])
        preset();g.word(watch,game_bind_sid);g.word(argv,game_bind_sid)
        invoke("bind_distinct_sids",0x8bb2ac,bind,[])
        assert (u(s+356),u(s+360))==(wake_g,501)
        invoke("entry_bound_game",0x8bbb78,(s,),[(h,HIDE)])
        invoke("exit_bound_game",0x8bbff8,(s,),[(h,SHOW)])
        # A name can resolve to a different live weak slot while the
        # old weak object still exists. Original restore follows the
        # stored slot directly, not the current spawner's name mapping.
        next_weak = watch + 0x40
        g.word(next_weak,replaced);g.word(replaced+48,next_weak)
        g.word(spawner+40,next_weak);g.word(spawner+44,509)
        invoke("exit_still_live_old_binding_after_name_reuse",0x8bbff8,(s,),[(h,SHOW)])
        g.word(replaced+48,wake_g)
        g.word(wake_g,replaced);g.word(spawner+40,wake_g)
        invoke("exit_stale_bound_game_with_replacement",0x8bbff8,(s,),[])
        preset(scene_generation=302);invoke("bind_stale_scene",0x8bb2ac,bind,[])
        assert (u(s+356),u(s+360))==(0,0)
        preset();go(0x8bb2ac,*bind);assert u(s+360)==501
        g.word(watch+4,0)
        invoke("bind_absent_game_clears_binding",0x8bb2ac,bind,[])
        assert (u(s+356),u(s+360))==(0,0)
        invoke("no_bound_game_to_restore",0x8bbff8,(s,),[])
    return results

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("scenes", type=Path)
    p.add_argument("part", choices=["rows", "actors"])
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    arg = p.parse_args()
    if not arg.qemu:
        p.error("qemu-system-ppc64 is required")
    if arg.part == "actors" and not shutil.which("llvm-mc"):
        p.error("llvm-mc is required for the receipt observers")
    global scene
    scene = SceneDc(arg.scenes.read_bytes())
    probe = interval_controls if arg.part == "rows" else actor_controls
    print(json.dumps(run(arg.elf, arg.qemu, probe), indent=2))

if __name__ == "__main__":
    main()
