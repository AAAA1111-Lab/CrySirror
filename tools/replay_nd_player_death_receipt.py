#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 Player ordinary Death report to its bound TaskManager.
Offline original function slices; no game, physics, output, or PS3 UI loop.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import struct

from audit_nd_campaign_tasks import sid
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

    out, hero, event, control = 0x2400000, 0x2410000, 0x2420000, 0x2430000
    hero_slot, hero_state, desc = 0x2440000, 0x2441000, 0x2442000
    recv, recv_slot, recv_state, recv_desc = 0x2450000, 0x2451000, 0x2452000, 0x2453000
    recv_token, task, manager, world_ref = 0x2460000, 0x2470000, 0x2480000, 0x2490000
    hero_vt, mgr_vt = 0xD72488, 0xD84CE8
    assert u(u(hero_vt + 0x1c)) == 0x5B4538
    assert u(u(hero_vt + 0x1bc)) == 0x653548  # not 1BD7C0
    assert u(u(hero_vt + 0x1c0)) == 0x5822D4
    assert u(u(mgr_vt + 0x1c)) == 0x7EDB38
    assert u(u(mgr_vt + 0x68)) == 0x7E9530

    put(hero, hero_vt)
    put(hero + 0x40, hero_slot)
    put(hero + 0x1994, control)
    put(control, 0xD74268)
    ko = control + 0x1000
    put(hero + 0x19f8, ko)
    put(ko, 0xD7CF38)
    put(ko + 0xac, hero)
    assert u(u(0xD7CF38 + 0x24)) == 0x6266D4  # real knockout predicate
    assert u(u(0xD74268 + 0x88)) == 0x580AC8  # real zero-initialized descriptor
    put(event, 0xc8887624)
    put(hero_slot, hero_state, 0)
    put(hero_state + 8, desc)
    put(desc + 12, sid("Death"))
    bp(0x5B4B88)
    go(0x5B4538, hero, event, stop_at=0x5B4B88)
    rm(0x5B4B88)
    put(desc + 12, sid("Move"))
    bp(0x5B5E84)
    go(0x5B4538, hero, event, stop_at=0x5B5E84)
    rm(0x5B5E84)

    put(recv, mgr_vt)
    put(recv + 0x30, recv_token)
    put(recv + 0x38, 73)
    put(recv_token, recv)
    put(recv_token+0x44, recv)
    put(recv + 0x40, recv_slot)
    put(recv + 0x58, task)
    # 7EB9D8's FF9959E6 handler writes this pair via the real setter.
    go(0x57598C, hero, recv)
    assert (u(hero+0x1a4c), u(hero+0x1a50)) == (recv_token, 73)
    receiver = (recv_token << 32) | 73
    t = u(0xe105ac)
    g.write(u(t - 32420), b"\x01")  # skip descriptor/name initialization only
    d = u(t - 32412)
    assert u(u(t - 32408)) == 0x580AD4
    assert g.read(u(t - 32416), 6) == b"Death\0"
    put(d + 12, sid("Death"), 0)
    g.write(control + 288, b"\x00")  # zero-initialized ordinary control
    bp(0x825F0)
    go(0x5822D4, hero, stop_at=0x825F0)
    assert u(hero_slot + 4) == d and (r(4), r(5)) == (0x8bf1e45d, receiver)
    rm(0x825F0)
    go(0x5822D4, hero)
    assert u(hero_slot + 4) == d  # equal pending state refused, no second report

    # Native weak dispatch before delivering the report to the manager.
    put(u(u(0xE106F4)-32768), world_ref)
    g.write(event, bytes(0x100))
    put(event, 0x8bf1e45d)
    bp(0x81FFC)
    for gen, expected in [(73, recv), (72, 0), (0, 0)]:
        go(0x825F0, out, 0x8bf1e45d, (recv_token<<32)|gen, event,
           event,event,event,stop_at=0x81FFC)
        assert r(4)==expected
    rm(0x81FFC)

    # Real manager bitfields from installed records. Vary phase, and
    # separately use a bit0-clear abi control of each selected manager row.
    put(recv_state + 8, recv_desc)
    t = u(0xe108e8)
    fail = u(t - 32512)
    g.write(u(t - 32520), b"\x01")
    assert g.read(u(t-32516),5)==b"Fail\0"
    put(fail + 12, sid("Fail"), 0)
    # Original Fail handler uses 575744, which sees no primary in this slice.
    result=[]
    for at in (0x67e8, 0x3c44):
        mr=word(tasks,at+0x40)
        flags=word(tasks,mr+8)
        assert word(tasks,mr+4)==sid("TaskManager") and flags == 1
        g.write(task,tasks[at:at+0x4c])
        g.write(manager,tasks[mr:mr+0x18])
        put(task+0x40,manager)
        for phase, f, expect in (
            (None, flags, True), ("Active", flags, True),
            ("Fail", flags, False), ("Ready", flags, False), ("Active", flags & ~1, False),
        ):
            put(recv_slot,recv_state if phase else 0,0)
            if phase:
                put(recv_desc+12,sid(phase))
            put(manager+8,f)
            go(0x7EDB38,recv,event)
            assert u(recv_slot+4)==(fail if expect else 0), (hex(at),phase,f,expect)
            result.append([f"{at:x}",phase,f,expect])
        # Contrast script Fail: direct 17EE2AC8 from P614 has no +8/Active gate.
        put(recv_slot,recv_state,0)
        put(event,0x17ee2ac8)
        put(recv_desc+12,sid("Ready"))
        put(manager+8,0)
        go(0x7E8970,recv_token+0x40,event)
        assert u(recv_slot+4)==fail
        put(event,0x8bf1e45d)
    # Actual Fail-entry parameter and terminal clock, without calling the
    # update's rendering code. No live Player produces the default case.
    assert u(u(mgr_vt+0x88))==0x7EBF9C
    assert u(u(mgr_vt+0x98))==0x7E7748
    assert u(u(mgr_vt+0x9c))==0x7E775C
    assert [u(t+o) for o in (-32760,-32616,-32344,-32184)] == [
        0x40000000, 0x3f800000, 0x43960000, 0x40500000,
    ]
    go(0x7EBF9C,recv)
    assert u(recv+220)==0x40000000
    clock, threshold = 0x24A0000, 0x24B0000
    put(recv+80,clock)
    put(threshold,1200)  # 7EB578: 300 * max(2+2, 2+1)
    for entry, elapsed, expected in [(51,1199,0),(51,1200,1),(675,1199,0),(675,1200,1)]:
        put(recv_slot+0x14,entry)
        put(clock+0xc,entry+elapsed)
        go(0x70A0E4,recv,threshold)
        assert r(3)==expected
    # Controlled extension only: provide a valid real primary weak pair
    # and the "player down" predicate as one; do not model its physics.
    player_token=world_ref+0x80
    put(player_token,hero)
    put(hero+56,81)
    put(u(u(0xe105a8)-32724),player_token,81)
    put(0x576398,0x38600001,0x4e800020)
    g.write(hero+6961,b"\x01\x01\x01")
    go(0x7EBF9C,recv)
    assert u(recv+220)==0x40880000  # 3.25 + 1.0
    put(threshold,1575)  # 7EB578: 300 * max(2+2, 4.25+1)
    put(recv_slot+0x14,53)
    for elapsed, expected in [(1574,0),(1575,1)]:
        put(clock+0xc,53+elapsed)
        go(0x70A0E4,recv,threshold)
        assert r(3)==expected
    return {"scope":"original function slices only","PlayerEvent": "C8887624 (already Death rejected)",
            "ordinary_accepted_state": "5822D4 -> 709014 -> 8BF1E45D",
            "binding": "57598C binds Player weak manager from FF9959E6; revalidated by 825F0",
            "manager": "7EDB38 -> 7E9708 -> 7E9530",
            "installed_rows_and_controls":result,
            "terminal_control":"default 1200 ticks since Fail phase entry, not player input or damage; controlled extended flags: 1575 ticks"}


if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path)
    p.add_argument("tasks",type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    b=a.tasks.read_bytes()
    assert sha256(b).hexdigest() == TASKS
    print(json.dumps(run(a.elf,a.qemu,lambda *args:probe(*args,b)),indent=2))
