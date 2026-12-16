#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 Move/Jump/Climb cue registration, activation and owned retirement.

Accepts caller-owned installed PAK and decoded script/message modules.
Runs original narrow PPC slices in bare RAM. No gameplay, video or render.
"""
import argparse
import hashlib
import json
import shutil
import struct
from pathlib import Path

from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run

ROWS = (
    ("hint-move-player-1", 0x188F0, "HINT_MOVE_PLAYER", None),
    ("hint-jump-1", 0x18BC0, "HINT_X_JUMP", 0x13A28),
    ("hint-climb-1", 0x18EF0, "HINT_X_CLIMB", 0x13AC8),
)
EXPECTED = (
    "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc",
    "8cc46d4f264862218930028b848135c52e8976c0f4a02ef96169f9c6deaa7c67",
    "6ac7e9072304a8570696b4df0c6185b35275bc99dfbd8e08ef8f7464bb4abc90",
)

def reg(g, n):
    return int(g.cmd(f"p{n:x}"), 16)

def f32(raw, at):
    return struct.unpack_from(">f", raw, at)[0]

def parse(pak, script, messages):
    pkg = PAK(pak)
    def word(data, i): return struct.unpack_from(">I", data, i)[0]
    rows = []
    for name, at, message, sender in ROWS:
        assert pkg.u32(at + 0x30) == 0x9711BC65
        assert pkg.text(pkg.u32(at+0x20)) == name
        schema = pkg.u32(at+0x44); props = pkg.u32(schema)
        values = {}
        for i in range(pkg.u32(schema+4)):
            v = pkg.u32(props+8*i+4)
            key, kind, data = pkg.u32(props+8*i), pkg.u16(v), pkg.u32(v+4)
            if kind == 5: val = pkg.text(pkg.u32(data))
            elif kind == 4: val = f32(pkg.b,data)
            elif kind == 1: val = pkg.u32(data)
            else: continue
            values[key] = val
        assert (values[sid("message")],values[sid("message-type")],values[0x624A7B75]) == (
            message,"*hud-hint*","hint-tutorial")
        assert values[0xA044FD86] == 0
        if sender is not None:
            code = word(script,sender)
            pattern = struct.pack(">II",sid("reset"),sid(name))
            start = script.index(pattern,code,code+64)
            assert start in (0x1F0D4,0x1F2CC), (name,hex(start))
        rows.append((name,at,message,sender,values))
    def u(at): return word(messages,at)
    root=u(16)
    native_table=next(u(root+12+8*i) for i in range(u(root+4)) if u(root+8+8*i)==0xa8ffda9e)
    msg_at=next(p for i in range(u(native_table)) if u(p:=u(native_table+4)+i*52)==sid("hint-tutorial"))
    assert msg_at==0x11B0 and u(msg_at+24)==4
    return rows,msg_at

def replay(g, u, go, rows, messages, msg_at):
    manager, packet, component, record = 0xe9baf0,0x2400000,0x2410000,0x2420000
    handle = 0x2430000
    toc=u(0xe0fe78); vtable=u(toc-32756)
    assert u(toc-32760)==manager and vtable==0xd63008
    assert u(u(vtable+0x68))==0xA4990
    assert u(u(vtable+0x74))==0xA4C20
    active = u(u(vtable+0x70))
    g.word(0x158288,0x4e800020) # external script VM cleanup thunk for installed literal callback
    # These samples have no native callback-process property. Isolate
    # the owner/modal receipt, not the unrelated optional SSC send.
    g.word(0x70F848,0x38600000)
    g.word(0x70F84C,0x4E800020)
    g.word(0x820D0,0x4e800020)
    for pc in [0xD45C4,0xA4990,0xA4C20,active]:
        g.ok(f"Z0,{pc:x},4")
    native_row=record+0x800
    g.write(native_row,messages[msg_at:msg_at+52])
    # The row is an installed template; its completion script is outside this
    # slice. It is a literal true, and its resolution thunk is intercepted.
    def configure(slot, row, gen):
        name,_,text,_,props=row
        obj=component+slot*256; token=handle+slot*16; item=record+slot*64
        g.write(obj,bytes(208))
        g.word(obj,vtable);g.word(obj+48,token);g.word(obj+56,gen)
        g.word(token,obj)
        g.word(obj+0x74,sid(text));g.word(obj+0x78,sid(props[sid("message-type")]))
        g.word(obj+0x88,sid(props[0x624A7B75]))
        g.word(obj+0x90,struct.unpack(">I",struct.pack(">f",props[sid("on-timer")]))[0])
        g.word(obj+0x94,struct.unpack(">I",struct.pack(">f",props[sid("display-time-initial")]))[0])
        g.word(obj+0xA0,props[sid("repeat-count")]);g.word(obj+0xAC,0)
        g.write(item,bytes(64))
        g.word(item,native_row);g.word(item+24,sid(text))
        g.word(item+28,sid("*hud-hint*"));g.word(item+32,token);g.word(item+36,gen)
        return obj,token,item
    registrations=[]; resets=[]; activation=[]; retirement=[]
    for i,(name,at,txt,sender,props) in enumerate(rows):
        actor,token,_ = configure(i,rows[i],19)
        g.word(packet+4,actor)
        go(0xA4A50,packet,stop_at=0xD45C4)
        assert reg(g,3)==manager and reg(g,4)==(token<<32)|19
        assert (reg(g,5),reg(g,6),reg(g,7))==(sid("hint-tutorial"),sid(txt),sid("*hud-hint*"))
        registrations.append([name,hex(at),txt,hex(sid(txt)),"hint-tutorial","*hud-hint*","no separate image"])
        # A4E9C dispatches the initial component's original TurnOn. The
        # installed records have on-timer 0 and go directly to +0x70.
        event=packet+0x100
        g.word(event,sid("turn-on"))
        go(0xA4E9C,packet,event,stop_at=active)
        assert reg(g,3)==actor
        # TurnOff itself publishes a request, not an immediate owned-row
        # cancellation; Initial sees +201 and enters the real Off vfunc.
        g.word(event,sid("turn-off"))
        go(0xA5C80,actor,event)
        assert g.read(actor+201,1)==b"\x01"
        go(0xA4EF8,packet,stop_at=0xA4C20)
        assert reg(g,3)==actor
        activation.append([name,"0 on-timer",f"TurnOn -> {active:X}","TurnOff request -> Off on update"])
    # Exact installed Reset sends for Jump/Climb; Move is the other live
    # owner on the same HUD lane. The A4990 boundary is the real Initial
    # re-registration, not an emulated callback.
    for i in (1,2):
        for already_replaced in [False,True]:
            actor,token,item=configure(i,rows[i],31)
            _,_,other=configure(0,rows[0],29)
            g.write(manager,bytes(0x200))
            g.word(manager+44,other);g.word(manager+52,item)
            if already_replaced:
                # Same record name, distinct incarnation in the registered slot.
                # Send the old still-addressable actor's token; its stale pair
                # must not touch the live successor's row.
                replacement=component+0x600
                g.word(replacement+56,32);g.word(token,replacement)
                g.word(item+36,32)
            g.word(packet,sid("reset"))
            go(0xA5C80,actor,packet,stop_at=0xA4990)
            assert reg(g,3)==actor and u(manager+44)==other
            observed=u(manager+52)
            assert observed==(item if already_replaced else 0)
            resets.append([rows[i][0],hex(rows[i][3]),already_replaced,
                           "preserved" if observed else "removed","Move retained","Initial"])
    for i in (1,2):
        actor,_,item=configure(i,rows[i],31)
        _,_,other=configure(0,rows[0],29)
        g.write(manager,bytes(0x200))
        g.word(manager+44,other);g.word(manager+52,item)
        g.word(packet+4,actor)
        go(0xA512C,packet)
        assert u(manager+44)==other and u(manager+52)==0
        retirement.append([rows[i][0],"own row removed","Move retained"])
    return {"scope":"original native control and owned requests, without scene scheduling",
            "registration":registrations,"activation":activation,"reset":resets,"retirement":retirement}

if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("elf","pak","script","messages"):p.add_argument(name,type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    inputs=[a.pak,a.script,a.messages]
    if tuple(hashlib.sha256(x.read_bytes()).hexdigest() for x in inputs)!=EXPECTED:
        p.error("not the selected installed BCAS20097 inputs")
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    script=a.script.read_bytes(); messages=a.messages.read_bytes()
    rows,ms=parse(a.pak,script,messages)
    print(json.dumps(run(a.elf,a.qemu,lambda *q:replay(*q,rows,messages,ms)),indent=2))
