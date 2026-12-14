#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify the owned third edge on the lower-balcony Continue fixture.

Usage: verify_nd_museum_finish.py P284_FAILING_RUN CANDIDATE_RUN FINISH_PROBE.JSON
The last argument is replay_nd_museum_finish.py with CANDIDATE_RUN/run.log.
This validates the observed dispatch order and clock, not all subsequent scripts.
"""
import json, re, sys, math
from pathlib import Path
from verify_nd_museum_contact_lifetime import boundaries
from verify_nd_museum_entry_motion import positions
from verify_nd_museum_melee_state import EVENT, SAVE
from verify_nd_museum_well import read_run, require


def verify(old, new, probe):
    track = (old / "input.json").read_bytes()
    require(track == (new / "input.json").read_bytes(), "input mismatch")
    require(
        [x["frame"] for x in json.loads(track) if "z" in x.get("pressed", []) and x["frame"] > 3379]
        == [3490, 3523, 3556],
        "not the three-edge test",
    )
    logs = []
    for run in (old, new):
        require((run / "prior").read_text().split()[0] == SAVE, "different Continue seed")
        _, _, state = read_run(run)
        require(
            not state["script_errors"] and state["log"].count(EVENT) == 1,
            "script failure or pair restarted",
        )
        logs.append(
            [m[1] for e in state["log"] if (m := re.match(r"npc-death 0x(d5c55b48|d10446ff),", e))]
        )
    require(
        # The scripted partner acts independently. Preserve the observed control order.
        logs == [["d10446ff", "d5c55b48"]] * 2,
        "unexpected dispatch order: " + str(logs),
    )
    before, after = boundaries(old), boundaries(new)
    require(len(before) == len(after) == 2970 and before[:2556] == after[:2556], "unmatched prefix")
    a, b = positions(before), positions(after)
    control = (old / "run.log").read_text()
    fixed = (new / "run.log").read_text()
    require(
        "nd-open-frame t=56.880 target=d10446ff stage=3 entry=None" in control,
        "missing original premature transition",
    )
    require(
        "nd-open-frame t=56.880" not in fixed
        and fixed.count("nd-open-buffer t=56.880 target=d10446ff previous=0.368000 accepted=true")
        == 1,
        "edge not retained",
    )
    require(
        re.findall(r"^nd-open-points .*", fixed, re.M)
        == [
            "nd-open-points t=56.160 target=d10446ff before=100 after=80",
            "nd-open-points t=56.496 target=d10446ff before=80 after=60",
        ],
        "early point charge",
    )
    require(
        fixed.count("nd-open-follow t=57.008 target=d10446ff") == 1, "late or missing transition"
    )
    for role, sid in (("hero", "cde4b742"), ("npc", "d10446ff")):
        require(
            fixed.count(f"train-route 57.008 animate {sid} {role}-open-fw-idks-headbutt ") == 1,
            "missing corresponding role",
        )
    require(
        re.findall(r"^nd-open-finish .*", fixed, re.M)
        == ["nd-open-finish t=57.344 target=d10446ff marker=0.333333 before=60 after=0"],
        "missing original timed event",
    )
    reports = json.loads(probe.read_text())
    require(len(reports) == 1, "expected one conditioned probe")
    original = reports[0]
    require(
        (original["edge"], original["advance"], original["marker_step"], original["points"])
        == (24, 32, 21, 0),
        "guest action mismatch",
    )
    require(
        original["point_error_m"] < 2e-5 and original["rotation_error"] < 3e-6, "AP frame mismatch"
    )
    jump = lambda p, t: math.dist(p[t], p[t + 1])
    return dict(
        dispatch=logs,
        old_edge_m=jump(a, 3556),
        new_edge_m=jump(b, 3556),
        new_handoff_m=jump(b, 3564),
        peak_step_to_marker_m=max(jump(b, j) for j in range(3556, 3586)),
        locator_error_m=original["point_error_m"],
        quat_error=original["rotation_error"],
    )


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    print(json.dumps(verify(*map(Path, sys.argv[1:])), indent=2))
