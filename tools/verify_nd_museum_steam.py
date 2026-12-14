#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the second (sewer-storage) boost via normal Continue: hold vs tap.

Usage: python3 tools/verify_nd_museum_steam.py HOLD_RUN TAP_RUN [--ascent ASCENT_RUN]
Each directory contains the ordinary input track and a full ND_TRACE_TRAIN_ROUTE log.
Do not silence reported NPC navigation or voice defects; completing the boost is
not evidence for those systems, climbing the dropped ladder, or PS3 visual parity.
"""
import argparse
import json
from pathlib import Path

from verify_nd_museum_well import after, read_run, require


def verify(hold, tap, ascent=None, valve=None, one_press=None):
    a, e, n = read_run(hold)
    b, f, m = read_run(tap)
    require(n['task_chapter'] == m['task_chapter'] == 'museum' and n['task'] == m['task'] == 'museum-steam', 'incorrect task')
    require(len(a) == len(b) and a[:-1] == b[:-1], 'different approach or press')
    require(a[-2].get('pressed') == a[-2].get('down') == ['v'], 'not triangle')
    require(a[-1].get('down') == b[-1].get('down') == [] and a[-1]['frame'] > b[-1]['frame'], 'release duration uncontrolled')
    for track in (e, f):
        t = after(track, 0, 'task change to menu')
        t = after(track, t, 'task change to museum-steam')
        t = after(track, t, 'region enter rgn-boost-2')
        after(track, t, 'animate cde4b742 boost-enter-2-drake ')
    start = after(e, 0, 'animate cde4b742 boost-enter-2-drake ')
    boost = after(e, start, 'animate cde4b742 sewer-boost-2-drake ')
    vault = after(e, start, 'animate 24c51a6b vault-1m-1m ')
    require(start < vault < boost, 'Flynn skipped the vault before the boost')
    require(not any('told to move off the nav mesh' in w for w in n['script_errors']),
            'a scripted walk was discarded')
    for sig in ('animate 24c51a6b sewer-boost-2-flynn ', 'animate 0f763814 boost-2-ladder-1 '):
        require(after(e, boost, sig) == boost, 'actors and ladder did not start together')
    handoff = after(e, boost, 'player cinematic handoff')
    require(after(e, boost, 'animate 24c51a6b sewer-boost-2-flynn-end ') == handoff, 'wrong exit')
    traverse = after(e, handoff, 'animate 24c51a6b flynn-traversal-to-gas-leak ')
    require(not any('sewer-boost-2-' in desc for _, desc in f), 'tap unexpectedly advanced to joint performance')
    require(any(x.startswith('d78c3223@') for x in m['hud']['active']), 'tap did not return to hold prompt')
    result = {'action':'hold triangle', 'entry_s':start, 'flynn_vault_s':vault, 'boost_s':boost, 'drake_control_s':handoff,
            'flynn_traverse_s':traverse, 'actual_warnings':n['script_errors'],
            'unbound_natives':n['missing_natives']}
    if ascent:
        inputs, ev, state = read_run(ascent)
        require(inputs[:len(a)] == a, 'ladder route diverged before handoff')
        require(state['task_chapter'] == 'museum' and state['task'] == 'museum-steam', 'wrong room')
        t = after(ev, handoff, 'animate 0f763814 boost-2-ladder-1 ')
        for event in ('player state run-climb-ledge-grab-close ', 'player state ledge-grab ',
                      'player state climb-up-lh ', 'player state climb-up-rh ',
                      'player state ledge-climb-up ', 'player state run '):
            t = after(ev, t, event)
        x,y,z = state['player']
        require(-152 < x < -148 and 2.8 < y < 3.2 and 86 < z < 93, 'Drake did not reach upper platform')
        result['drake_on_platform_s'] = t
        result['drake_platform'] = state['player']
    require(bool(valve) == bool(one_press), 'valve requires both the press and repeated-press controls')
    if valve and one_press:
        repeated, ve, vn = read_run(valve)
        single, se, sn = read_run(one_press)
        require(repeated[:len(single)] == single and len(repeated)>len(single), 'valve A/B inputs differ before contact')
        require(any(x.get('pressed')==['v'] for x in repeated[len(single):]), 'no further triangle inputs')
        for track in (ve, se):
            t = after(track, 0, 'region enter rs-drake-close-to-steam-1')
            t = after(track, t, 'animate 24c51a6b flynn-steam-warn ')
            t = after(track, t, 'region enter rs-valve-cam-1')
            t = after(track, t, 'region enter regionshape-4163')
            t = after(track, t, 'animate 701155fa valve-turn-1 ')
            require(after(track,t,'animate cde4b742 turn-valve-drake ') == t, 'valve and actor diverged')
        require(sn['task'] == 'museum-steam' and not any('valve-turn-2 ' in s for _,s in se), 'single tap unexpectedly advanced')
        require(any(x.startswith('527ae032@') for x in sn['hud']['active']), 'valve prompt disappeared despite no further input')
        turns=[]
        for i in (1,2,3):
            t = after(ve, turns[-1] if turns else 0, f'animate 701155fa valve-turn-{i} ')
            require(after(ve,t,'animate cde4b742 turn-valve-drake ')==t, 'valve/actor turn out of phase')
            turns.append(t)
        t = after(ve, turns[-1], 'animate cde4b742 exit-valve-drake ')
        handoff = after(ve, t, 'player cinematic handoff')
        require(after(ve, t, 'task change to museum-steam-vault')==handoff, 'missing valve handoff')
        require(vn['task']=='museum-steam-vault', 'wrong task after valve exit')
        after(ve, handoff, 'animate 24c51a6b flynn-traversal-after-gas-leak-01 ')
        result.update(valve_turns_s=turns, valve_checkpoint_s=handoff)
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('hold', type=Path)
    parser.add_argument('tap', type=Path)
    parser.add_argument('--ascent', type=Path, help='same track extended through normal ascent of the dropped ladder')
    parser.add_argument('--valve', type=Path, help='full ordinary route through the three valve turns')
    parser.add_argument('--one-press', type=Path, help='same route but do not repeatedly press triangle at the valve')
    args = parser.parse_args()
    print(json.dumps(verify(args.hold, args.tap, args.ascent, args.valve, args.one_press), indent=2))
