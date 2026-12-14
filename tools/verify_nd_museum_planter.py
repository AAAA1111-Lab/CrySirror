#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the retail planter instruction in two physically navigated Museum
takes: a frozen Circle message, then a later fresh Circle and script movement.
Does not treat arriving at the wall as performing a native cover action."""
import argparse,json,math
from pathlib import Path
from verify_nd_museum_well import read_run,require

def verify(frozen,pressed):
    a,e,n=read_run(frozen);b,f,m=read_run(pressed)
    require(a==b[:len(a)] and [{'down':['c'],'pressed':['c']},{'down':[]}]
            ==[{k:v for k,v in x.items() if k!='frame'} for x in b[len(a):]],'not a controlled Circle press')
    require(n['task']==m['task']=='museum-courtyard-1-lower-balcony','wrong chapter location')
    t=next(t for t,s in e if s=='region enter rs-put-player-in-low-cover-1')
    require(t==next(t for t,s in f if s=='region enter rs-put-player-in-low-cover-1'),'different entry times')
    require(n['hud']['shown'].endswith(f'Some(({0x9e52a078}, 255))') and n['hud']['now']==t,'expected original opaque card on stopped gameplay clock')
    require(m['hud']['shown'].endswith('None')and m['hud']['now']>t+5,'Circle did not resume')
    require(math.dist(n['player'],m['player'])>3.5 and math.dist(m['player'],(-103.92,6.01,53.31))<0.8,'scripted move did not reach the authored planter')
    return dict(task=n['task'],region_enter_s=t,waiting_position=n['player'],after_position=m['player'],
                waiting_english_text_key='9E52A078',after_state=m['player_state'],
                original_world_request='E0837C93',scope='modal and move, not native final cover pose')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('frozen',type=Path);p.add_argument('pressed',type=Path);a=p.parse_args()
    print(json.dumps(verify(a.frozen,a.pressed),indent=2))
