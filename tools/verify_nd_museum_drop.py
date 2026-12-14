#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare the same Museum Continue through the first lower balcony drop.

Give two run directories (old, new; input.json and run.log in each).
Enable ND_TRACE_TRAIN_ROUTE=1 and ND_TRACE_TASK_WINDOW=1000:18120 or longer.
Uses the museum-storage-to-balcony input. A checkpoint tag is not a landing.
"""
import argparse
import json
import math
import re
from pathlib import Path

from verify_nd_museum_well import after, pressed, read_run, require

TASK = "museum-courtyard-1-lower-balcony"
CROSS = 17909
STOP = 18120


def track(path):
    result = {}
    pattern = re.compile(
        r"nd-boundary tick=(\d+) .*?task=(\S+) .*?keys=(\w+) pos=(\S.*)"
    )
    with (path / "run.log").open() as f:
        for line in f:
            m = pattern.match(line)
            if not m:
                continue
            tick = int(m[1])
            if tick >= STOP:
                break
            if tick < 1000:
                continue
            require(tick not in result, "duplicate task boundary")
            pos = None if m[4] == "None" else json.loads(m[4][5:-1])
            result[tick] = (m[2], int(m[3], 16), pos)
    require(list(result) == list(range(1000, STOP)), "incomplete task boundaries")
    require(
        result[CROSS][:2] == (TASK, 0x482)
        and result[CROSS - 1][1] == result[CROSS + 1][1] == 0x480,
        "not one fresh W+D+Cross",
    )
    require(
        math.dist(result[CROSS][2], [-105.972, 9.5, 59.859]) < 0.003,
        "different approach",
    )
    require(
        all(result[i][0] == TASK for i in range(CROSS, STOP)), "unexpected task jump"
    )
    return result


def verify(before, after_run):
    a, e, n = read_run(before)
    b, f, m = read_run(after_run)
    require(
        [x for x in a if x["frame"] < STOP] == [x for x in b if x["frame"] < STOP],
        "different input",
    )
    require(pressed(a, CROSS) == ["space"], "no Cross")
    for events, s in [(e, n), (f, m)]:
        t = 0
        for stage in [
            "menu",
            "museum-storage-room",
            "museum-courtyard-1-start",
            "museum-courtyard-1-first-guard-dead",
            TASK,
        ]:
            t = after(events, t, "task change to " + stage)
        require(not s["missing_natives"], "missing native")
    x, y = track(before), track(after_run)
    require(
        all(x[i] == y[i] for i in range(1000, CROSS + 1)),
        "different title or approach trajectory",
    )
    require(
        all(x[i][1] == y[i][1] for i in range(CROSS, STOP)), "different runtime keys"
    )
    jump = after(e, t, "player state run-jump-long at ")
    require(
        all(x[i][2][1] >= 9.49 for i in range(CROSS, STOP)),
        "old route did not stay upstairs",
    )
    entries = [
        (at, event.split()[2])
        for at, event in f
        if at >= t
        and event.startswith(
            ("player state idle^vault at ", "player state run^vault at ")
        )
    ]
    require(entries, "missing vault entry after balcony checkpoint")
    entry = entries[0]
    require(jump == entry[0], "not the previous failed press")
    fall = after(f, entry[0], "player state vault^fall at ")
    cut = after(f, fall, "region enter rgn-disable-controls-1")
    land = after(f, cut, "player state fall-land-medium-idle at ")
    require(fall < cut < land, "wrong vault, region or landing order")
    end = y[STOP - 1][2]
    require(
        math.dist(x[CROSS][2], end) > 3.5 and abs(end[1] - 6.0) < 0.05,
        "missing lower floor",
    )
    require(
        all(abs(y[i][2][1] - end[1]) < 0.02 for i in range(STOP - 25, STOP)),
        "no stable landing",
    )
    return dict(
        before=x[STOP - 1][2],
        after=end,
        matched_prefix=CROSS - 999,
        press_tick=CROSS,
        entry=entry,
        fall_s=fall,
        crossed_gate_s=cut,
        landing_s=land,
        scope="physical landing, not later cover or guard",
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    args = p.parse_args()
    print(json.dumps(verify(args.before, args.after), indent=2))
