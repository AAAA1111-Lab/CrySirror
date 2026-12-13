#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Cross-check the actual moving-Square Museum route against the retail registry.
Lower-balcony task is already live before the second guard falls. This is
the grounded rear alternative on measured poses, not a positive cover-wall row."""
import argparse,json
from pathlib import Path
from verify_nd_museum_well import after,read_run,require

def verify(old,new,witness):
    a,x,_=read_run(old);b,y,state=read_run(new)
    require(a==b,'different normal button replay')
    for anchor in ['task change to museum-courtyard-1-first-guard-dead','task change to museum-courtyard-1-lower-balcony',
                   'region enter rgn-move-npc-1','region enter rgn-low-cover-stealth-kill-1']:
        require(after(x,0,anchor)==after(y,0,anchor),'different approach: '+anchor)
    entered=after(y,0,'region enter rgn-low-cover-stealth-kill-1')
    old_pair=after(x,entered,'animate cde4b742 hero-open-fw-rnh-haymaker-enter ')
    start=after(y,entered,'animate cde4b742 hero-open-bk-rnk-ko-sleeper-enter ')
    require(start==old_pair==after(y,entered,'animate cb820b4d npc-open-bk-rnk-ko-sleeper-enter '),'wrong press/receiver')
    main=after(y,start,'animate cde4b742 hero-open-bk-rnk-ko-sleeper ')
    require(main==after(y,start,'animate cb820b4d npc-open-bk-rnk-ko-sleeper '),'main roles diverged')
    hit=next(s for s in state['log'] if 'original damage marker Sleeper' in s)
    require('target=cb820b4d lethal=true' in hit and 5.0<=float(hit.split('elapsed=')[1].split()[0])<5.0161,'incorrect animation marker')
    require(any('npc-death 0xcb820b4d, 4 active script listeners' in s for s in state['log']),'missing retail script death message')
    selects=[(item[2],int(item[3],16)>>32) for item in json.loads(witness.read_text()) if item[0]=='select']
    require(selects==[(3,0),(1,0xf4e790)],'did not match original selector with prior Backhand used')
    return dict(prior_pair_receipt='0xf4e790 (Sleeper); category 3 returned a target, no row',region=entered,enter=start,main=main,hit=hit,task=state['task'],unresolved=state['script_errors'])
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('old',type=Path);p.add_argument('new',type=Path);p.add_argument('witness',type=Path)
    print(json.dumps(verify(**vars(p.parse_args())),indent=2))
