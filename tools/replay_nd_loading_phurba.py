#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 task preparation, setting publication and pre-RSX phurba quad.
Runs bounded original PPU entries only; no game, media, SPU job or GPU.
Inputs are caller-owned, hash-pinned original data (not redistributed).
"""
from pathlib import Path
import argparse
import hashlib
import json
import shutil
import struct

from replay_nd_continue_label import TASK_SHA, entries
from replay_nd_menu_text import u32
from replay_nd_message_button import run
from audit_nd_campaign_tasks import sid


ATLAS_HASH = "b211871fa791eed1cf1a7942a6d4611b0744036c784281d97e0374ae882c9715"
TILES = 32
SIZE = 128
CASES = (
    ("snow-opening-climb", 0x7038, True),
    ("museum-start", 0x65D4, True),
    ("museum-tower", 0x6A48, True),
    ("chapter-one-story-film-preparation", 0x71B4, True),
    ("intro-film-preparation", 0x7168, True),
    ("menu-special-prepare-bit", 0xC9E0, True),
    ("autosave-dialog", 0xC948, False),
    ("weather-side-task", 0x6FA0, False),
    ("level-request-side-task", 0x6FEC, False),
)


def f32(v):
    return struct.unpack(">f",struct.pack(">f",v))[0]


def putf(g, at, value):
    g.write(at,struct.pack(">f",value))


def fs(g, at, n):
    return list(struct.unpack(">"+"f"*n,g.read(at,n*4)))


def branch(from_,to):
    return 0x48000000 | ((to-from_)&0x03fffffc)


def prepare(g, u, go, raw, atlas):
    assert hashlib.sha256(raw).hexdigest()==TASK_SHA
    assert hashlib.sha256(atlas).hexdigest()==ATLAS_HASH
    assert atlas[:4]==b"DDS " and atlas[84:88]==b"DXT1"
    assert struct.unpack_from("<II",atlas,12)==(SIZE,SIZE*TILES)
    base, controller, wrapper, tex, result = 0x2300000,0x2420000,0x2440000,0x2460000,0x2480000
    end,root=u32(raw,8),u32(raw,16)
    symbols={u32(raw,root+8+8*i):u32(raw,root+12+8*i) for i in range(u32(raw,root+4))}
    graph=symbols[sid("*task-graph*")]
    actual={s for _,ch in entries(raw,u32(raw,graph)) for _,s in entries(raw,u32(raw,ch+24))}
    blob=bytearray(raw[:end])
    for i in range(u32(raw,end)):
        p=u32(raw,end+4+4*i)
        value=u32(raw,p)
        assert 0<value<end
        struct.pack_into(">I",blob,p,base+value)
    for i in range(0,len(blob),1024):
        g.write(base+i,blob[i:i+1024])

    toc, task_toc, boot_toc = u(0xE0FEAC),u(0xE108E0),u(0xE0FDAC)
    clk=u(toc-32768)+236
    transmission=u(toc-32756)+0x560
    rect_scale=u(toc-32732)+12
    source=u(toc-32736)
    assert source==u(boot_toc-0x7A00)==0xE1C708
    state=u(toc-32656)
    assert state==u(task_toc-32628)==0xE7B144
    assert u(u(u(task_toc-32760)+4))==0x7DF94C
    assert u(u(u(task_toc-32760)+8))==0x7DFD2C
    tick_size, cutoff, threshold, weight = (fs(g,toc-k,1)[0] for k in [32764,32752,32744,32720])
    assert (tick_size,cutoff,threshold,weight)==(f32(1./300),f32(.95),f32(.01),20.)

    # Keep original prep start/retire calls and C6170. Replace only
    # unrelated world/scheduler/log transports and intercept the RSX
    # draw itself after the actual argument computation, before output.
    original_release_request = u(0x87F94)
    for native in [0x15F8AC,0x15EF90,0x7E3DE8,0xBAB60,0x87F94,0x62CCC8,0x464C0]:
        g.word(native,0x4E800020)
    scratch=0x2020200
    g.word(0x7301A0,branch(0x7301A0,scratch))
    for i,n in enumerate(range(3,8)):
        g.word(scratch+4*i,0x90000000|(n<<21)|(16<<16)|4*i)
    for i,n in enumerate(range(1,6)):
        g.word(scratch+20+4*i,0xD0000000|(n<<21)|(16<<16)|(20+4*i))
    g.word(scratch+40,0x4E800020)
    g.ok(f"P10={result:016x}")
    g.word(source,tex)
    g.word(controller+4,wrapper)
    def now(tick):
        g.word(clk,tick)
    def gate():
        return list(g.read(state,1))+fs(g,state+4,2)
    def fresh():
        g.write(state,b"\0"*12)
        g.word(u(task_toc-32768),0)
    def arm(row,tick):
        g.word(wrapper+88,base+row)
        now(tick)
        go(0x7DF94C,controller)
    def stop(tick):
        now(tick)
        go(0x7DFD2C,controller)
    def sample(tick, transmitted, vertical=1.):
        now(tick);putf(g,transmission,transmitted);putf(g,rect_scale,vertical)
        g.write(result,b"\0"*40)
        go(0xC6170,state)
        draw=struct.unpack(">IIIII",g.read(result,20))
        uv=fs(g,result+20,5)
        return None if draw[0]==0 else (draw,uv)

    receipts=[]
    for name,row,enabled in CASES:
        assert row in actual
        m=u32(raw,row+64)
        qualifying=bool(u32(raw,row+40) or (m and u32(raw,m+12)) or u32(raw,row+36)&0x800)
        assert qualifying==enabled
        fresh();arm(row,3000)
        expected=[1,15.,1000010.] if enabled else [0,0.,0.]
        assert gate()==expected and bool(g.read(controller+16,1)[0])==enabled
        stop(3299)
        got=gate()
        assert got==([0,f32(f32(f32(3299)*tick_size)+10000.),1000010.] if enabled else [0,0.,0.])
        receipts.append([name,hex(row),enabled,expected[1:],got[1:]])

    fresh();arm(0x7038,3000)
    samples=[]
    for tick,transmitted,vertical in [(4499,0.,1.),(4500,0.,1.),(4501,0.,1.),
        (4504,0.,1.),(4596,0.,1.),(4700,0.04,1.),(4799,0.051,1.),
        (4800,.05,1.),(4801,.049,1.),(4801,.049,1.25),(5010,.02,1.)]:
        got=sample(tick,transmitted,vertical)
        age=f32(f32(f32(tick)*tick_size)-15.)
        black=f32(1.-f32(transmitted))
        strength=f32(min(age,1.)*f32(f32(black-cutoff)*weight))
        show=age>=0 and black>=cutoff and strength>=threshold
        assert bool(got)==show,(tick,transmitted,age,black,strength,got)
        if show:
            draw,uv=got
            frame=int(f32(f32(age%1.)*TILES))
            assert draw==(tex+16,1030,520,SIZE,int(vertical*SIZE)),(draw,vertical)
            assert uv[:4]==[frame/TILES,0.,1./TILES,1.] and abs(uv[4]-strength)<1e-6
            samples.append([tick,transmitted,vertical,frame,round(uv[4],7)])
        else:
            samples.append([tick,transmitted,vertical,None,None])

    late=sample(4800,0.)
    assert late is not None
    stop(4800)
    assert gate()==[0,15.,17.]
    assert sample(5100,0.) is not None and sample(5101,0.) is None
    assert sample(4899,0.1) is None
    fresh();arm(0x65D4,3000);stop(3300)
    assert gate()==[0,10011.,1000010.] and sample(4800,0.) is None
    # Repeated raw enable is idempotent; don’t translate repeated
    # pending polling into a fresh 5-second countdown.
    fresh();arm(0x65D4,3000);now(3600);go(0xC62E8,state,1)
    assert gate()==[1,15.,1000010.]
    stop(4500)
    assert gate()==[0,15.,16.]
    # Test the independently owned blackout request. Stop original preparation
    # right after its actual call (not a world load). Observe the original
    # 87C24 branches at the numeric-setting service boundary.
    ca_toc=u(0xE0FE38)
    assert u(ca_toc-32704)==transmission
    assert u(ca_toc-32728)-44==transmission
    tick_mode0,tick_mode1=u(ca_toc-32768),u(ca_toc-32764)
    assert u(0x7DFE80)==0x4B8A7DA5
    request_log_code=0x20A0200
    # Stubs for 15F824 and 15F934. Record only the exact fade transmitter
    # destination. Other camera/postprocess requests are not inspected.
    def log_call(native, where, dest, value, opcode, owner):
        g.word(native,branch(native,where))
        words=[0x3D4000EB,0x614A0650,0x7C005040|(dest<<16),
            0x4082001C,0x81400000|(value<<16),0x91500028,
            0x9000002C|(opcode<<21)|(16<<16),0x90000030|(owner<<21)|(16<<16),
            0xD0300034,0x90700038,0x4E800020]
        for i,w in enumerate(words):
            g.word(where+i*4,w)
    log_call(0x15F824,request_log_code,3,4,5,7)
    log_call(0x15F934,request_log_code+64,4,5,6,3)
    g.ok("Z0,7dfe84,4")
    handle=wrapper+0x200
    owner=wrapper+0x400
    g.word(handle,owner)
    g.word(owner+56,0x735)
    def shade(row, before, live, gen):
        putf(g,tick_mode0,before);putf(g,tick_mode1,live)
        g.word(wrapper+88,base+row)
        g.word(wrapper+0x30,handle)
        g.word(wrapper+0x38,gen)
        g.write(result+40,bytes(20))
        go(0x7DFE08,controller,stop_at=0x7DFE84)
        return (fs(g,result+40,1)[0],u(result+44),u(result+48),fs(g,result+52,1)[0])
    request_rows=[]
    for name,row,live_a,live_b,gen in [
        ("snow-bound",0x7038,0.,0.,0x735),
        ("snow-stale",0x7038,0.,0.,0x734),
        ("museum-bound",0x65D4,0.,0.,0x735),
        ("museum-alt",0x65D4,0.,1.,0x735),
        ("coded-film-bound",0x71B4,0.,0.,0x735)]:
        value,cmd,who,duration=shade(row,live_a,live_b,gen)
        assert cmd==152,(name,value,cmd,who,duration)
        if live_a < live_b:
            assert (value,who,duration)==(f32(.001),owner,1.), (name,value,duration,who)
        else:
            assert value==0. and who==(owner if gen==0x735 else 0) and duration==1.,(name,value,who,duration)
        request_rows.append([name,hex(row),value,cmd,hex(who),duration])
    g.ok("Z0,7dfe9c,4")
    for row in [0xC9E0,0xC948,0x6FA0,0x6FEC]:
        g.word(wrapper+88,base+row)
        g.write(result+40,bytes(20))
        go(0x7DFE08,controller,stop_at=0x7DFE9C)
        assert u(result+44)==0,hex(row)
    # Same fade service during actual component retirement. Observe
    # marshaled target and opcode before any scheduler consumes it.
    g.word(0x87F94,original_release_request)
    fade_release=[]
    for name,row,before,live in [("snow-bound",0x7038,0.,0.),
        ("museum-bound",0x65D4,0.,0.),("museum-alt",0x65D4,0.,1.),
        ("menu-arm-only",0xC9E0,0.,0.)]:
        fresh();arm(row,3000)
        putf(g,tick_mode0,before);putf(g,tick_mode1,live)
        g.write(result+40,bytes(20))
        stop(4800)
        value,cmd,setting,duration=fs(g,result+40,1)[0],u(result+44),u(result+48),fs(g,result+52,1)[0]
        assert cmd==(0 if row==0xC9E0 else 150),(name,value,cmd,setting,duration)
        if cmd:
            assert (value,setting,duration)==((f32(.001),0x4C3F0C43,1.) if live>before else (0.,0x104F4069,1.))
            fade_release.append([name,hex(row),value,cmd,hex(setting),duration])
    # A submitted setting is not the value consumed by C6170. Replay the
    # actual original main-CPU consumer with a controlled finished job row.
    # Detached, unpublished and stale rows leave the previous scalar alone.
    # The harness does not run or synthesize a positive SPU job.
    for native in [0x916450,0x9169A0,0x91642C,0x15E0B8]:
        g.word(native,0x4E800020)
    store, rows, record, value = 0x2482000,0x2483000,0x2484000,0x2485000
    def apply_setting(published, current_row, current_owner, sample_value):
        g.write(store,bytes(320))
        g.write(record,bytes(64))
        g.word(store+260,int(published));g.word(store+268,rows)
        g.word(rows,record);g.word(rows+4,transmission);g.word(rows+8,153)
        g.word(rows+12,6 if current_row else 7)
        g.word(record,handle);g.word(record+4,0x735 if current_owner else 0x734)
        g.word(record+12,transmission);g.word(record+16,153)
        g.word(record+28,value);g.write(record+48,bytes([4, 0x40]))
        g.word(record+56,6)
        putf(g,value,sample_value);putf(g,transmission,.6)
        go(0x15ECB0,store,0)
        native=fs(g,transmission,1)[0]
        expected=sample_value if published and current_row and current_owner else .6
        assert native==f32(expected),(published,current_row,current_owner,native)
        return [published,current_row,current_owner,round(native,7)]
    finished=[apply_setting(*case) for case in [(False,True,True,0.),
        (True,False,True,0.),(True,True,False,0.),(True,True,True,0.),
        (True,True,True,.049)]]
    return {"scope":"original preparation lifecycle, numeric-setting requests and controlled receipt consumer, logical quad before RSX",
            "atlas_sha256":ATLAS_HASH,"preparation":receipts,"draw":samples,
            "blackout_requests_152":request_rows,"retire_requests_150":fade_release,
            "controlled_finished_settings_consumer":finished,
            "release":["early cancels upcoming display","inclusive late end +1s",
                       "result hidden immediately if screen lightens","redundant raw enable keeps original start"]}


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path)
    p.add_argument("tasks",type=Path)
    p.add_argument("dds",type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    if not a.qemu:p.error("qemu-system-ppc64 is required")
    print(json.dumps(run(a.elf,a.qemu,lambda g,u,go:prepare(g,u,go,a.tasks.read_bytes(),
                                                          a.dds.read_bytes())),indent=2))
