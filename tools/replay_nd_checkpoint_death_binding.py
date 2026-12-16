#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Installed BCAS20097 manager binding and ordinary Fail entry. No game/A/V."""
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

    def bp(pc):
        g.ok(f"Z0,{pc:x},4")

    def rm(pc):
        g.ok(f"z0,{pc:x},4")

    out, hero, hero_tok, ev = 0x2400000, 0x2410000, 0x2420000, 0x2430000
    mgr, mgr_tok, selected = 0x2440000, 0x2450000, 0x2460000
    task, cont, tmp = 0x2470000, 0x2480000, 0x2490000
    node, mgr_data, argv = 0x24A0000, 0x24B0000, 0x24C0000
    frame, fail_phase, world_ref = 0x24D0000, 0x24E0000, 0x24F0000
    player_slot = u(u(0xE105A8)-32724)
    mtoc = u(0xe108e8)
    raw_clock = u(mtoc-32196)
    assert player_slot == u(mtoc-32192) == 0xF40424
    assert raw_clock == 0xe60238
    put(hero,0xD72488)
    put(hero+56,41)
    put(hero_tok,hero)
    put(player_slot,hero_tok,41)
    put(mgr,0xD84CE8)
    put(mgr+48,mgr_tok)
    put(mgr+56,71)
    put(mgr+76,1)      # 70A00C has already named the process
    put(mgr_tok,mgr)
    put(selected+12,task)
    put(u(u(0xE106F4)-32768),world_ref)
    g.write(frame,bytes(0x100))

    # All pre-dispatch values below come from the native sender.
    rows=[]
    for at in (0x67e8,0x3c44):
        cp=word(tasks,at+0x28)
        mm=word(tasks,at+0x40)
        g.write(task,tasks[at:at+0x4c])
        g.write(cont,tasks[cp:cp+0x70])
        g.write(mgr_data,tasks[mm:mm+0x18])
        put(task+0x28,cont)
        put(task+0x40,mgr_data)
        put(task+0x44,node)
        flags=word(tasks,cp+0x68)
        assert flags&6 and word(tasks,mm+8)&1
        for gen in [41,40]:
            put(player_slot,hero_tok,gen)
            if gen!=41:
                # The native's missing-player branch may consult level
                # residency; zero is the controlled no-residency case.
                put(0xBF7B0,0x38600000,0x4E800020)
            bp(0x825F0)
            go(0x7EB9D8,out,mgr,selected,stop_at=0x825F0)
            assert u(mgr+80)==raw_clock and u(mgr+88)==task
            assert (r(4),r(5),u(r(6)),u(r(6)+12))==(0xFF9959E6,(hero_tok<<32)|gen,mgr,10)
            rm(0x825F0)
            bp(0x81ffc)
            go(0x825F0,out,0xFF9959E6,(hero_tok<<32)|gen,frame,frame,frame,frame,stop_at=0x81ffc)
            assert r(4)==(hero if gen==41 else 0)
            rm(0x81ffc)
            rows.append([hex(at),hex(flags),gen,"delivered receiver" if gen==41 else "stale receiver"])
        # Disabling the continuation capability suppresses the sender.
        put(player_slot,hero_tok,41)
        put(cont+0x68,flags&~6)
        go(0x7EB9D8,out,mgr,selected)
        put(cont+0x68,flags)

        # Real direct FF9959E6 handler in Drake, not a raw write of the receipt.
        put(ev,0xFF9959E6)
        put(ev+0x20,argv)
        g.write(ev+0x24,struct.pack(">H",1))
        put(argv,mgr)
        go(0x5b4538,hero,ev)
        assert (u(hero+0x1a4c),u(hero+0x1a50))==(mgr_tok,71)
        put(mgr+56,72)
        go(0x5b4538,hero,ev)
        assert (u(hero+0x1a4c),u(hero+0x1a50))==(mgr_tok,72)
        put(mgr+56,71)

        # The late continuation entry may send additional mode inputs
        # first (e.g. Museum flags 0x42). Suppress only the external
        # event dispatcher; run its actual argument and one-shot writer.
        put(0x820D0,0x4E800020)
        g.write(mgr+224,b"\0")
        bp(0x7EA748)
        go(0x7EA628,mgr,cont,stop_at=0x7EA748)
        assert (r(4),r(5),u(r(6)),u(r(6)+12))==(0xFF9959E6,hero,mgr,10)
        rm(0x7EA748)
        go(0x7EA628,mgr,cont)
        assert g.read(mgr+224,1)==b"\x01"

    # Prove the actual Fail entry callback, using its controller vtable,
    # rather than the previous probe's isolated parameter getter alone.
    assert u(u(0xD84988+4))==0x7E8D28
    put(fail_phase+4,mgr)
    put(0x15F8AC,0x4e800020)  # suppress only visual registration
    put(0x576398,0x38600001,0x4e800020)  # controlled health predicate for flag matrix
    slot, limit = tmp, tmp + 0x100
    put(mgr+64,slot)
    put(fail_phase,0xD84988)
    put(slot,fail_phase)
    put(mgr+80,raw_clock)
    def reg(n, value):
        g.ok(f"P{n:x}={value:016x}")
    limits=[]
    for flags in ((0,0,0),(0,0,1),(0,1,0),(0,1,1),(1,0,0),(1,0,1),(1,1,0),(1,1,1)):
        g.write(hero+6961,bytes(flags))
        put(mgr+220,0x7f7fffff)
        go(0x7E8D28,fail_phase)
        dwell=struct.unpack(">f",g.read(mgr+220,4))[0]
        ticks=int(300*max(2+2,dwell+1))
        expected=1575 if flags==(1,1,1) else 1275 if flags==(1,0,1) else 1200
        assert ticks==expected,(flags,dwell,ticks)
        limits.append([flags,dwell,ticks])

    # Run the original commit tail's clock stamp through the real vtable
    # callback (break at entry). Slot and clocks are explicit test controls.
    # Its caller has already selected the pending descriptor; no fake damage
    # timestamp or manual write to +20 is used to establish the entry time.
    start_rows=[]
    for entered, flags, terminal in ((53,(0,0,0),1200),(675,(1,0,1),1275),(337,(1,1,1),1575)):
        put(raw_clock+12,entered)
        put(raw_clock+56+12,entered+9000) # independent, must not determine Fail elapsed
        put(slot+20,31)
        put(slot+24,0xdeadbeef)
        for n,value in ((8,0),(11,slot),(28,mgr),(31,slot)):
            reg(n,value)
        bp(0x7E8D28)
        go(0x7097CC,stop_at=0x7E8D28)
        rm(0x7E8D28)
        assert r(3)==fail_phase and u(slot+20)==entered and u(slot+24)==0
        g.write(hero+6961,bytes(flags))
        go(0x7E8D28,fail_phase)
        dwell=struct.unpack(">f",g.read(mgr+220,4))[0]
        put(limit,int(300*max(4,dwell+1)))
        assert u(limit)==terminal
        for elapsed,expected in ((terminal-1,0),(terminal,1)):
            put(raw_clock+12,entered+elapsed)
            go(0x70A0E4,mgr,limit)
            assert r(3)==expected,(entered,terminal,elapsed)
            # Execute the Fail update's actual inlined threshold selection
            # and consumer too. FPRs are the two profiled original getters'
            # values (base 2 and the measured enter-triggered dwell).
            reg(30,u(0xE17D38-29776))
            reg(31,mgr)
            stage_fprs=0x2000a00
            put(stage_fprs,0xc3a30000,0xc3c30004,
                0x48000000 | ((0x7EB808-(stage_fprs+8)) & 0x03fffffc))
            g.write(tmp+0x140,struct.pack(">ff",2.,dwell))
            for pc in (0x7EB84C,0x7EB91C):
                bp(pc)
            go(stage_fprs,tmp+0x140,stop_at=0x7EB91C if expected else 0x7EB84C)
            assert u(0x2020000+136)==terminal
            for pc in (0x7EB84C,0x7EB91C):
                rm(pc)
        start_rows.append(dict(entry=entered,terminal=terminal,prior_tick_rejected=True,
                               native_update_branch=True))
    return dict(scope="function slices; no rendering or scheduler boot",
                early="7EB9D8 -> 825F0 -> weak recipient",late="7EA628 -> 820D0; +224 asserted",
                player="5B4538 -> 57598C; actual FF9959E6 binding/rebinding",
                original_cases=rows,clock=hex(raw_clock),
                phase="D84988+4 -> 7E8D28 -> 7EBF9C",
                fail_controls=limits, phase_stamp= "7097CC -> slot+20 -> 7E8D28",
                phase_terminal_controls=start_rows)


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
    print(json.dumps(run(a.elf,a.qemu,lambda *args:probe(*args,b)),indent=2))
