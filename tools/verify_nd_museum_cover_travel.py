#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Original action + goal phase witness and public-player A/Bs; no warp."""
import argparse,json,math
from pathlib import Path
from verify_nd_museum_well import read_run,require
def check(native,animation,neutral,positive,negative):
    w=[r for r in json.loads(native.read_text())['scores'] if r['pose']]
    require(len(w)==1 and w[0]['selected_edge']==1143,'wrong fixed feature');p=w[0]['pose']
    require(p['rest_actions']==[[1,0,'0xec72786'],[-1,0,'0x233689c2'],[0,0,'0x17759bc8'],[0,-1,'0x17759bc8']],'PPU selector changed')
    require(p['dispatches']==[[1,'0xec72786','0x7bc6011',3],[-1,'0x233689c2','0x7ab8eecd',3]],'wrong action type/goal')
    goals=json.loads(animation.read_text());require(len(goals)==8 and goals[-2]['next'] is None and goals[-1]['next']=='edge-cover-left','lost original release gate')
    a,e,n=read_run(neutral); result={}
    for d,path,sign in [('d',positive,1),('a',negative,-1)]:
        b,f,m=read_run(path)
        require(a==b[:len(a)] and len(b)==len(a)+2 and b[-2:]==[{'frame':19700,'down':[d],'pressed':[d]},{'frame':19730,'down':[]}],'not a stick-only A/B')
        require(n['task_chapter']==m['task_chapter']=='museum' and n['task']==m['task']=='museum-courtyard-1-lower-balcony','wrong task')
        require(any('player state edge-move-' in s and 'gren-cover-low-' in s for _,s in f),'did not actually present a moving player')
        delta=[m['player'][i]-n['player'][i]for i in range(3)]
        require(.1<sign*delta[0]<2.0 and abs(delta[1])<.06 and abs(delta[2])<.06, f'failed physical {d} step: {delta}')
        require(m['player_state'].startswith('edge-cover-') and 'idle' not in m['player_state'].split()[0],'did not return to cover rest')
        result[d]={'delta_m':delta,'player':m['player'],'state':m['player_state']}
    return {'neutral':n['player'],'ordinary_step':result}
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('native','animation','neutral','positive','negative'):p.add_argument(k,type=Path)
    args=p.parse_args();print(json.dumps(check(**vars(args)),indent=2))
