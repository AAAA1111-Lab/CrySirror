#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 script failure vs player death transport and current checkpoint.

Probe bare native slices with the caller's original task/script assets.
No PS3 world, animation, scheduler, camera, pixels or A/V is run.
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
MUSEUM = "19e036f019f280979b5505e7c61059fd96654b43a80f7b77edeb57de244d22e3"
TRAIN = "8cc46d4f264862218930028b848135c52e8976c0f4a02ef96169f9c6deaa7c67"
ROWS = (("museum-belltower-cart",0x67E8,0x108,0x42),
        ("train-wreck-climb",0x7038,0xA8,0x4A),
        ("train-wreck-battle-end",0x3C44,0x14,0x800042),
        ("train-wreck-bench-climb",0x6F54,0x8,0x4A),
        ("train-wreck-bench-climb",0x3E58,0x8,0x4A),
        ("train-wreck-exploding-tanker-b",0x3B60,0x1000,None))


def word(raw, at):
    return struct.unpack_from(">I", raw, at)[0]


def script_call(raw, at, fn, argc):
    code, end = word(raw, at), word(raw, at+4)
    for pc in range(code,end-4,4):
        op,reg,k,_ = raw[pc:pc+4]
        if op == 0x15 and word(raw,end+4*k) == sid(fn):
            assert raw[pc+4] in (0x1B,0x1C) and raw[pc+6] == reg and raw[pc+7] == argc
            return
    raise AssertionError(f"missing original {fn} at {at:x}")


