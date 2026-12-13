#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare real museum Continue against the retail fixed-edge native witness."""
import argparse,json,math
from pathlib import Path
from verify_nd_museum_well import read_run,require,after
def verify(native,source,body_only,caught):
    w=json.loads(native.read_text())
    require((w['from_edge'],w['to_edge'],w['first_state'],w['next_state'])==(1143,1144,'0x6e8988b8','0x143ce67c'),'wrong native action/destination')
    require(abs(w['next_phase']-.5)<1e-5,'wrong native normalized entry phase')
    a,_,pre=read_run(source);b,e,body=read_run(body_only);c,f,out=read_run(caught)
    require(b==c and b[:len(a)]==a and c[-2:]==[{'frame':20510,'down':['w','c'],'pressed':['w','c']},{'frame':20555,'down':[]}],'ordinary inputs did not match')
    for tag,n in [('start',pre),('body only',body),('catch',out)]:
        require(n['task_chapter']=='museum' and n['task']=='museum-courtyard-1-lower-balcony' and n['script_errors']==pre['script_errors'],tag+': wrong chapter/task or a change in the existing error list')
    require(math.dist(pre['player'],w['front_state_placement']['position'])<.002,'not starting at the validated native contact')
    for events in (e,f):
        t=after(events,300.,'player state edge-cover-left^evade-side-fwd at ')
        after(events,t,'player state edge-cover-left^evade-side-fwd-exit at ')
    t=after(f,t,'player state edge-cover-left-enter-steep at ')
    after(f,t,'player state edge-cover-left at ')
    require(not any(t>320 and v.startswith('player state edge-cover-left-enter-steep at ') for t,v in e),'control also caught')
    require(math.dist(out['player'],w['position'])<.035,'reacquired position differs from native target by over 3.5 cm')
    require(out['player_state'].startswith('edge-cover-left '),'not resting on the new face')
    return dict(initial=pre['player'],no_reacquire=body['player'],native_destination=w['position'],actual=out['player'],state=out['player_state'],existing_guard_errors=out['script_errors'],position_error_metres=math.dist(out['player'],w['position']),scope='same real Continue inputs and task, no claim on next guard, all corners, or PS3 pixels')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('native','source','body_only','caught'):p.add_argument(n,type=Path)
    print(json.dumps(verify(**vars(p.parse_args())),indent=2))
