#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 installed fixed-pipe handles, activation and retirement. No game boot."""
import argparse
import json
from hashlib import sha256
from math import dist
from pathlib import Path
import shutil
from struct import pack, unpack

from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run


TRAIN_HASH = "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc"
MUSEUM_HASH = "9482fa080d0fb05d408ec29c4a3a9b8da23d802ec7310fa09c543bbf72647fe7"
SCRIPT_HASH = "8cc46d4f264862218930028b848135c52e8976c0f4a02ef96169f9c6deaa7c67"
ROWS = [(0xF850AB99, 0x1E744), (0xA4BD48BA, 0x1E714), (0xA398C017, 0x4D844)]


def assets(train, museum, script):
    assert sha256(train.read_bytes()).hexdigest() == TRAIN_HASH
    assert sha256(museum.read_bytes()).hexdigest() == MUSEUM_HASH
    b = script.read_bytes()
    assert sha256(b).hexdigest() == SCRIPT_HASH
    assert unpack(">3I", b[0x31924:0x31930]) == (0x1ED2E0A2, sid("spline-activate"), ROWS[0][0])
    assert unpack(">3I", b[0x31950:0x3195C]) == (0x1ED2E0A2, sid("spline-activate"), ROWS[1][0])
    result = []
    for path, (key, off) in zip((train, train, museum), ROWS):
        obj = PAK(path)
        assert obj.u32(off) == key
        start, n = obj.u32(off + 28), obj.u32(off + 24)
        assert 3 <= n <= 5
        props = obj.u32(off + 20)
        assert obj.text(obj.u32(props+8)) == "fixed-rope"
        assert any(obj.u32(props+12*i)==sid("sound-type") and obj.text(obj.u32(props+12*i+8))=="pipe"
                   for i in range(obj.u32(off+16)))
        result.append((key, off, obj.b[off:off+48], obj.b[start:start+16*n]))
    return result


