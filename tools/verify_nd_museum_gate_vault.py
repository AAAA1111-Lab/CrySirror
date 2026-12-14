#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the two matched title > Continue runs at the Museum gate.

Supply OLD NEW and replay_nd_museum_gate_vault.py's result. Each player
directory contains prior (save and track hashes), input.json and run.log.
Use 6600 ticks, ND_TRACE_TRAIN_ROUTE=1, ND_TRACE_NPC_PATROL=1,
ND_TRACE_TASK_WINDOW=5580:6600, ND_TRACE_NATIVES=wait-, ND_TRACE_GROUND_ACQUIRE=1.
The original probe supplies the selection only; timing and final placement
are host measurements, not asserted retail timings or actor positions.
"""
import argparse
from hashlib import sha256
import json, math, re
from pathlib import Path
from verify_nd_museum_gate import stage
from verify_nd_museum_well import read_run, require, after
from verify_nd_museum_parallel_ai import states

TRACK = (
    Path(__file__).resolve().parents[1]
    / "crates/crysirror-naughty-dog/tests/data/museum-lower-balcony-gate-cross.json"
)
SAVE = "f00d70671846a3b31640a095459675fee0d6171fc6aa0e583375d6544b860577"
BOUND = re.compile(r"^nd-boundary tick=(\d+) .*?keys=([0-9a-f]+) pos=Some\((\[.*?\])\)")
ROUTE = re.compile(
    r"^nd-entry-patrol t=(\d+\.\d+) actor=e408dd9b route=e5078703 target=(\S+) pos=(\[.*?\])"
)


def collect(folder):
    actions, events, native = read_run(folder)
    save, track = [s.split()[0] for s in (folder / "prior").read_text().splitlines()]
    require(
        save == SAVE and sha256((folder / "input.json").read_bytes()).hexdigest() == track,
        "save/track digest mismatch",
    )
    require(actions == json.loads(TRACK.read_text()), "wrong input")
    milestones = stage(events, native)
    anim = after(events, milestones[-1], "animate fef33443 courtyard-1-vault-2 2.10s")
    require(anim == 93.264 and milestones[-1] == 91.152, "unmatched gate approach")
    flynn = [
        item["transform"]["translation"]
        for key, item in states(folder).items()
        if key.startswith("flynn-heist:") and item["visible"]
    ]
    require(len(flynn) == 1, "missing or duplicate active companion")
    points = {}
    keys = {}
    guard = []
    native_calls = []
    with (folder / "run.log").open() as f:
        for l in f:
            if m := BOUND.match(l):
                t = int(m[1])
                points[t] = json.loads(m[3])
                keys[t] = m[2]
            elif m := ROUTE.match(l):
                guard.append((float(m[1]), m[2], json.loads(m[3])))
            elif l.startswith("[native ") and (
                "f1c86e47, 66003ff0" in l or "f1c86e47, 66003ffc" in l
            ):
                native_calls.append(l.strip())
    require(list(points) == list(range(5580, 6600)), "incomplete integer update trace")
    require([keys[i] for i in (6122, 6123, 6124)] == ["480", "482", "480"], "incorrect Cross edge")
    require(
        math.dist(points[6123], [-116.53571, 12.5, 47.38348]) < 0.001, "unexpected launch point"
    )
    return milestones, events, points, keys, guard, native_calls, flynn[0], native


def verify(old, new, witness):
    data = json.loads(witness.read_text())
    require(
        [(d["mode"], d["dest"]) for d in data]
        == [
            ("observed", 2),
            ("inside", 2),
            ("outside", 2),
            ("forced", 1),
            ("disabled-force", 2),
            ("local", 1),
            ("threshold", 2),
            ("bit5", 1),
        ],
        "incomplete guest alternatives",
    )
    normal = data[0]
    require(
        math.dist(normal["exit"], (-117.752754, 13.506984, 46.815964)) < 0.00002
        and math.dist(normal["stick"], (-0.9037307, 0.0, -0.42810148)) < 0.00001,
        "wrong guest case",
    )
    (
        prior_stages,
        prior_events,
        prior_points,
        prior_keys,
        prior_guard,
        prior_calls,
        prior_flynn,
        baseline,
    ) = collect(old)
    milestones, events, points, keys, guard, calls, flynn, native = collect(new)
    require(prior_stages == milestones and prior_keys == keys, "different prelude or input")
    require(
        prior_calls == calls
        and prior_flynn == flynn
        and len(prior_calls) == 9
        and "1f034da9" in prior_calls[1]
        and "59936094" in prior_calls[5]
        and "268b21f6" in prior_calls[8],
        "Flynn did not reproduce the vault → cover-4 → cover-5 handoff",
    )
    departure = next((k for k in points if prior_points[k] != points[k]), None)
    require(departure == 6124, "state changed outside the original Cross window")
    require(
        after(prior_events, 97.9, "player state run-jump-long at ") == 97.952
        and baseline["player"][0] > normal["exit"][0]
        and not prior_guard,
        "control no longer shows a jump to the same side",
    )
    entry = after(events, 97.9, "player state run^vault at ")
    fall = after(events, entry, "player state vault^fall at ")
    require(entry == 97.952, "not the same Cross")
    lo, hi = 6124, 6599
    far = next((i for i in range(lo, hi + 1) if points[i][0] < normal["exit"][0]), None)
    require(
        far is not None
        and all(
            points[i][0] < normal["exit"][0] and abs(points[i][1] - 10.5) < 0.02
            for i in range(hi - 60, hi + 1)
        ),
        "not grounded for the last second on the lower side",
    )
    require(
        native["player_state"].startswith("idle ")
        and abs(native["player"][1] - 10.5) < 0.02
        and native["player"][0] < normal["exit"][0],
        "no stable lower-side receiver",
    )
    region = after(events, fall, "region enter regionshape-5376")
    landed = after(events, fall, "player state fall-land-medium-idle at ")
    require(
        region < landed and guard and abs(guard[0][0] - region - 0.016) < 1e-6,
        "missing gate trigger/order",
    )
    require(
        [v[1] for j, v in enumerate(guard) if not j or v[1] != guard[j - 1][1]]
        == [f"Some({i})" for i in range(4, 9)],
        "guard #9 did not advance along the new spline",
    )
    hold = max(b[0] - a[0] for a, b in zip(guard, guard[1:]))
    movement = max(math.dist(a[2], b[2]) for a, b in zip(guard, guard[1:]))
    require(3.0 < hold < 3.04 and movement < 0.0241, "broken guard wait or discontinuity")
    actor = states(new)["sec-body-med-01:npc-courtyard-9"]
    require(
        actor["visible"] and math.dist(actor["transform"]["translation"], guard[-1][2]) < 1e-4,
        "guard transform not presented",
    )
    order = "actor=e408dd9b receiver=e0dbd7d6 event=0c14972c wait=0 posted=true"
    with (new / "run.log").open() as stream:
        require(
            sum(l.startswith("nd-patrol-end ") and order in l for l in stream) == 1,
            "missing or duplicate gate notification",
        )
    return {
        "first_far_side_tick": far,
        "first_changed_tick": departure,
        "gate_entered_s": milestones[-1],
        "entry_s": entry,
        "fall_s": fall,
        "control": baseline["player"],
        "candidate": native["player"],
        "state": native["player_state"],
        "trigger_s": region,
        "landed_s": landed,
        "guard_count": len(guard),
        "guard_hold_gap_s": hold,
        "guard_step_max_m": movement,
        "guard_first": guard[:1],
        "guard_last": guard[-1:],
        "flynn": flynn,
        "calls": calls,
    }


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ("old", "new", "witness"):
        p.add_argument(arg, type=Path)
    a = p.parse_args()
    print(json.dumps(verify(a.old, a.new, a.witness), indent=2))
