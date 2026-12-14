#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check Museum first guard: positive ordinary Square vs same no-press input.
Only this supported actor/bank/flat-floor branch. No claim of PS3 image parity.
Optional --terminal asserts the reduced terminal-pose handoff (not a ragdoll).
"""
import argparse,json
from pathlib import Path
from verify_nd_museum_well import read_run,require,after

def verify(press,neutral,terminal=False):
    a,e,n=read_run(press); b,f,m=read_run(neutral)
    require(a[:len(b)]==b and a[len(b):]==[dict(frame=14660,down=["z"],pressed=["z"]),dict(frame=14661,down=[])],"changed approach")
    arrival="task change to museum-courtyard-1-start"
    require(after(e,0,arrival)==after(f,0,arrival),"different starting route")
    gate="region enter rs-stealth-kill-training-1"
    near=after(e,0,gate)
    require(near==after(f,0,gate),"different approach to the guard")
    t0=after(e,near,"animate cde4b742 hero-open-bk-rnk-ko-backhand-enter ")
    require(after(e,near,"animate c2003023 npc-open-bk-rnk-ko-backhand-enter ")==t0,"roles not synchronized")
    t1=after(e,t0,"animate cde4b742 hero-open-bk-rnk-ko-backhand ")
    require(after(e,t0,"animate c2003023 npc-open-bk-rnk-ko-backhand ")==t1 and 0.299<=t1-t0<=0.317,"wrong phase change")
    dead=after(e,t1,"task change to museum-courtyard-1-first-guard-dead")
    require(55/30<=dead-t1<=55/30+.033,"wrong impact/task handoff")
    require(any("original damage marker Backhand" in ev and "lethal=true" in ev for ev in n["log"]),"missing lethal marker")
    require(any("npc-death 0xc2003023" in ev for ev in n["log"]),"npc-death not broadcast")
    require(m["task"]=="museum-courtyard-1-start" and n["task"]=="museum-courtyard-1-first-guard-dead","wrong tasks")
    require(not any("open-bk-rnk-ko" in s or "first-guard-dead" in s for _,s in f),"no-input run attacked")
    if terminal:
        with (press/'run.log').open() as fh:
            r=next(json.loads(line) for line in fh if line.startswith('{"output"'))
        parts=r["runtime"]["engine"]["world"]["clients"]["1"]["entities"].values()
        matched=[p["spec"] for p in parts if p["spec"].get("name","").endswith(":npc-courtyard-1") and p["spec"].get("animation",{}).get("layers")]
        require(any(x["name"].startswith("sec-body") for x in matched) and any(x["name"].startswith("sec-head") for x in matched),"receiver not in draw list")
        for p in matched:
            layers=p["animation"]["layers"]
            require(p["visible"] and len(layers)==1 and layers[0]["clip"]=="npc-open-bk-rnk-ko-backhand"
                    and abs(layers[0]["time"]-3.5)<.001 and layers[0]["weight"]==1
                    and not layers[0]["looping"],f"{p['name']}: did not retain authored terminal pose")
    return dict(approach=near,enter=t0,main=t1,task_handoff=dead,terminal_checked=terminal,
                with_square=n['task'],without_square=m['task'],other_script_errors=n['script_errors'])
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("press",type=Path);p.add_argument("neutral",type=Path);p.add_argument("--terminal",action="store_true")
    print(json.dumps(verify(**vars(p.parse_args())),indent=2))
