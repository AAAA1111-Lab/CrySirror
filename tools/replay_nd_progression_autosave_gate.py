#!/usr/bin/env python3
"""BCAS20097 ordinary task-start autosave predicate and queue; no game/save I/O."""
import argparse,struct,shutil,json
from hashlib import sha256
from pathlib import Path
from replay_nd_message_button import run
from audit_nd_campaign_tasks import sid
TASKS="ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"
ROWS=[
 ("museum","museum-courtyard-1-start",0x679c,True),
 ("museum","museum-courtyard-1-first-guard-dead",0x6918,False),
 ("museum","museum-courtyard-1-start-ai",0x6ae0,False),
 ("train-wreck-first","train-wreck-climb",0x7038,True),
 ("train-wreck-first","train-wreck-burning-tree",0x6d8c,True),
 ("train-wreck","train-wreck-burning-tree",0x3bac,False),
 ("train-wreck-first","movie-intro-flashback-flynn",0x711c,False),
]

def w(raw, at):
 return struct.unpack_from(">I",raw,at)[0]

def verify_original_graph(raw):
 def table(p):
    rows=w(raw,p); start=w(raw,p+4)
    assert 0<=rows<4096
    return {w(raw,start+i*8):w(raw,start+i*8+4) for i in range(rows)}
 root=w(raw,0x10)
 index={w(raw,root+8+i*8):w(raw,root+12+i*8) for i in range(w(raw,root+4))}
 graph=index[sid("*task-graph*")]
 nodes=table(w(raw,graph))
 for chapter,name,pos,_ in ROWS:
    node=nodes[sid(chapter)]
    assert table(w(raw,node+0x18))[sid(name)]==pos
 adjacency=[("museum","museum-courtyard-1-start","museum-courtyard-1-first-guard-dead"),
            ("train-wreck-first","movie-intro-flashback-flynn","train-wreck-burning-tree"),
            ("train-wreck","train-wreck-treadmill","train-wreck-burning-tree")]
 for chapter,old,new in adjacency:
    node=nodes[sid(chapter)]
    head=w(raw,node+0x1c); count=w(raw,head); edges=w(raw,head+4)
    assert (sid(old),sid(new)) in [struct.unpack_from(">II",raw,edges+8*i) for i in range(count)]
 return adjacency

