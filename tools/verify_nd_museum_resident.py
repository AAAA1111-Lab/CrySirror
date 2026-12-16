#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check P295 vs live, reused-cast handoff on the same installed BCAS20097 run.

Usage: python3 tools/verify_nd_museum_resident.py BARRIER_DIR LIFT_DIR LIVE_DIR
See verify_nd_museum_lift.py for the trace environment and input generator.
Checks task VM continuity, geometry, control and original dialogue dispatch.
This does not verify audio output, camera parity or subsequent NPC movement.
"""
import json
import math
import re
import sys
from pathlib import Path
from verify_nd_museum_barrier import bounds
from verify_nd_museum_lift import verify as lift
from verify_nd_museum_well import require


def inspect(path):
    commands, lines = [], []
    for line in (path / "run.log").open():
        m = re.match(r"\[native ([0-9.]+)\] Some\(\(([0-9a-f]+), [0-9a-f]+\)\): \((send-event|wait-say) \[([0-9a-f]+), ([0-9a-f]+)", line)
        if not m or float(m[1]) < 259.61:
            continue
        if (m[2], m[3]) == ("59346dd5", "send-event"):
            commands.append((m[4], m[5]))
        if (m[2], m[3]) == ("e426d2b8", "wait-say"):
            lines.append((m[4], m[5]))
    require(commands == [("83613a82", "adcffe3d"), ("2be33900", "e426d2b8")], "gate signals")
    return lines


def verify(barrier, previous, current):
    lift(barrier, previous)
    result = lift(barrier, current)
    before, after = bounds(previous), bounds(current)
    idx = 16228 - 5580
    require(before[:idx] == after[:idx], "different pre-transition run")
    require("vm=0 " in before[idx] and "started=false" in before[idx], "negative control")
    wrap = lambda l: json.loads(re.search(r"pos=Some\((\[.*?\])\)", l)[1])
    old = next(l for l in before[idx:] if "pos=Some(" in l)
    prior = wrap(after[idx - 1])
    discontinuity = math.dist(prior, wrap(old))
    require(discontinuity > 9.7, "missing restart displacement")
    vm = int(re.search(r" vm=(\d+) ", after[idx - 1])[1])
    for n, line in enumerate(after[idx:], 1):
        require("task=museum-courtyard-2-start started=true loads=0 movie=false" in line
                and "pos=Some(" in line and f" vm={vm + n} " in line, "interrupted session")
    still = max(math.dist(prior, wrap(l)) for l in after[idx:17000 - 5580])
    require(still < .05, "unexpected displacement before input")
    speech = [("cde4b742", "e6ee9c7e"), ("c85d3d2f", "d9779e9e"),
              ("cde4b742", "1dfcbeb7"), ("c85d3d2f", "c46d170f")]
    require(inspect(previous) == speech[-1:] and inspect(current) == speech, "dialogue dispatch")
    return dict(result, before_m=round(discontinuity, 4), idle_m=round(still, 4),
                uninterrupted_ticks=len(after) - idx, dialogue_dispatches=len(speech))


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    print(json.dumps(verify(*map(Path, sys.argv[1:]))))
