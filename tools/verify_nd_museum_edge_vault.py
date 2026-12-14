#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify a paired Continue over the upper courtyard balcony edge.

Usage: python3 tools/verify_nd_museum_edge_vault.py OLD NEW WITNESS
Each folder: prior SHA-256 manifest (copied profile and input), input.json,
run.log with ND_TRACE_TRAIN_ROUTE, ND_TRACE_GRIP and ND_TRACE_TASK_WINDOW=1000:3540.
Witness: output of replay_nd_museum_edge_vault.py. Does not accept merely
starting the upper-balcony task (both runs do so before this move).
"""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
from verify_nd_museum_corner import GRIP, PREFIX, TASK
from verify_nd_museum_well import after, read_run, require

UPPER = "museum-courtyard-1-upper-balcony"
TRACK = (
    Path(__file__).resolve().parents[1]
    / "crates/crysirror-naughty-dog/tests/data/museum-continue-upper-edge-vault.json"
)


def extract(folder):
    actions, events, native = read_run(folder)
    save, track = (
        line.split()[0] for line in (folder / "prior").read_text().splitlines()
    )
    require(
        sha256((folder / "input.json").read_bytes()).hexdigest() == track,
        "incorrect action digest",
    )
    require(
        actions == json.loads(TRACK.read_text()), "incorrect Continue/Cross sequence"
    )
    require(
        not native["script_errors"] and not native["missing_natives"],
        "script/native error",
    )
    begin = after(events, 0, "task change to " + TASK)
    upper = after(events, begin, "task change to " + UPPER)
    require(native["task"] == UPPER and upper < 50.384, "not the matched rail")
    holds, path, order = {}, {}, []
    with (folder / "run.log").open() as f:
        for line in f:
            if line.startswith("nd-boundary "):
                path[int(line.split()[1][5:])] = line.split(" pos=")[-1].strip()
            elif match := GRIP.match(line):
                tick, edge = map(int, match.groups()[:2])
                anchor = list(map(float, match[4].split(",")))
                holds[tick] = (edge, float(match[3]), anchor)
                if not order or order[-1][1] != edge:
                    order.append((tick, edge))
    require(
        [edge for _, edge in order] == PREFIX + [927, 926, 924, 1636, 1635],
        "different climb",
    )
    require(
        max(path) == 3539 and set(range(3150, 3540)).issubset(path), "incomplete run"
    )
    return (save, track, begin, upper, order), holds, path, events, native


def verify(old, new, witness):
    decisions = json.loads(witness.read_text())
    require(
        [(r["btn"], r["hanging"], r["collapse"], r["ok"]) for r in decisions]
        == [
            (0, 0, 0, "0x0"),
            (32, 0, 0, "0xf75990"),
            (32, 1, 0, "0xf75870"),
            (32, 0, 1, "0x0"),
        ],
        "wrong original dispatch",
    )
    ref = decisions[1]
    prior, before, path, _, _ = extract(old)
    current, after_grip, changed, events, native = extract(new)
    require(prior == current, "different save, track, task or climb")
    require(
        path.keys() == changed.keys()
        and next((k for k in path if path[k] != changed[k]), None) == 3151,
        "unmatched pre-press history",
    )
    hold = before[3150]
    require(
        hold == after_grip[3150]
        and hold[0] == 1635
        and math.dist(hold[2], ref["entry"][0][:3]) < 0.00001,
        "different press anchor",
    )
    require(
        all(before.get(i) == hold for i in range(3150, 3540)), "old player was not held"
    )
    require(max(after_grip) == 3150, "still hanging")
    t = prior[3]
    times = {}
    for label in (
        "player state edge^vault ",
        "player state vault^run ",
        "player state run ",
        "region enter rs-walk-out-1",
        "region enter rgn-vox-guards-spotted-1",
        "player state idle ",
    ):
        t = after(events, t, label)
        times[label.strip()] = t
    require(times["player state edge^vault"] == 50.384, "missed Cross edge")
    require(
        native["player_state"].startswith("idle ")
        and "grip - fall 0.00" in native["player_state"],
        "not standing",
    )
    x, y, _ = native["player"]
    require(
        x < ref["exit"][0][0] - 5 and abs(y - 12.5) < 0.002,
        "did not walk clear on floor",
    )
    return dict(
        prior_sha256=prior[0],
        input_sha256=prior[1],
        press=hold,
        first_changed=3151,
        times=times,
        final=native["player"],
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("old", "new", "witness"):
        parser.add_argument(name, type=Path)
    print(json.dumps(verify(**vars(parser.parse_args())), indent=2))
