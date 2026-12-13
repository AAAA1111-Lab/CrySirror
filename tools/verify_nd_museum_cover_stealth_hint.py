#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Real Continue regression: target-specific discovery and a nonmodal from-cover hint."""
import argparse,json
from pathlib import Path
from PIL import Image,ImageChops
from verify_nd_museum_well import read_run,require,after

def verify(behind,outer,script,hud):
    runs=[read_run(p)for p in (behind,outer,script,hud)]
    require(all(a==runs[0][0] for a,_,_ in runs),"ordinary inputs differ")
    require(all(n["task"]=="museum-courtyard-1-lower-balcony" and not n["missing_natives"] for _,_,n in runs),"wrong task or missing native")
    require(all(n["script_errors"]==runs[0][2]["script_errors"]for _,_,n in runs),"changed script errors")
    region=[after(e,0,"region enter rgn-low-cover-stealth-kill-1")for _,e,_ in runs]
    require(len(set(region))==1,"different corner/region route")
    request=[]
    for p in (behind,outer,script,hud):
        with (p/"run.log").open() as f:
            request.append(any(s.startswith("[op 0x6603c2f4+5]") and "r[b]=0x2a5ad5fc" in s for s in f))
    require(request==[False,False,True,True],"wrong original controller branch")
    require(all("Some((3418802022, 255))" not in n["hud"]["shown"]for _,_,n in runs[:-1]),"old card unexpectedly visible")
    require("Some((3418802022, 255))" in runs[-1][2]["hud"]["shown"],"new original message not fully visible")
    a,b=(Image.open(p/"state.png").convert("RGB")for p in (script,hud))
    box=ImageChops.difference(a,b).getbbox()
    require(a.size==b.size==(1280,720) and box is not None and box[0]>=250 and box[1]>=540 and box[2]<=1030 and box[3]<=650,"unrelated world change, clock drift, or no rendered glyphs")
    return dict(task=runs[-1][2]["task"],region_s=region[-1],request=request,text="cbc6c766",diff_bounds=box,unbound=0,existing_script_errors=runs[-1][2]["script_errors"],limitation="not proof of Square execution, a console frame or the whole courtyard")
if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    for name in ("behind","outer","script","hud"):ap.add_argument(name,type=Path)
    a=ap.parse_args();print(json.dumps(verify(a.behind,a.outer,a.script,a.hud),indent=2))
