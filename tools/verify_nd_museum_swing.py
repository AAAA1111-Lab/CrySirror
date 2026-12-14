#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Qualify the sewer overhead-bar crossing with held-forward and neutral controls.

A task notification alone is insufficient: the old player triggered museum-catwalk
in midair, died, then respawned already on top. Use three ordinary Continue traces,
the same unmodified starting save and a held-forward recording run on both builds.
"""
import argparse
import json
from pathlib import Path

from verify_nd_museum_well import after, read_run, require


def check(held, neutral, before):
    a, he, hn = read_run(held)
    b, ne, nn = read_run(neutral)
    c, be, bn = read_run(before)
    require(a == c, 'held-forward recordings differ between releases')
    require([x for x in a if x['frame'] <= 2922] == [x for x in b if x['frame'] <= 2922],
            'neutral control took a different approach')
    require(next(e for e in b if e['frame'] > 2922) == {'frame': 2925, 'down': []},
            'neutral control did not release the stick immediately after takeoff')
    out = {}
    for label, ev, native in [('before', be, bn), ('held', he, hn), ('neutral', ne, nn)]:
        t = after(ev, 0, 'task museum-steam-vault level museum-sewer-storage: player at')
        t = after(ev, t, 'player state ledge-overhead-swing at ')
        start = after(ev, t, 'player state ledge-overhead-swing-jump-long at ')
        flight = after(ev, start, 'player state ledge-overhead-swing-jump^fall at ')
        cross = after(ev, flight, 'task change to museum-catwalk')
        reloads = [v for v,s in ev if v>cross and s=='task change to museum-catwalk']
        out[label]={'release_s': start,'flight_s':flight,'task_s':cross,'reloads':reloads}
        if label=='before':
            require(reloads and not any(s.startswith('player state fall-grab-edge ') for v,s in ev if cross<=v<reloads[0]),
                    'before control no longer demonstrates false-positive task')
        else:
            grip=after(ev, cross, 'player state fall-grab-edge at ')
            settle=after(ev, grip, 'player state ledge-grab at ')
            require(not reloads, 'loaded checkpoint instead of grabbing the ledge')
            require(not any('rs-fall-to-death-wide-1' in s for v,s in ev if v>=cross), 'entered death volume')
            require(native['task']=='museum-catwalk', 'incorrect final task')
            out[label].update(grab_s=grip,settle_s=settle,final_state=native['player_state'],
                              script_warnings=native['script_errors'],unbound=native['missing_natives'])
            if label=='held':
                t=after(ev,settle,'player state ledge-climb-up at ')
                t=after(ev,t,'player state climb-onto-1-75m^idle at ')
                out[label]['walk_on_upper_platform_s']=after(ev,t,'player state run at ')
                require(native['player'][0]>-138.49 and abs(native['player'][1]-11)<0.1,
                        'did not walk on receiving platform')
            else:
                require('grip None#' in native['player_state'], 'neutral hold released')
    return out


if __name__=='__main__':
    p=argparse.ArgumentParser()
    for key in ('held','neutral','before'): p.add_argument(key,type=Path)
    print(json.dumps(check(**vars(p.parse_args())),indent=2))
