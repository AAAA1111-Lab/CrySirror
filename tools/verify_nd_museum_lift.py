#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check BCAS20097 lower balcony Continue through second courtyard control.

Usage: python3 tools/verify_nd_museum_lift.py BARRIER_DIR LIFT_DIR
Each player run uses verify_nd_museum_barrier.py trace flags. Extend
ND_TRACE_TASK_WINDOW to 5580:17100 and add ND_TRACE_NATIVES='' and
ND_TRACE_NPC_SPAWN_AI=1 for LIFT_DIR. Use --input PATH to produce the
extended input track. Does not certify seamless camera/position, patrol
movement, audio or the entire chapter. No game data or save bundled.
"""
import json
import math
import re
import sys
from hashlib import sha256
from pathlib import Path
from verify_nd_museum_barrier import bounds, fixture as barrier, TRACK, SAVE
from verify_nd_museum_well import after, require, read_run


def fixture():
    return barrier() + json.loads(TRACK.with_name("museum-gate-lift-suffix.json").read_text())


def verify(old, new):
    save, digest = [s.split()[0] for s in (new / "prior").read_text().splitlines()]
    require(save == SAVE and digest == sha256((new / "input.json").read_bytes()).hexdigest(),
            "initial save or input digest")
    actions, events, native = read_run(new)
    require(actions == fixture() and json.loads((old / "input.json").read_text()) == barrier(),
            "unexpected input")
    require(native["task_chapter"] == "museum" and native["task"] == "museum-courtyard-2-start"
            and not any(native[k] for k in ("missing_natives", "script_errors", "script_error")),
            "unexpected task, missing native, or script failure")
    prev, now = bounds(old), bounds(new)
    require(len(prev) == 5980 and now[:len(prev)] == prev, "barrier regression")
    require([int(s.split()[1][5:]) for s in now] == list(range(5580, 17100)), "missing ticks")
    grips = {11988: 11, 12073: 33, 12183: 22, 12373: 23, 12577: 1721, 12743: 46,
             12901: 27, 13066: 30, 13720: 27, 13870: 46}
    found, guards, actors, control = {}, [], [], False
    # The live transition does not pay a Continue boot delay. Count
    # only events following this handoff, not a guessed second bucket.
    after_gate = False
    for line in (new / "run.log").open():
        if line.startswith("train-route 259.616 task change to museum-courtyard-2-start"):
            after_gate = True
        if line.startswith("nd-grip-input tick="):
            tick, body, edge, dist = (t.split("=")[1] for t in line.split()[1:5])
            tick = int(tick)
            if tick in grips:
                require(body == ("Some(598)" if tick == 11988 else "None"), "grip owner")
                if tick in (12073, 12577):
                    require(math.isclose(float(dist), .1, abs_tol=.00001), "exposed tip")
                found[tick] = int(edge)
        elif line.startswith("ground-step 17004 "):
            control = "pad=[0.0, 1.0]" in line and "controlled=true" in line
        elif after_gate and line.startswith("nd-spawn-ai t=") and " actor=npc-c2-lower-" in line:
            guards.append(int(line.split()[2].rsplit("-", 1)[1]))
        elif after_gate and line.startswith("[native ") and "(1ceec340, 660017b0)): (c-spawn-npc [" in line:
            actors.append(line.split("npc [")[1][:8])
    require(found == grips, "missing ascent or descent")
    require(guards == [1, 2, 5, 9, 10, 12, 13] and
            actors == "36c12072 3b8206ab 25c556ae 10c9cdca dba63fb2 d22404dc d6e5196b".split(),
            "second patrol activation")
    schedule = [
        (208.480, "region enter rgn-hack-alarm-2"),
        (210.640, "animate 85f6c66a alarm-box-hanging 5.00s"),
        (210.640, "animate cde4b742 alarm-box-hanging-drake 5.00s"),
        (215.168, 'camera release Some("f1e58ad4")'),
        (226.272, "region enter rs-lift-gate-igc-1"),
        (226.672, "animate fef33443 lift-gate-flynn 34.33s"),
        (226.672, "animate 20723adf lift-gate 29.10s"),
        (226.672, "animate cde4b742 lift-gate-drake 32.93s"),
        (259.616, 'camera release Some("59346dd5")'),
        (259.616, "player cinematic handoff"),
        (259.616, "task change to museum-courtyard-2-start"),
        (259.616, "task script museum-courtyard-2-start 0xbe976584"),
    ]
    at = 184.96
    for expected, prefix in schedule:
        at = after(events, at, prefix)
        require(at == expected, prefix)

    def position(t):
        line = now[t - 5580]
        require("task=museum-courtyard-2-start started=true loads=0 movie=false" in line,
                "not live")
        return json.loads(re.search(r"pos=Some\((\[.*?\])\)", line)[1])

    distance = math.dist(position(17000), position(17016))
    require(control and distance > 0.3, "second yard control")
    return dict(shared=len(prev), alarm=210.64, lift=226.672, arrival=at,
                guards=guards, movement=round(distance, 3))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--input":
        with Path(sys.argv[2]).open("x") as out:
            json.dump(fixture(), out)
    elif len(sys.argv) == 3:
        print(json.dumps(verify(*map(Path, sys.argv[1:]))))
    else:
        raise SystemExit(__doc__)