def probe(g, u, go, rows):
    table = u(u(0xE10680)-32424)
    assert table == u(u(0xE0FF98)-32756) == u(u(0xE0FDC4)-32632)
    assert u(0xDDF5C8) == 0x1661B8
    pool, meta, vert, skill, args, state, out, shim = (
        0x2400000, 0x2412000, 0x2420000, 0x2430000, 0x2440000, 0x2450000, 0x2460000, 0x2008000
    )
    def p(addr, value):g.word(addr,value & 0xFFFFFFFF)
    def r(n):return int(g.cmd(f"p{n:x}"),16)&0xFFFFFFFF
    def run_until(pc, *argv, expect):
        g.ok(f"Z0,{expect:x},4")
        try:go(pc, *argv, stop_at=expect)
        finally:g.ok(f"z0,{expect:x},4")
    def ret(pc,value):
        g.write(pc,pack(">3I",0x3C600000|((value>>16)&0xFFFF),0x60630000|(value&0xFFFF),0x4E800020))
    identity = pack(">8f",0.,0.,0.,0.,0.,0.,0.,1.)
    g.write(table,pack(">Q",len(rows)))
    p(table+8,pool)
    p(table+84,0) # no unrelated registered retirement side effect
    # An installed record with relocated vertices. Only slot allocation
    # indices and the owned controller command are fixture inputs.
    for i, (key,off,blob,points) in enumerate(rows):
        record = meta+i*0x80
        slot = pool+i*224
        g.write(record,blob)
        p(record+28,vert+i*0x100)
        g.write(vert+i*0x100,points)
        p(slot,record)
        p(slot+24,record)
        g.write(slot+16+144,identity) # static or supplied active parent frame
    # Logging and supplying the current lane command are the only
    # replaced producers. The actual original command-owner gate runs.
    for pc in (0x7D0A34,0x9239A0,0x923FBC):
        g.word(pc,0x4E800020)
    ret(0x84A540,0)
    ret(0xD7F30,state)
    p(skill,0xD7F328)
    p(state+16,skill)
    p(state+4,2)
    p(state+8,0)
    g.write(skill+272+16,identity)
    g.write(skill+272+48,identity)
    p(skill+172,0)
    # Call the real spline point evaluator, saving its v2 return to scratch.
    # No synthetic point or interpolation result enters the consumer.
    # Use a distinct saved LR in an owned caller frame.
    g.write(shim,pack(">8I",0xF821FF71,0x7C0802A6,0xF80100A0,
                         0x48000001|((0x33DCC-shim-12)&0x03FFFFFC),
                         0x7C40F9CE,0xE80100A0,0x38210090,0x7C0803A6))
    p(shim+32,0x4E800020)
    def point(path,i):
        g.ok(f"P1f={out:016x}")
        go(shim,path,i)
        return unpack(">4f",g.read(out,16))[:3]
    def activate(key, active):
        p(args,key);p(args+4,int(active))
        go(0x1661B8,out,2,args)
        assert u(out)==1

    tests = []
    for i,(key,off,_,verts) in enumerate(rows):
        slot=pool+i*224
        source=meta+i*0x80
        path=slot+16
        # Initial attach uses the original writer, then crosses to the
        # existing parent binding. 2978C's full parent refresh is not
        # needed here, because the carrier frame is an explicit control.
        run_until(0x67E930,skill,path,expect=0x2978C)
        assert (u(skill+236),u(skill+240))==(i,source)
        q0=unpack(">4f",verts[:16])[:3]
        for enabled in (True,False,True):
            old_bits=g.read(path,8)
            activate(key,enabled)
            bits=int.from_bytes(g.read(path,8),"big")
            assert bits&~(1<<61)==int.from_bytes(old_bits,"big")&~(1<<61)
            assert bool(bits&(1<<61))!=enabled
            go(0x32D84,path)
            assert bool(r(3))==enabled
            go(0x397E8,table,key,0)
            assert r(3)==(path if enabled else 0), "new lookup must obey activation"
            go(0x397E8,table,key,1)
            assert r(3)==path, "management lookup still sees the resident record"
            run_until(0x685CB8,skill,expect=0x685E88)
            assert r(31)==path, "live held update must keep authenticated spline"
            assert (u(skill+236),u(skill+240))==(i,source)
            assert dist(point(path,0),q0)<2e-5
            if i<2:
                t=(0.4,-0.2,0.3)
                g.write(path+144,pack(">8f",*t,0,0,0,0,1))
                measured=point(path,0)
                assert dist(measured,tuple(a+b for a,b in zip(q0,t)))<2e-5
                g.write(path+144,identity)
            tests.append(dict(spline=f"{key:08x}",asset_offset=hex(off),active=enabled,
                              existing_owner=i,new_lookup=enabled))
        # A distinct actual command (uninterruptible type 7) blocks
        # movement at its real gate but does not rewrite the held bind.
        p(state+4,0);p(state+8,7)
        go(0x685CB8,skill)
        assert (u(skill+236),u(skill+240))==(i,source)
        p(state+4,2);p(state+8,0)
        # Actual accepted release cleanup nulls the handle. Not a claim
        # about an input edge: this is the original retirement boundary.
        go(0x67F210,skill)
        assert (u(skill+236),u(skill+240))==(0xFFFFFFFF,0)
        go(0x685CB8,skill)
    # Original retirement, distinct from disabling. The stored lease
    # stops updating even if some other eligible pipe remains.
    held=pool+16
    run_until(0x67E930,skill,held,expect=0x2978C)
    go(0x39D98,table,meta)
    assert (u(pool),u(pool+24))==(0,0)
    go(0x685CB8,skill)
    assert u(skill+240)==meta, "retirement rejects a stale grip; no fallback rebind"
    go(0x397E8,table,ROWS[1][0],0)
    assert r(3)==pool+224+16
    # Controlled slot reuse with the same asset ID and a different
    # object address. No claim to execute unrelated batch registration.
    new_instance=meta+0x300
    g.write(new_instance,g.read(meta,48))
    p(pool,new_instance);p(pool+24,new_instance)
    go(0x397E8,table,ROWS[0][0],0)
    assert r(3)==held
    go(0x685CB8,skill)
    assert u(skill+240)==meta
    run_until(0x67E930,skill,held,expect=0x2978C)
    assert (u(skill+236),u(skill+240))==(0,new_instance)
    run_until(0x685CB8,skill,expect=0x685E88)
    assert r(31)==held
    return {"flags":"1661B8 changes bit 61 only", "existing_update":"685CB8 reaches 685E88 with old slot",
            "script_pause_retains_handle":True, "release_cleanup":"67F210 clears actual handle",
            "retirement":"39D98 clears actual slot, no substitute",
            "same_id_reuse_requires_new_binding":True,
            "rows":tests}


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("elf","train","museum","script"): p.add_argument(n,type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    rows=assets(a.train,a.museum,a.script)
    print(json.dumps(run(a.elf,a.qemu,lambda g,u,e:probe(g,u,e,rows)),indent=2))
