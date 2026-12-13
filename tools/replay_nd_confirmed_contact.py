#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: compare target-specific contact lookup with aggregate confirmed state.
Names/actor registries are isolated fixtures; contact lookup and native return
conditions run as owner-supplied original PPU code. Not a live PS3 AI trace.
"""
import argparse,json,shutil,struct
from pathlib import Path
from replay_nd_message_button import run
from audit_nd_campaign_tasks import sid
def witness(g,u,call):
    alloc=0x2510000;agent=0x2520000;contacts=0x2530000; player=0x2540000;flynn=0x2550000
    ret=alloc+0x100;args=alloc+0x110
    # Isolate name->actor and name->process lookups only: native 1D2A48
    # still verifies the pointer handle AND its serial number.
    def words(addr,*raw):g.write(addr,struct.pack('>%dI'%len(raw),*raw))
    words(0x84a540,0x38600000,0x4e800020)
    words(0x1e2968,0x3c600252,0x4e800020)
    # Described single process for each named query, zero for the missing one.
    g.word(agent+9828,contacts);g.write(contacts,bytes(0xe0*16+0x20));g.word(player+0x38,14);g.word(flynn+0x38,37)
    routes=[]
    for label,target,own,other,stale,expect in [
        ('nothing',player,0,0,False,False),('other-only',player,1,3,False,False),
        ('target-two',player,2,3,False,False),('target-three',player,3,1,False,True),
        ('stale-handle',player,3,1,True,False),('missing-object',-1,3,3,False,False),
        ('any-other',None,1,3,False,True),('any-none',None,0,2,False,False),
    ]:
        words(0x711028,0x3c600254 if target==player else 0x38600000,0x4e800020)
        for i,obj,gen,status in ((0,player,14,own),(15,flynn,37,other)):
            rec=contacts+16+0xe0*i;cell=alloc+4*i
            g.word(cell,obj);g.word(rec,cell);g.word(rec+4,gen+(i==0 and stale));g.word(rec+16,status)
        words(args,sid('npc-courtyard-3'),sid('player') if target==player else (sid('missing-contact') if target else 0))
        g.word(ret,0xdeadbeef);call(0x227828,ret,2,args)
        result=u(ret);assert result==int(expect),(label,result)
        routes.append(dict(case=label,player_status=own,another_status=other,stale_handle=stale,confirmed=bool(result)))
    return routes
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);a=p.parse_args()
    print(json.dumps(run(a.elf,shutil.which('qemu-system-ppc64'),witness),indent=2))
