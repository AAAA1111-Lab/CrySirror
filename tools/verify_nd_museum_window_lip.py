#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify the second museum storage pipe crossing and ledge Evade against the old cover diversion."""
import argparse
import json
from pathlib import Path
from verify_nd_museum_well import after, pressed, read_run, require


def verify(fixed, before, require_neutral_hold=False):
    a, e, n = read_run(fixed)
    b, f, m = read_run(before)
    require(a == b and pressed(a, 4750) == ['c'], 'not the same physical Circle trial')
    require(n['task_chapter'] == m['task_chapter'] == 'museum', 'wrong chapter')
    common = ['task museum-steam-vault level museum-sewer-storage: player at',
              'task change to museum-catwalk', 'region enter rs-flynn-to-window-1',
              'animate a1a34f3c flynn-traversal-after-gas-leak-02', 'region enter rs-pipe-shimmy-4',
              'player state fall-grab-edge at', 'player state climb-onto-1-75m^run at',
              'region enter rs-hint-circle-drop-edge-1']
    times = []
    for ev in [e, f]:
        t = 0
        route = []
        for sig in common:
            t = after(ev, t, sig)
            route.append(t)
        require(sum(s == 'task change to museum-catwalk' for _, s in ev) == 1,
                'reloaded checkpoint instead of traversing the gap')
        require(not any(s.startswith('region enter rs-fall-to-death-wide-1') for _, s in ev),
                'entered fall/death region')
        times.append(route)
    require(times[0] == times[1], 'route diverged before the key input')
    old = after(f, times[1][-1], 'player state corner-cover-right-enter-close at')
    t = after(e, times[0][-1], 'player state run-ledge-hang-drop at')
    require(t == old, 'different trigger frame')
    hint_off = after(e, t, 'region enter rs-kill-circle-hint-1')
    shimmy = after(e, hint_off, 'region enter rs-pipe-shimmy-1')
    grab = after(e, shimmy, 'player state ledge-grab at')
    require('grip None#499 ' in n['player_state'], 'did not retain the actual outside rail')
    if require_neutral_hold:
        require(a[-1] == {'frame': 4820, 'down': []}, 'stick not neutral before grab')
        require(n['player_state'].startswith('ledge-grab yaw'), 'did not stay in ledge-grab')
        require(not any('player state ledge-overhead-swing' in s for v,s in e if v>=grab),
                'entered overhead swing with no stick')
    return dict(enter_flynn_window=times[0][2],catch=times[0][5],stood=times[0][6],
                circle=t,old_cover=old,hint_off=hint_off,outside_region=shimmy,drop_grip=grab,
                final=n['player_state'],warnings=n['script_errors'],unbound=n['missing_natives'])


if __name__ == '__main__':
    p = argparse.ArgumentParser()
    p.add_argument('fixed',type=Path)
    p.add_argument('before',type=Path)
    p.add_argument('--require-neutral-hold',action='store_true')
    print(json.dumps(verify(**vars(p.parse_args())), indent=2))
