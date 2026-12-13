#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Prove the independently recorded native selection/phase, and real player entry,
idle and authored tutorial progress. Does not equate a stick event to lateral travel."""
from pathlib import Path
import argparse,json,math
from verify_nd_museum_well import read_run,require,after

def check(native,neutral,stick):
    data=json.loads(native.read_text())
    winners=[r for r in data['scores'] if r['score']<1e30]
    require(len(winners)==1 and len(data['scores'])==58,'incomplete stationary chooser')
    row=winners[0];pose=row['pose']
    require(row['name']=='EdgeEnterLeft' and row['selected_edge']==1143 and pose['reference']=='run^slide-3-5^cover-low-l','wrong feature/phase reference')
    require(abs(pose['phase']-.51923096)<1e-6 and int(pose['queued_state'],16)==0x9b49db47,'wrong original state/phase')
    a,e,n=read_run(neutral); b,f,m=read_run(stick)
    require(n['task_chapter']==m['task_chapter']=='museum' and n['task']==m['task']=='museum-courtyard-1-lower-balcony','wrong checkpoint')
    require(a==b[:len(a)] and [x.get('down') for x in b[len(a):]]==[['d'],[]],'stick is not the only input difference')
    require([x.get('pressed') for x in a if x['frame']>=19380 and x.get('pressed')]==[['c']],'extra cover press')
    prefix='player state edge-cover-left-enter-far at '; idle='player state edge-cover-left at '
    entry=after(e,0,prefix);settle=after(e,entry,idle)
    require(after(f,0,prefix)==entry and after(f,entry,idle)==settle,'routes enter differently')
    require(abs(entry-305.376)<.001 and abs(settle-306.064)<.001,'incorrect player clip start/end')
    require(any(s.startswith(prefix) and pose['reference'] in s for _,s in e),'reference motion not active')
    require(any(s.startswith(idle) and 'nw-cover-low-idle-l' in s for _,s in e),'base body did not crouch')
    require(math.dist(n['player'],pose['target'])<.04 and math.dist(n['player'],m['player'])<.01,'input control or native target changed')
    require('c3430824:7befef34' in n['states'] and 'c3430824:83613a82' in m['states'],'retail neutral/move tutorial states indistinguishable')
    return dict(feature=row['selected_edge'],native_request=pose['queued_state'],native_ref=pose['reference'],
                native_phase=pose['phase'],actual_enter=entry,actual_crouch=settle,waiting_state='7befef34',stick_state='83613a82')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('native',type=Path);p.add_argument('neutral',type=Path);p.add_argument('stick',type=Path);a=p.parse_args()
    print(json.dumps(check(a.native,a.neutral,a.stick),indent=2))
