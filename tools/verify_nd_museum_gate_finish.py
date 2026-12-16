#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the #9 gate pair and downstream script handoff, not chapter completion.

Supply the same lower-balcony Continue directories as verify_nd_museum_gate_contact.py,
but before/after the +27AC transition fix. Last argument is the JSON from
replay_nd_museum_finish.py EBOOT.elf PRIVATE_FIXTURES NEW/run.log --second.
The guest run has a conditional RNG history and supplied world transforms.
"""
import math
import json
import re
import sys
from pathlib import Path
from verify_nd_museum_gate_contact import data
from verify_nd_museum_entry_motion import positions
from verify_nd_museum_well import require


def downstream(run):
    tags = {
        "notice": "(send-event [eb3f4eef, ffb75566])",
        "flag": "(set-boolean [268b21f6, 0000ffff, f1c86e47])",
        "flynn": "(wait-npc-use-closest-cover [c85d3d2f,",
        "patrol": "(npc-set-patrol-route [dc476026, 78f7a8bc, ffffffff])",
    }
    calls = {}
    for line in (run / "run.log").open():
        if m := re.match(r"\[native ([\d.]+)\]", line):
            if float(m[1]) < 118:
                continue
            for k, t in tags.items():
                if t in line:
                    require(k not in calls, "duplicated " + k)
                    calls[k] = float(m[1])
    require(list(calls) == list(tags), "missing or unordered script events: " + str(calls))
    return calls


def verify(old, new, witness):
    a, x, prior, first, _, earlier = data(old)
    b, y, trace, current, events, native = data(new)
    require(
        x == y and prior == trace and a[:1853] == b[:1853], "changed encounter before third edge"
    )
    require(not earlier["script_errors"] and not native["script_errors"], "script errors")
    require(
        [l for l in first if "target=d10446ff" in l]
        == [l for l in current if "target=d10446ff" in l],
        "#5 regression",
    )
    require(
        "nd-open-frame t=118.896 target=e408dd9b stage=3 entry=None predecessor=None" in first,
        "not failing control",
    )
    ours = [l for l in current if "target=e408dd9b" in l]
    require(not any(l.startswith("nd-open-frame t=118.896") for l in ours), "lost contact")
    require(
        ours.count("nd-open-buffer t=118.896 target=e408dd9b previous=0.368000 accepted=true") == 1,
        "edge not retained",
    )
    require(
        [l for l in ours if l.startswith("nd-open-points")]
        == [
            "nd-open-points t=118.176 target=e408dd9b before=100 after=80",
            "nd-open-points t=118.512 target=e408dd9b before=80 after=60",
        ],
        "point charge mismatch",
    )
    require(
        [l.split(" actors=")[0] for l in ours if l.startswith("nd-open-follow")]
        == [
            "nd-open-follow t=118.512 target=e408dd9b phase=0.504000 clips=d9f4b00c/38af25cb",
            "nd-open-follow t=119.024 target=e408dd9b phase=0.512000 clips=386f2b98/d934be5f",
        ],
        "lost pair or wrong branch",
    )
    for role, who in [("hero", "cde4b742"), ("npc", "e408dd9b")]:
        require(
            sum(
                t == 119.024 and s.startswith(f"animate {who} {role}-open-fw-idk-grabtwist-elbow ")
                for t, s in events
            )
            == 1,
            "missing pose " + role,
        )
    require(
        [l for l in ours if l.startswith("nd-open-finish")]
        == ["nd-open-finish t=119.360 target=e408dd9b marker=0.333333 before=60 after=0"],
        "terminal marker",
    )
    require(sum(l.startswith("npc-death 0xe408dd9b,") for l in native["log"]) == 1, "death count")
    (original,) = json.loads(witness.read_text())
    require(
        original["pool"] == ["0x2ef0", "0x30a0", "0x310c", "0x3178"]
        and [original[k] for k in ["edge", "queued", "advance", "marker_step", "points"]]
        == [24, 3, 32, 21, 0],
        "wrong witness",
    )
    require(
        original["point_error_m"] < 2e-5 and original["rotation_error"] < 3e-6, "locator mismatch"
    )
    before, after = downstream(old), downstream(new)
    require(before["notice"] == 118.90 and after["notice"] == 119.36, "wrong release")
    a, b = positions(a), positions(b)
    step = lambda x, i: math.dist(x[i], x[i + 1])
    return dict(
        same_boundaries=1853,
        old_edge_m=step(a, 7432),
        new_edge_m=step(b, 7432),
        new_handoff_m=step(b, 7440),
        peak_to_marker_m=max(step(b, j) for j in range(7432, 7462)),
        frame_error_m=original["point_error_m"],
        rotation_error=original["rotation_error"],
        before=before,
        after=after,
        final_task=native.get("parallel_task_scripts"),
    )


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    print(json.dumps(verify(*map(Path, sys.argv[1:])), indent=2))
