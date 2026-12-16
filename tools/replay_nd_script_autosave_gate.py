#!/usr/bin/env python3
"""BCAS20097 script autosave approval and accepted requests; no game or save I/O."""
import argparse,struct,shutil,json
from hashlib import sha256

# Test only the local installed executable and supplied classified task data.
from pathlib import Path
from replay_nd_message_button import run
from replay_nd_retry_receipt import script_call
TASKS="ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"

def probe(g,u,go):
 tt=u(0xe108e4); st=u(0xe10a44); ssc=u(0xe0ff74)
 auth=u(tt-32748)
 assert auth==0xe1988c and g.read(auth,1)==b'\x01'
 manager=u(tt-32744)
 assert manager==u(ssc-32136)==u(st-32708)
 mode=u(st-32752)
 current=manager+384
 out=0x2470000
 def p(a,v):g.word(a,v&0xffffffff)
 def r(n):return int(g.cmd(f"p{n:x}"),16)
 def bp(a):g.ok(f"Z0,{a:x},4")
 def rm(a):g.ok(f"z0,{a:x},4")
 # Suppress only locks/profiling in this isolated save request queue.
 for pc in (0x9239a0,0x923fbc):
    p(pc,0x4e800020)
 src_slot=u(st-32712)
 case=[]
 def q(which):
    return [u(manager+300+24*which+i*4) for i in range(6)]
 for permit,slot,mode_tag in (
      (0,4,0),(1,-1,0),(1,4,0),(1,7,0),(1,7,0x2FA9F156),(1,0,0)):
    g.write(manager,bytes(0x194))
    p(current,slot);p(mode+7584,mode_tag)
    go(0x7e0d18,permit)
    assert g.read(auth,1)==bytes([permit])
    allowed=bool(permit and slot>=0)
    go(0x7e0ce0)
    assert bool(r(3))==allowed
    bp(0x8c9edc)
    if allowed:
        go(0x13c84c,out,stop_at=0x8c9edc)
        assert (r(3),r(4),r(5),r(6),r(7),r(8))==(manager,1,slot,0,0,0xffffffffffffffff)
    else:
        go(0x13c84c,out)
        assert u(out)==0
    rm(0x8c9edc)
    go(0x13c84c,out)
    accepted=allowed and mode_tag==0
    if accepted:
        assert q(2)[1:5]==[1,slot,0,0xffffffff],q(1)
        assert q(0)[1:5]==[3,0xffffffff,0,0xffffffff],q(0)
    else:
        assert q(2)==q(1)==q(0)==[0]*6,(q(1),q(0))
    case.append(dict(permission=permit,slot=slot,mode=hex(mode_tag),gate=allowed,queue=accepted,
                     reasons=[1,3] if accepted else []))
 # Actual save service completion branch. Its preceding state/operation
 # dispatch is established statically; use a completed job object as input.
 # No user saves are involved. Externally successful status 2 preserves the
 # returned slot; an Other result clears it, independently of profile labels
 # or old task/actor identity. Explicit 8CA24C global reload resets +180.
 select, completed = 0x2471000, 0x2472000
 p(select+12,completed)
 g.write(manager,bytes(0x194))
 go(0x7e0d18,1)
 p(mode+7584,0)
 p(current,-1)
 def publish(status,slot,tail=0x8cae78):
    p(completed+4,status);p(completed+12,slot)
    g.ok(f"P1e={st:016x}")
    g.ok(f"P1f={select:016x}")
    stop = 0x8cac74 if tail==0x8cae78 else 0x8cae00
    bp(stop)
    go(tail,stop_at=stop)
    rm(stop)
    assert u(current)==(slot if status==2 else 0xffffffff)
 publish(2,4)
 go(0x13c84c,out)
 assert q(2)[2]==4
 publish(2,7)
 assert q(2)[2]==4, "already queued reason-1 descriptor keeps its original slot"
 go(0x13c84c,out)
 assert q(2)[2]==7, "an independent later script request samples new selection"
 publish(3,2)
 go(0x13c84c,out)
 assert q(2)[2]==7, "unbound invocation cannot retarget old descriptor"
 publish(2,4,0x8cae90)
 go(0x8ca24c,1,0xffff)
 assert u(current)==0xffffffff and u(src_slot)==0xffffffff
 go(0x7e0ce0)
 assert r(3)==0
 return dict(gate_address=hex(auth),profile_owner=hex(manager),mode_source=hex(mode),selector=hex(src_slot),
             default_permission=1,rows=case,native_selection=["8CAE78 -> 8CBF70: slot 4", "same service state new slot 7",
                                         "old queued slot stays 4 until new request", "completed status 3 -> no selection",
                                         "8CAE90 second completed-job branch also publishes",
                                         "8CA24C -> 8CA1B0 resets slot to -1"],
             source_scope="live global permission and slot, no task or actor weak binding in this native")

if __name__=="__main__":
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument("elf",type=Path);p.add_argument("tasks",type=Path);p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
 a=p.parse_args();b=a.tasks.read_bytes();assert sha256(b).hexdigest()==TASKS
 script_call(b,0xd6a8,"auto-save-game",0)
 print(json.dumps(run(a.elf,a.qemu,probe),indent=2))
