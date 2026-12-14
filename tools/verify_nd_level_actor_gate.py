#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify only the first automatic appearance of the installed museum ladder.

Compare reports from 920 ticks of train-wreck-boxcar-1-wake-up (W 160..274,
all else neutral), e.g. train-wreck-first-wake-to-museum.json, using the
same 16ms tick, original data and fresh profiles. A third report must enter
museum-start itself. No art-group substitution or identifier assumptions.
See replay_nd_level_actor_gate.py for isolated original branch evidence;
the active museum report is a control, not a proof of same-level revival.
Optional --controls arguments, each 220 neutral ticks with fresh profiles:
old and new train-wreck-burning-tree, then old museum-start (the positional
active parameter is new museum-start). Test all eight auto SimpleActors in
train-wreck-c vs their shared-art counterpart in train-wreck-a-fg.
"""

import argparse
import json
from pathlib import Path

LADDER = 'mus-ladder-well:boost-ladder-1'
SEWER = 'museum-sewer-start'


# train-wreck-c-ingame10.pak +24300..24D60. Keys here refer to complete
# art:spawner identities, not mesh names; another active actor owns that art.
MASKED = {
    'train-pas-car-curtain-a:train-pas-car-curtain-a-3',
    'train-pas-car-curtain-b:train-pas-car-curtain-b-1',
    'train-pas-car-curtain-c:train-pas-car-curtain-c-3',
    'train-pas-car-curtain-d:train-pas-car-curtain-d-3',
    'wrk-broken-wires:wrk-broken-wires-2',
    'wrk-exploding-tanker-b:wrk-exploding-tanker-b-1',
    'wrk-exploding-tanker-cap-b:wrk-exploding-tanker-b-cap-1',
    'wrk-passenger-car-seat-f:battlefield-seat-1',
}
ACTIVE_TANKER = 'wrk-exploding-tanker-b:wrk-exploding-tanker-a-1'


def read(path, *, ladder=True):
    with path.open() as f:
        for line in f:
            if line.startswith('{"output":'):
                r = json.loads(line)["runtime"]
                n = r["sessions"][0]["native"]
                w = r["engine"]["world"]
                entities = w["clients"]["1"]["entities"]
                seen = {k: (v['spec']['name'], v['spec']['visible'])
                        for k, v in entities.items()}
                ids = [i for i, (name, _) in seen.items() if name == LADDER]
                if ladder and len(ids) != 1:
                    raise ValueError(f"expected one ladder, found {ids}")
                return n, seen, ids[0] if ladder else None, w["elapsed_ms"]
    raise ValueError(f"no final report in {path}")


def check(old, new, active):
    before, a, i, t = read(old)
    after, b, j, u = read(new)
    control, c, k, _ = read(active)
    for n in (before, after):
        if (n['task'], n['level']) != ('train-wreck-boxcar-1', 'train-wreck-b'):
            raise ValueError("not in the train after wake-up")
        if not any(name == 'level-load-train-wreck-first-1' and scheme == 4
                   and SEWER in shown and SEWER in hidden
                   for name, scheme, shown, hidden in n["load_regions"]):
            raise ValueError("no active train scheme-4 mask")
        if SEWER not in n['packages'] or n['script_errors'] or n['missing_natives'] or n['script_error']:
            raise ValueError("lost preload or script/native error")
    for field in ('packages', 'player', 'states', 'processes', 'load_regions'):
        if before[field] != after[field]:
            raise ValueError(f"unexpected {field} change")
    if i != j or t != u or a[i][1] is not True or b != {**a, i: (LADDER, False)}:
        raise ValueError("expected exactly the cached museum ladder to be hidden at equal elapsed time")
    if (control['task'], control['level']) != ('museum-start', SEWER) or not c[k][1]:
        raise ValueError("ladder not visible in live museum")
    if not any(SEWER in shown and SEWER not in hidden
               for _, _, shown, hidden in control['load_regions']):
        raise ValueError("no explicit active sewer scheme")
    return dict(package_count=len(after['packages']), entity_count=len(b), elapsed_ms=t,
                hidden=[j, LADDER], active_control=[k, LADDER], player=after['player'])


def check_controls(old_train, new_train, old_sewer, new_sewer, new_wake):
    a, b = [read(path, ladder=False) for path in (old_train, new_train)]
    for n, world, _, _ in (a, b):
        if (n['task'], n['level']) != ('train-wreck-burning-tree', 'train-wreck-a-fg'):
            raise ValueError('not at burning tree')
        if n['script_errors'] or n['missing_natives'] or n['script_error']:
            raise ValueError('script error or unbound call in control')
        if not any(name == 'level-load-train-wreck-first-1' and scheme == 3
                   and 'train-wreck-c' in loaded and 'train-wreck-c' in hidden
                   for name, scheme, loaded, hidden in n['load_regions']):
            raise ValueError('no active scheme-3 mask')
        if list(world.values()).count((ACTIVE_TANKER, True)) != 1:
            raise ValueError('missing resident tanker')
    sewer_a, sewer_b = read(old_sewer), read(new_sewer)
    for left, right in [(a, b), (sewer_a, sewer_b)]:
        for field in ('packages', 'player', 'states', 'processes', 'load_regions'):
            if left[0][field] != right[0][field]:
                raise ValueError(f'unexpected {field} change in control')
        if left[3] != right[3]:
            raise ValueError('different control duration')
    if sewer_a[1] != sewer_b[1]:
        raise ValueError('unexpected identity or visibility change in live museum')
    candidates = {i: name for i, (name, shown) in a[1].items() if shown and name in MASKED}
    if len(candidates) != len(MASKED) or set(candidates.values()) != MASKED:
        raise ValueError('missing original train-wreck-c actors')
    if b[1] != {**a[1], **{i: (name, False) for i, name in candidates.items()}}:
        raise ValueError('expected only eight hidden actors in scheme 3')
    same_art = list(read(new_wake)[1].values())
    if any(same_art.count((name, True)) != 1 for name in MASKED):
        raise ValueError('missing active train-wreck-c actors in scheme 4')
    return dict(masked=candidates, shared_art_active=ACTIVE_TANKER,
                active_in_scheme_four=len(MASKED), unchanged_live_sewer=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('old', 'new', 'active'):
        parser.add_argument(key, type=Path)
    parser.add_argument('--controls', nargs=3, type=Path,
                        metavar=('OLD_TREE', 'NEW_TREE', 'OLD_SEWER'))
    args = parser.parse_args()
    try:
        result = check(args.old, args.new, args.active)
        if args.controls:
            result['controls'] = check_controls(*args.controls, args.active, args.new)
        print(json.dumps(result, indent=2))
    except (OSError, ValueError, KeyError, TypeError, IndexError) as error:
        raise SystemExit(f'not qualified: {error}') from None