def probe(g,u,go,b):
 toc=u(0xe108e4); save=u(toc-32744); perm=u(toc-32748)
 st=u(0xe10a44); mode=u(st-32752); current=save+384
 assert save==0x1024ca0 and perm==0xe1988c
 frame=u(toc-32768)
 task,cont,record,manager,saved_phase,ctxt=(0x2470000,0x2480000,0x2490000,0x24a0000,0x24b0000,0x24c0000)
 def p(a,v):g.word(a,v&0xffffffff)
 def r(n):return int(g.cmd(f"p{n:x}"),16)
 def bp(a):g.ok(f"Z0,{a:x},4")
 def rm(a):g.ok(f"z0,{a:x},4")
 def reg(n,v):g.ok(f"P{n:x}={v:016x}")
 def text(ptr):return b[ptr:b.index(0,ptr)].decode() if ptr else ""
 # Task registry, initial player scene, and profiling are not the branch
 # under test. The original record entry and save queue instructions run.
 for pc in (0x7e0dbc,0x7e8518,0x621860,0x576428,0x7ebf4c,0x9239a0,0x923fbc):
    p(pc,0x4e800020)
 def load(at):
    c=w(b,at+0x28)
    g.write(task,b[at:at+0x4c])
    if c:
        g.write(cont,b[c:c+0x70])
        p(task+0x28,cont)
    p(task+0x1c,record)
    p(task+0x44,ctxt)
    g.write(ctxt,bytes(0x100));p(ctxt+0x1c,ctxt+0x80)
    g.write(record,bytes(0x100))
    return c,w(b,at+0x24),w(b,c+0x68) if c else 0
 rows=[]
 for chapter,name,at,can_save in ROWS:
    assert text(w(b,at))==name,(name,hex(at),text(w(b,at)))
    for permission,slot,disc in [(1,4,0),(0,4,0),(1,-1,0),(1,7,0x2fa9f156),(1,7,0)]:
        cp,flags,cap=load(at)
        assert can_save==bool(cp and cap&6 and not flags&1)
        g.write(save,bytes(0x194))
        p(current,slot); p(mode+7584,disc)
        go(0x7e0d18,permission)
        p(record,1)
        p(frame+68,0x195)
        allowed=can_save and permission and slot>=0
        if not cp or not cap&6:stop=0x7e64a8
        elif flags&1:stop=0x7e66e8
        elif not allowed:stop=0x7e66c0
        else:stop=0x8c9edc
        bp(stop)
        go(0x7e63b0,task,stop_at=stop)
        rm(stop)
        assert u(record)==2 and u(record+32)==0x195,(name,hex(stop))
        if allowed:
            assert (r(3),r(4),r(5),r(6),r(7),r(8))==(save,1,slot,0,0,0xffffffffffffffff)
            # Run the actual queue call again with exact captured registers.
            go(0x8c9edc,save,1,slot,0,0,0xffffffffffffffff)
        assert u(save+352)==(1 if allowed and not disc else 0)
        if allowed and not disc:
            assert u(save+356)==slot
        assert u(save+304)==0,"ordinary task start has no explicit-script reason-3"
        rows.append(dict(chapter=chapter,row=name,asset=hex(at),flags=hex(flags),continue_flags=hex(cap),
                         permission=permission,slot=slot,mode=hex(disc),requested=bool(allowed and not disc)))
 # Independently stop the ordinary Death terminal at its true reset dispatch.
 # It has not started a new task at this point and must not create a save.
 load(0x679c)
 g.write(save,bytes(0x194));p(current,4);p(mode+7584,0);go(0x7e0d18,1)
 p(record,2);p(manager+88,task); reg(31,manager);reg(30,u(0xe17d38-29776))
 bp(0x7e5058);go(0x7eb93c,stop_at=0x7e5058);rm(0x7e5058)
 assert (r(3),r(4))==(task,0) and u(save+352)==u(save+304)==0
 # The unported New Game menu state 10 is not the ordinary
 # progression route. Exercise the original title function, inputs
 # controlled, stopping before the native save service does I/O.
 title,page=0x24d0000,0x24e0000
 g.write(title,bytes(0x1400))
 p(title+1096,page);p(title+1460,10)
 title_selection=[]
 for seed,keep_bonus,kind in [(-1,0,1),(-1,1,2),(7,0,3)]:
    p(title+1512,seed)
    g.write(title+1516,bytes([keep_bonus]))
    bp(0x8c9edc)
    go(0x436e28,title,0,stop_at=0x8c9edc)
    assert (r(3),r(4),r(5),r(6),r(7),r(8))==(save,1,12,0,kind,seed&0xffffffffffffffff)
    rm(0x8c9edc)
    title_selection.append(dict(state=10,chapter_seed=seed,keep_bonus=keep_bonus,reason=1,option=kind))
 p(save+252,2)
 bp(0x436ea4);go(0x436e28,title,1,stop_at=0x436ea4);rm(0x436ea4)
 assert u(title+1460)==10, "busy save creation must not continue title flow"
 p(save+252,0);p(save+268,2)
 bp(0x8c89a8);go(0x436e28,title,1,stop_at=0x8c89a8);rm(0x8c89a8)
 assert r(3)==save+376, "success services the selected profile descriptor"
 return {"title_first_destination":{"requests":title_selection,"busy_stays_state_10":True,
                                    "success_reads_selected_descriptor":True},
         "task_start":"7E63B0 -> 7E6488 -> 7E66A0 -> 7E685C -> 8C9EDC(reason1)",
         "record_before_save":2,"saved_stamp_before_save":0x195,
         "fail_boundary":"7EB93C -> 7E5058(reason0), no queue before reset dispatch",
         "rows":rows}

if __name__=="__main__":
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument("elf",type=Path);p.add_argument("tasks",type=Path);p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
 a=p.parse_args();b=a.tasks.read_bytes();assert sha256(b).hexdigest()==TASKS
 adjacency=verify_original_graph(b)
 result=run(a.elf,a.qemu,lambda *args:probe(*args,b))
 result["verified_original_edges"]=adjacency
 print(json.dumps(result,indent=2))
