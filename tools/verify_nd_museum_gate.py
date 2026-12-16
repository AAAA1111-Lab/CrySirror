#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check matching Continue -> Museum gate runs and isolated original patrol witnesses.

Each run has input.json, run.log and prior (hashes of initial profile and input).
Both runs need ND_TRACE_{NPC_SPAWN_AI,TRAIN_ROUTE}; enable ND_TRACE_NPC_PATROL
and ND_TRACE_NATIVES= on the candidate. Obtain gate and orders separately with
replay_nd_museum_patrol.py --gate and --orders [--starts]. Witnesses are
original skill/mailbox controls, not a live retail navigation or timing oracle.
"""
import argparse
import json
import math
import re
from pathlib import Path

from verify_nd_museum_parallel_ai import states
from verify_nd_museum_well import after, read_run, require

ROUTES = {
    "dc476026": ("6", "717593d2", "7c36b50b"),
    "d8867d91": ("7", "f1e533b5", "fca6156c"),
    "e408dd9b": ("9", "e844a1da", "e5078703"),
}
SIX, SEVEN, NINE = ROUTES
GATE = "museum-courtyard-1-gate"


def original(path, which):
    expect = {values[which] for values in ROUTES.values()}
    table = {}
    for record in json.loads(path.read_text()):
        route = record["route"][2:].zfill(8)
        require(
            record["arbitration"] and all(k["selected"] == 31 for k in record["arbitration"]),
            "unexpected skill",
        )
        points = []
        events = []
        for g in record["goals"]:
            points.append(int(g["segment"] + g["fraction"]))
            if g["event"] != "0x0":
                require(g["receiver"] == "0xe0dbd7d6" and g["pid"] == "0x341", "wrong mailbox")
                events.append((g["event"][2:].zfill(8), g["delay"]))
        table[route, record["nav_success"]] = (points, events)
    require(set(table) == {(r, b) for r in expect for b in (False, True)}, "witness incomplete")
    require(all(table[r, False] == table[r, True] for r in expect), "nav controls differ")
    return {r: table[r, True] for r in expect}


def stage(events, native, end_task=GATE):
    t = 0.0
    order = [
        "task change to menu",
        "task change to museum-courtyard-1-traversal-to-upper-balcony",
        "task change to museum-courtyard-1-upper-balcony",
        "task change to museum-courtyard-1-pre-gate",
        "region enter rs-setup-courtyard-1-scenario-1",
        "animate 20723adf up",
        "camera a217b0ea",
        "animate 20723adf down",
        'camera release Some("a217b0ea")',
        "task change to " + GATE,
    ]
    times = []
    for prefix in order:
        t = after(events, t, prefix)
        times.append(t)
    require(native["task"] == end_task, "different end task")
    require(
        not native["missing_natives"]
        and not native["script_errors"]
        and not native["script_error"],
        "script errors or missing natives",
    )
    return times


def spawned(path):
    result = {}
    for line in (path / "run.log").open():
        if not line.startswith("nd-spawn-ai "):
            continue
        for who, (name, *_) in ROUTES.items():
            if " actor=npc-courtyard-" + name + " " not in line:
                continue
            m = re.search(r"t=([0-9.]+).*?archetype=78195970 .*?Some\((\[[^]]+\])", line)
            require(m is not None and who not in result, "wrong spawn")
            result[who] = (float(m[1]), json.loads(m[2]))
    require(set(result) == ROUTES.keys(), "missing live actor")
    return result


def verify(old, new, gate, orders):
    before, prior, baseline = read_run(old)
    actual, events, native = read_run(new)
    require(before == actual, "controller inputs changed")
    digests = [[r.split()[0] for r in (p / "prior").read_text().splitlines()] for p in (old, new)]
    require(len(digests[0]) == 2 and digests[0] == digests[1], "different saves or input")
    times = stage(events, native)
    require(times == stage(prior, baseline), "player scenario timing changed")
    live = spawned(new)
    require(live == spawned(old), "different spawn")
    goals = original(gate, 1) | original(orders, 2)
    positions = {who: p for who, (_, p) in live.items()}
    counts = dict.fromkeys(ROUTES, 0)
    peaks = dict.fromkeys(ROUTES, 0.0)
    targets = {r: [] for r in goals}
    notices = {who: [] for who in ROUTES}
    starts = {}
    for line in (new / "run.log").open():
        if not line.startswith(("nd-entry-patrol ", "nd-patrol-end ")):
            continue
        fields = dict(re.findall(r"(\w+)=([^ ]+)", line.strip()))
        who = fields["actor"]
        if who not in ROUTES:
            continue
        t = float(fields["t"])
        require(t >= live[who][0], "before spawn")
        if "route" in fields:
            route = fields["route"]
            require(route in ROUTES[who][1:], "wrong route owner")
            starts.setdefault(route, t)
            xyz = json.loads(line.split("pos=")[-1])
            step = math.dist(positions[who], xyz)
            peaks[who] = max(peaks[who], step)
            require(step <= 1.5 * 0.016 + 0.0001, f"{who}: discontinuity at {t}: {step}")
            counts[who] += 1
            positions[who] = xyz
            if fields["target"] != "None":
                index = int(fields["target"][5:-1])
                if targets[route][-1:] != [index]:
                    targets[route].append(index)
        else:
            require(fields["receiver"] == "e0dbd7d6", "unexpected notification recipient")
            notices[who].append((fields["event"], float(fields["wait"]), fields["posted"], t))
    old_world, world = states(old), states(new)
    for who, (name, first, second) in ROUTES.items():
        entity = "sec-body-med-01:npc-courtyard-" + name
        require(
            entity in old_world and entity in world and world[entity]["visible"], "missing guard"
        )
        prior_xyz = old_world[entity]["transform"]["translation"]
        final_xyz = world[entity]["transform"]["translation"]
        require(math.dist(prior_xyz, live[who][1]) < 0.001, "not the stalled baseline")
        require(
            math.dist(final_xyz, positions[who]) < 0.001 and math.dist(prior_xyz, final_xyz) > 1.0,
            "actor motion did not reach the scene",
        )
        require(targets[first] == goals[first][0], "initial route differs")
        require(targets[second] == goals[second][0][: len(targets[second])], "continuation differs")
        expected = goals[first][1] + (goals[second][1] if who == SIX else [])
        require([(e, w) for e, w, _, _ in notices[who]] == expected, "notifications differ")
        for event, _, posted, _ in notices[who]:
            require(
                (posted == "true") == (event in ("fc87c2d0", "26ce6738")), "wrong receiver state"
            )
    trigger = notices[SIX][2][3]
    require(all(starts[ROUTES[key][2]] >= trigger for key in (SIX, SEVEN)), "order before trigger")
    # Corresponding retail ss-museum.bin +1DA7C, +1DAAC, +1DA6C, +1C96C.
    # These are actual script calls, not just existence of a handler.
    remaining = iter(
        [
            "Some((e0dbd7d6, 660044fc)): (set-boolean [59936094, 0000ffff, f1c86e47])",
            "Some((e0dbd7d6, 660044fc)): (npc-set-patrol-route [dc476026, 7c36b50b, ffffffff])",
            "Some((e0dbd7d6, 660044fc)): (npc-set-patrol-route [d8867d91, fca6156c, ffffffff])",
            "Some((e0dbd7d6, 660044fc)): (set-int32 [26ce6738, 00000001, ffb75566])",
            "Some((e0dbd7d6, 660044fc)): (set-boolean [e2fee9dd, 0000ffff, f1c86e47])",
            "Some((f1c86e47, 66003ff0)): (wait-npc-move-to [c85d3d2f,",
        ]
    )
    calls = []
    target = next(remaining)
    for line in (new / "run.log").open():
        if line.startswith("[native ") and target in line:
            calls.append(float(line.split("]")[0].split()[1]))
            target = next(remaining, None)
            if target is None:
                break
    require(target is None, f"missing handler call: {target}")
    return dict(
        handler_times=calls,
        scenario_times=times,
        steps=counts,
        max_step=peaks,
        starts=starts,
        targets=targets,
        notices=notices,
        positions=positions,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("old", "new", "gate", "orders"):
        parser.add_argument(arg, type=Path)
    print(json.dumps(verify(**vars(parser.parse_args())), indent=2))
