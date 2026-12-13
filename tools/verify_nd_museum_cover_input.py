#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Paired physical input evidence for Ch.2's second guard. A surviving actor is NOT a successful takedown."""
import argparse,json,re
from pathlib import Path
from verify_nd_museum_well import read_run,after,require

def check(control,actual):
    ca,ce,cn=read_run(control);aa,ae,an=read_run(actual)
    require(ca[:-2]==aa[:-2] and ca[-1]==aa[-1], 'different input prefix/release')
    require(ca[-2]=={'frame':21168,'down':['e'],'pressed':['e']} and aa[-2]=={'frame':21168,'down':['z'],'pressed':['z']},'expected R1 vs Square')
    def data(root,ev,n):
        entry=after(ev,0,'task museum-storage-room level museum-sewer-storage')
        arrive=after(ev,entry,'region enter rgn-low-cover-stealth-kill-1')
        h={};players={}; after_press=[]; sampled=False
        for l in (root/'run.log').open():
            if l.startswith('train-route ') and sampled:
                _,clock,event=l.rstrip().split(' ',2); after_press.append([float(clock),event])
            if not l.startswith('nd-encounter '):continue
            f=int(l.split()[1]);sampled|=f>=21168;m=re.search(r'"npc-courtyard-3", \[([^\]]+)\], ([-\d.]+),',l)
            h[f]=None if not m else {'position':m[1],'hp':float(m[2])}
            players[f]=re.search(r'player=Some\(\[([^\]]+)\]\)',l)[1]
        require(21144 in h and 21168 in h, 'missing trace before action')
        return {'entry':entry,'arrive':arrive,'pre':h[21144],'player_pre':players[21144],'terminal_sample':max(h),'guard_after':h[max(h)],'final_task':n['task'],'state':n['player_state'],'events_after_press':after_press[:35], 'warnings':n['script_errors'],'missing_natives':n['missing_natives']}
    c=data(control,ce,cn);a=data(actual,ae,an)
    require(all(c[k]==a[k] for k in ('entry','arrive','pre','player_pre','warnings')), 'different level or target prior to input')
    return {'input':'E=R1 versus Z=Square; frame 21168 only','r1':c,'square':a}
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('control',type=Path);ap.add_argument('actual',type=Path);a=ap.parse_args();print(json.dumps(check(a.control,a.actual),indent=2))
