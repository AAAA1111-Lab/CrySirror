#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare two normal Museum runs with identical input. The old, missed event
and absent actors are controls; renderer entity visibility is not visibility in
every camera frame. No gameplay or saves are injected."""
import argparse
import json
import math
from pathlib import Path
from verify_nd_museum_well import read_run, require

def states(path):
    with (path/'run.log').open() as f:
        output=next(json.loads(s) for s in f if s.startswith('{"output"'))
    scene=output['runtime']['engine']['world']['clients']['1']['entities']
    return {v['spec']['name']:v['spec'] for v in scene.values()}

def verify(old,new):
    a,e,baseline=read_run(old)
    b,f,actual=read_run(new)
    require(a==b, 'different physical input')
    require(baseline['task']==actual['task']=='museum-courtyard-1-lower-balcony','wrong progression anchor')
    for stamp in ['task change to museum-courtyard-1-first-guard-dead','animate cde4b742 spotting-tower-drake ',
                  'animate 6dc8a0b3 spotting-tower-flynn ','animate 6dc8a0b3 courtyard-1-vault-1 ']:
        left=[t for t,s in e if s.startswith(stamp)]
        require(left and left==[t for t,s in f if s.startswith(stamp)], 'foreground anchor changed: '+stamp)
    require([p['task']for p in baseline['parallel_task_scripts']]==['museum-courtyard-1-start-ai'],'wrong before AI controller')
    require([p['task']for p in actual['parallel_task_scripts']]==['museum-courtyard-1-lower-balcony-ai'],'wrong after AI controller')
    for msg in ['native event 0x20970115 to 0xdc9c9854','native event 0x188efa1c to 0xdc9c9854']:
        require(msg in baseline['log'] and msg not in actual['log'],'not the lost target regression: '+msg)
    require(any('SPAWNING DUDES 22 & 23' in s for s in actual['log'])and 'print: STARTING MOVE!' in actual['log'],'retail start and move code must execute')
    pre,post=states(old),states(new); names={}
    for npc in [3,22,23]:
        tag=f':npc-courtyard-{npc}'
        pieces=[name for name in post if name.endswith(tag) and name.startswith(('sec-body-','sec-head-'))]
        require(len(pieces)==2 and all(not pre[n]['visible'] and post[n]['visible'] for n in pieces), f'body/head visibility {npc}')
        name=next(n for n in pieces if n.startswith('sec-body-'))
        start=pre[name]['transform']['translation']; end=post[name]['transform']['translation']
        names[npc]=dict(parts=pieces,old_placement=start,new_placement=end,displacement_m=math.dist(start,end))
    require(names[3]['displacement_m']>2,'guard 3 failed to move to original order target')
    return dict(phase=actual['task'],old_ai=baseline['parallel_task_scripts'],new_ai=actual['parallel_task_scripts'],
                actor_state=names,retained_script_errors=actual['script_errors'],
                scope='ordinary input and original script reactions; not full balcony completion or camera visibility')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('old',type=Path);p.add_argument('new',type=Path);a=p.parse_args()
    print(json.dumps(verify(a.old,a.new),indent=2))