def probe(g,u,go,tasks):
    def put(at,*words):
        g.write(at,struct.pack(f">{len(words)}I",*words))
    def r(n):
        return int(g.cmd(f"p{n:x}"),16)
    def bp(pc):
        g.ok(f"Z0,{pc:x},4")
    def rm(pc):
        g.ok(f"z0,{pc:x},4")

    out, sender, recv, receiver_slot = 0x2400000,0x2401000,0x2402000,0x2403000
    actor_token, hero, player_token, callbacks = 0x2404000,0x2410000,0x2420000,0x2421000
    task, record, cont, graph = 0x2430000,0x2440000,0x2450000,0x2460000
    world_ref, event_frame, log = 0x2470000,0x2480000,0x2490000
    vt=0xD84CE8
    put(recv,vt)
    put(recv+56,73)
    put(recv+64,receiver_slot)
    put(actor_token,recv)
    put(sender+4,recv)
    put(u(u(0xE0FF74)-31908),actor_token,73)
    assert u(u(0xE0FF74)-31908) == u(u(0xE10028)-31576) == 0xFD90E4
    assert u(u(vt+0x68))==0x7E9530
    assert u(u(0xD9AC9C))==0x13F388
    primary=u(u(0xE105A8)-32724)
    put(primary,player_token,53)
    put(player_token,hero)
    put(hero+56,53)

    put(0x7D0A34,0x4E800020)  # isolate diagnostic printing only
    bp(0x825F0)
    go(0x13F388,out,0,0,stop_at=0x825F0)
    receiver=(actor_token<<32)|73
    assert (r(4),r(5))==(0x17EE2AC8,receiver)
    rm(0x825F0)

    bp(0x820D0)
    go(0x673B28,out,0,0,stop_at=0x820D0)
    assert (r(4),r(5))==(0xC8887624,hero)
    put(hero+56,54)
    go(0x673B28,out,0,0)
    assert u(out)==0  # stale primary handle: no kill-player publication
    put(hero+56,53)
    rm(0x820D0)

    # Confirm the separate ordinary death publisher under the gating actor
    # predicates. Stubs supply no camera, and true for the notifying actor;
    # the hazard/animation/effects callbacks are not invoked in this slice.
    put(0x1A28F4,0x4E800020)
    put(callbacks+0x400,0x38600000,0x4E800020,0x38600001,0x4E800020)
    put(callbacks+0x420,callbacks+0x400,0xE17D38,callbacks+0x408,0xE17D38)
    put(callbacks+0x24C,callbacks+0x428,callbacks+0x420)
    put(hero,callbacks)
    bp(0x825F0)
    go(0x1BD7C0,hero,stop_at=0x825F0)
    assert (r(4),r(5))==(0x17EE2AC8,receiver)
    rm(0x825F0)

    # 825F0 resolves the task-manager weak pair before the event tail.
    put(u(u(0xE106F4)-32768),world_ref)
    g.write(event_frame,bytes(0x100))
    bp(0x81FFC)
    for gen,expect in [(73,recv),(72,0),(0,0)]:
        go(0x825F0,out,0x17EE2AC8,(actor_token<<32)|gen,event_frame,
           event_frame,event_frame,event_frame,stop_at=0x81FFC)
        assert r(4)==expect
    rm(0x81FFC)

    toc=u(0xE108E8)
    desc=u(toc-32512)
    g.write(u(toc-32520),b"\x01")
    assert g.read(u(toc-32516),5)==b"Fail\0"
    assert u(u(toc-32508))==0x7E78EC
    # Queue the original Fail descriptor with equal priority 0; resent
    # request while it occupies the slot must not clear the player's word.
    put(desc+16,0)
    put(receiver_slot+4,0)
    put(event_frame,0x17EE2AC8)
    put(hero+6908,0x175)
    go(0x7E8970,sender,event_frame)
    assert u(receiver_slot+4)==desc and u(hero+6908)==0
    put(hero+6908,0x231)
    go(0x7E8970,sender,event_frame)
    assert u(receiver_slot+4)==desc and u(hero+6908)==0x231

    # Verify actual reason 0 (not completion/ordinary load) at the reset
    # producer, then inspect the real owner record operation separately.
    bp(0x7E5058)
    go(0x7E53C8,task,stop_at=0x7E5058)
    assert r(3)==task and r(4)==0 and u(r(5))==0
    rm(0x7E5058)
    for pc in (0x9239A0,0x84A540,0x923FBC,0x7E2684,0x70A3D0):
        put(pc,0x4E800020)
    cases=[]
    for name,at,expected_flags,expected_continue in ROWS:
        x=word(tasks,at)
        assert tasks[x:tasks.index(0,x)].decode()==name
        flags=word(tasks,at+36)
        cp=word(tasks,at+40)
        assert flags==expected_flags
        assert (word(tasks,cp+0x68) if cp else None)==expected_continue
        manager=word(tasks,at+0x40)
        assert word(tasks,manager+4)==sid("TaskManager" if cp else "none")
        g.write(task,tasks[at:at+0x4c])
        put(task+28,record)
        put(task+68,graph)
        g.write(graph,bytes(0x100))
        put(graph+28,graph+0x80)  # empty fallback graph control
        if cp:
            g.write(cont,tasks[cp:cp+0x70])
            put(task+40,cont)
        put(record,2)
        go(0x7E17B8,task)
        assert r(3)==(task if cp else 0)
        go(0x7E27A8,task,0)
        assert u(record)==(2 if flags&0x1000 else 0)
        cases.append([name,f"{at:X}",f"{flags:X}",f"{word(tasks,cp+104):X}" if cp else None,
                      "same checkpoint" if cp else "no self (empty fallback control)",u(record)])
    return {"script_event":"17EE2AC8 to current TaskManager pair",
            "death":["C8887624 to live Player", "conditional death publisher 17EE2AC8 to manager"],
            "original_receiver":"valid weak generation only, request Fail; duplicate refused",
            "reason":0, "checkpoint_rows":cases, "scope":"separate original function controls, no live scene or A/V"}


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("elf","tasks","museum_script","train_script"):
        p.add_argument(name,type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    tasks=a.tasks.read_bytes()
    assert sha256(tasks).hexdigest()==TASKS
    museum=a.museum_script.read_bytes()
    train=a.train_script.read_bytes()
    assert sha256(museum).hexdigest()==MUSEUM and sha256(train).hexdigest()==TRAIN
    script_call(museum,0x1E46C,"task-failed!",0)
    script_call(train,0x14CC8,"task-failed!",0)
    script_call(train,0x15278,"kill-player",0)
    print(json.dumps(run(a.elf,a.qemu,lambda *args:probe(*args,tasks)),indent=2))
