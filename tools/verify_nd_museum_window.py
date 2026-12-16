#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify BCAS20097 Continue through the side window to the next movie task.

Use --input PATH to generate real-input track from the existing lift track
and a deterministic stick/Cross/release suffix. No save or game included.
Run with the same temporary Continue profile / trace environment as
verify_nd_museum_resident.py plus ND_TRACE_TASK_WINDOW=5580:21376,
ND_TRACE_GRIP=1 and --frames 21376. Pass resident and window run directories.
Does not certify follower arrival, audio, or a physical console rendering.
"""
import json
import math
import re
import sys
from hashlib import sha256
from pathlib import Path

from verify_nd_museum_barrier import TRACK, SAVE, bounds
from verify_nd_museum_lift import fixture as lift
from verify_nd_museum_well import require


def fixture():
    before = lift()
    require([(c["frame"], c["down"]) for c in before[-2:]] ==
            [(17000, ["w"]), (17016, [])], "missing previous movement check")
    suffix = json.loads(TRACK.with_name("museum-second-yard-window-suffix.json").read_text())
    t = [c["frame"] for c in suffix]
    require(t == sorted(set(t)) and t[0] == 17069 and t[-1] == 21246,
            "chronology")
    for c in suffix:
        x, y, *rest = c["pad"]["axes"]
        require(rest == [0] * 6 and x*x + y*y < 1.00001 and c["down"] == c["pressed"]
                and c["down"] in ([], ["c"], ["space"]), "not ordinary input")
    result = before[:-2] + suffix
    require(sha256(json.dumps(result).encode()).hexdigest() ==
            "b636c599e16bdd9ea5da9ca7cf513ea84c17b8d0ee8b79afbe9b6814c0ec3cfe",
            "exact track")
    return result


def verify(previous, current):
    save, original = [x.split()[0] for x in (current / "prior").read_text().splitlines()]
    data = (current / "input.json").read_bytes()
    require(save == SAVE and original == sha256(data).hexdigest()
            and json.loads(data) == fixture(), "Continue source and inputs")
    before, after = bounds(previous), bounds(current)
    n = 17000 - 5580
    require(len(before) >= n and len(after) > n and before[:n] == after[:n],
            "Continue diverged before new controls")
    require(len(after) == 21376 - 5580 and all(
        line.startswith(f"nd-boundary tick={i} ") for i, line in enumerate(after, 5580)
    ), "missing or duplicate boundary")

    def position(t):
        line = after[t - 5580]
        require("task=museum-courtyard-2-start started=true loads=0 movie=false" in line,
                "not live at " + str(t))
        return json.loads(re.search(r"pos=Some\((\[.*?\])\)", line)[1])

    for t, expected in [(18744, [-188.852, 7.500, 33.764]),
                        (21033, [-197.367, 13.587, 48.283]),
                        (21093, [-197.367, 9.000, 48.283]),
                        (21244, [-201.563, 9.000, 49.218])]:
        require(math.dist(position(t), expected) < 0.003, "position at " + str(t))

    # Route event clocks stamp simulation time, not the input cursor.
    sequence = iter([
        'nd-grip tick=19536 state=Some("ledge-grab") grip=Grip { body: None, edge: 2778,',
        'nd-grip tick=20975 state=Some("ledge-grab") grip=Grip { body: None, edge: 4485,',
        'train-route 335.584 player state edge^vault ',
        'train-route 336.064 player state vault^edge ',
        'train-route 336.208 region enter rs-belltower-setup-1',
        'train-route 336.496 player state ledge-grab ',
        'nd-grip tick=21033 state=Some("ledge-grab") grip=Grip { body: None, edge: 4490,',
        'train-route 336.512 player state fall ',
        'train-route 337.456 player state fall-land-hard-idle ',
        'train-route 339.904 region enter rgn-gunplay-rules-1',
        '[native 339.90] None: (task-subnode-complete [29006964])',
        'train-route 339.904 task change to movie-begin-gunplay',
    ])
    pending, runtime = next(sequence), None
    with (current / "run.log").open() as log:
        for line in log:
            if pending and line.startswith(pending):
                pending = next(sequence, None)
            if line.startswith('{"output"'):
                runtime = json.loads(line)["runtime"]
    require(not pending, "missing: " + str(pending))
    require(runtime and runtime["frame"] == 21376, "no player report")
    native = runtime["sessions"][0]["native"]
    require(not any(native[k] for k in ["script_error", "script_errors", "missing_natives"]),
            "runtime errors")
    require(native["task"] == "movie-begin-gunplay" and native["task_chapter"] == "museum",
            "not the next movie task")
    require(all("task=movie-begin-gunplay started=true loads=0 movie=true end_ms=Some(382604)"
                in line for line in after[21247 - 5580:]), "movie not running")
    movie = runtime["engine"]["world"]["clients"]["1"]["videos"]["movie"]
    require(movie["asset"].endswith("/movie1/mus-begin-gunplay.m2v")
            and movie["playing"] and movie["time_ms"] == 2064, "clip or clock")
    return dict(shared=n, far_grip=21033, floor=21093, trigger=339.904,
                movie_ms=movie["time_ms"], task=native["task"])


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--input":
        with Path(sys.argv[2]).open("x") as out:
            json.dump(fixture(), out)
    elif len(sys.argv) == 3:
        print(json.dumps(verify(*map(Path, sys.argv[1:]))))
    else:
        raise SystemExit(__doc__)
