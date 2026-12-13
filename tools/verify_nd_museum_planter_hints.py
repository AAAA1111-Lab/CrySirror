#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check early stick and no-stick takes of both nonmodal planter tutorial rows."""
from pathlib import Path
import argparse,json
from verify_nd_museum_well import read_run,require

def check(before,corner,reminder,expired):
    a,_,n=read_run(before);b,_,m=read_run(corner);c,_,p=read_run(reminder);d,_,q=read_run(expired)
    require(a==b and c==d==a[:-2], 'route inputs do not isolate fix or left-stick input')
    require(all(x['task']=='museum-courtyard-1-lower-balcony' and x['task_chapter']=='museum' for x in [n,m,p,q]),'wrong task')
    require(n['player']==m['player'] and n['hud']['now']==m['hud']['now'],'not a matched fix')
    keys=[x['hud']['shown'] for x in (n,m,p,q)]
    require(keys[0].endswith('None') and keys[1].endswith('Some((3306471218, 255))'),'missing persistent corner card')
    require(keys[2].endswith('Some((3798816303, 255))') and keys[3].endswith('None'),'timed neutral reminder did not expire')
    require('c3430824:83613a82'in m['states'] and all('c3430824:7befef34'in x['states'] for x in [p,q]),'waiting state changed without stick')
    return dict(corner_game_s=m['hud']['now'],reminder_game_s=p['hud']['now'],expired_game_s=q['hud']['now'],genuine_english_keys=['C514BF32','E26D562F'])
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);[ap.add_argument(k,type=Path)for k in ['before','corner','reminder','expired']];args=ap.parse_args()
    print(json.dumps(check(args.before,args.corner,args.reminder,args.expired),indent=2))
