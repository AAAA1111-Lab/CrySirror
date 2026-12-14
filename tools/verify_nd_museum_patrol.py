#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify terminal NPC patrol messages in a matched Museum Continue.

OLD and NEW should have identical input.json and run.log with
ND_TRACE_TRAIN_ROUTE, ND_TRACE_NPC_PATROL and ND_TRACE_NPC_SPAWN_AI.
WITNESS is the local JSON output of replay_nd_museum_patrol.py.
Only verifies the sequence of messages and downstream task, not timing
equivalence to live retail, player traversal, audio or picture quality.
"""
import argparse
import json
import re
from pathlib import Path

from verify_nd_museum_well import after, read_run, require

OWNER = '16c13068'
FIRST = 'cc659089'
ROUTES = {
    '83ce4d97': ('fb6381da', FIRST, 3.0),
    '035eedf0': ('ffa29c6d', '9c533d96', 0.0),
    '8e8d6b4e': ('fb6381da', '98922021', 0.0),
}
NEXT = 'museum-courtyard-1-traversal-to-upper-balcony'


def verify(old, new, witness):
    prior, old_events, old_native = read_run(old)
    current, events, native = read_run(new)
    require(prior == current, 'different controller inputs')
    require(old_native['task'] == 'museum-courtyard-1-lower-balcony', 'not the blocked branch')
    require(native['script_errors'] == old_native['script_errors'], 'script errors differ')
    observed = set()
    for record in json.loads(witness.read_text()):
        route = record['route'][2:].zfill(8)
        require(record['receiver'] == '0x' + OWNER and record['event'] == '0x' + ROUTES[route][1],
                'retail sender differs')
        require(record['arbitration'] and all(r['selected'] == 31 for r in record['arbitration']),
                'not the patrol skill')
        observed.add((route, record['nav_success']))
    require(observed == {(r, b) for r in ROUTES for b in (False, True)}, 'missing original path')
    spawns = {}
    starts = {}
    deliveries = {}
    with (new / 'run.log').open() as f:
        for line in f:
            if not line.startswith(('nd-entry-patrol ', 'nd-patrol-end ', 'nd-spawn-ai ')):
                continue
            fields = dict(re.findall(r'(\w+)=([^ ]+)', line.strip()))
            who = fields['actor']
            time = float(fields['t'])
            if line.startswith('nd-spawn-ai '):
                if who in ('npc-courtyard-22','npc-courtyard-23'):
                    require(fields['archetype'] == '78195970', 'unexpected archetype')
                    spawns[who] = time
            elif line.startswith('nd-entry-patrol '):
                route = fields['route']
                if route in ROUTES:
                    require(who == ROUTES[route][0], 'wrong route owner')
                    starts.setdefault(route, time)
            elif fields['receiver'] == OWNER:
                event = fields['event']
                require(event not in deliveries and fields['posted'] == 'true', 'missing receiver or duplicate event')
                deliveries[event] = (time, who, float(fields['wait']))
    require(len(spawns) == 2 and len(starts) == 3 and len(deliveries) == 3, 'missing patrol branch')
    for route, (who, event, wait) in ROUTES.items():
        received, sender, delay = deliveries[event]
        require((sender, delay) == (who, wait), 'wrong sender or delay')
        require(starts[route] < received, 'no actual traversal')
    require(starts['8e8d6b4e'] >= deliveries[FIRST][0] + 5 - 1e-5, 'skipped the scripted wait')
    for milestone in ['task change to museum-courtyard-1-lower-balcony',
                      'region enter rgn-low-cover-stealth-kill-1',
                      'animate cb820b4d npc-open-bk-rnk-ko-sleeper ']:
        require(after(events, 0, milestone) == after(old_events, 0, milestone), 'different press or transition')
    reached = after(events, 0, 'task change to ' + NEXT)
    require(reached >= max(t[0] for t in deliveries.values()) + 1 - 1e-5, 'task before both handlers')
    require(not any('region enter rs-kill-intro-dudes-1' in e or
                    'region enter rs-task-complete-courtyard-1-lower-balcony-1' in e
                    for t,e in events if t <= reached), 'alternative region fired')
    return {'spawns': spawns, 'starts': starts, 'deliveries': deliveries, 'next': reached,
            'task': native['task'], 'outstanding': native['script_errors']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('old', 'new', 'witness'):
        parser.add_argument(arg, type=Path)
    print(json.dumps(verify(**vars(parser.parse_args())), indent=2))
