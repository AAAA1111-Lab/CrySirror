#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare one earned courtyard traversal Continue at a retail linked bend.

Arguments: old and new evidence directories (prior sha256, input.json, run.log),
then output of replay_nd_museum_corner.py. Requires ND_TRACE_GRIP, ND_TRACE_TRAIN_ROUTE.
No game data, save edits, alternate spawn, or camera manipulation.
"""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re
from verify_nd_museum_well import after, read_run, require

TASK = 'museum-courtyard-1-traversal-to-upper-balcony'
PREFIX = [1923, 1921, 1914, 1919, 1916, 1917, 922]
GRIP = re.compile(r'^nd-grip tick=(\d+) .*?body: None, edge: (\d+), s: (\S+) .*?anchor=Vec3\(([^)]+)\)')


def extract(folder):
    actions, events, state = read_run(folder)
    initial, track = (row.split()[0] for row in (folder / 'prior').read_text().splitlines())
    require(sha256((folder / 'input.json').read_bytes()).hexdigest() == track, 'wrong action digest')
    require([r['pressed'] for r in actions[:4]] == [['enter']] * 4, 'not Continue')
    require(actions[-2:] == [{'frame': 2045, 'down': ['a']}, {'frame': 2960, 'down': []}], 'not left through bend')
    active = after(events, 0, 'task change to ' + TASK)
    gate = after(events, active, 'region enter rs-drake-close-to-gate-1')
    move = after(events, gate, 'animate fef33443 courtyard-1-to-balcony ')
    idle = after(events, move, 'animate fef33443 courtyard-1-balcony-idle ')
    require(not state['script_errors'] and not state['missing_natives'], 'runtime errors')
    grips, holds, boundary = [], {}, {}
    with (folder / 'run.log').open() as file:
        for line in file:
            if line.startswith('nd-boundary '):
                boundary[int(line.split()[1][5:])] = line.split(' pos=')[-1].strip()
            elif match := GRIP.match(line):
                tick, edge = map(int, match.groups()[:2])
                if not grips or edge != grips[-1][1]:
                    grips.append((tick, edge, list(map(float, match[4].split(',')))))
                holds[tick] = (edge, float(match[3]))
    require([edge for _, edge, _ in grips[:len(PREFIX)]] == PREFIX, 'wrong climb')
    return (initial, track, active, gate, move, idle), grips, holds, boundary


def verify(old, new, witness):
    prior, blocked, holds, old_path = extract(old)
    current, grips, incoming, new_path = extract(new)
    require(prior == current, 'different save, controller or scripted events')
    require(blocked == grips[:len(PREFIX)], 'different climb')
    require(len(blocked) == len(PREFIX) and set(holds.get(t) for t in range(2400, 2960)) == {(922, 0.101664856)}, 'baseline did not stall')
    require(len(grips) > len(PREFIX), 'no corner transfer')
    require(old_path.keys() == new_path.keys() and max(new_path) == 3019, 'unequal runs')
    first = next((t for t in new_path if new_path[t] != old_path[t]), None)
    require(first is not None and grips[len(PREFIX)-1][0] <= first <= grips[len(PREFIX)][0], 'early divergence')
    native = json.loads(witness.read_text())
    require([edge for _, edge, _ in grips[len(PREFIX):]] == [927, 926, 924], 'wrong bend chain')
    errors = {}
    _, actions, _ = read_run(new)
    for i in (len(PREFIX), len(PREFIX) + 2):
        first_hold, source, _ = grips[i - 1]
        tick, receiver, anchor = grips[i]
        require(tick < 2960, 'not a held-left transfer')
        leave = max(t for t, (edge, _) in incoming.items() if edge == source and t < tick)
        require(first_hold < leave and incoming[leave - 1][0] == source, 'not consecutive samples')
        before, at = incoming[leave - 1][1], incoming[leave][1]
        rows = [r for r in native if r['source'] == source and r['receiver'] == receiver
                and not r['hanging']]
        if source == 922:
            require({r.get('rejected') for r in rows} >= {'entry', 'exit', 'floor'},
                    'PPU negatives absent')
        prior_step, = [r for r in rows if r['departure'] == before]
        goal, = [r for r in rows if r['departure'] == at]
        require(prior_step.get('rejected') == 'reach' and goal.get('event') == 'd0435d17'
                and goal['left'] == goal['inside'] == 1, 'PPU decision differs')
        require(prior_step['distance'] > 0.66 >= goal['distance'], 'wrong reach transition')
        start = after(actions, (leave - 1) * 0.016, 'player state climb-in-90-lt at ')
        idle = after(actions, start, 'player state climb-in-90-lt^idle at ')
        require(start <= leave * 0.016 and idle < tick * 0.016, 'wrong turn states')
        errors[receiver] = math.dist(anchor, goal['target'])
        require(errors[receiver] < 1e-4, 'did not acquire retail braced grip')
    return {'initial_sha256': prior[0], 'input_sha256': prior[1], 'first_root_change': first,
            'event_s': list(current[2:]), 'grips': [row[:2] for row in grips], 'anchor_error_m': errors}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for key in ('old', 'new', 'witness'):
        p.add_argument(key, type=Path)
    print(json.dumps(verify(**vars(p.parse_args())), indent=2))
