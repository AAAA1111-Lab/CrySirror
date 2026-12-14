#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the Museum post-death contact regression, not complete fight parity.

Pass the pre/post Continue directories from the identical guard5 track and
the output of replay_nd_museum_contact_lifetime.py. Enable the same trace
flags as verify_nd_museum_guard_pose.py for both runs.
"""

import argparse
import json
import re
from pathlib import Path

from verify_nd_museum_guard_pose import captured, has_base, samples, states
from verify_nd_museum_well import require


def witness(path):
    rows = json.loads(path.read_text())
    for row, facts in zip(
        rows,
        [
            ("registered", 100, 0, 1, True),
            ("defeated", 0, 1, 1, True),
            ("stale", 0, 1, 1, False),
            ("removed", 0, 1, 0, False),
        ],
    ):
        stage, hp, dead, count, found = facts
        require(
            row
            == dict(
                stage=stage,
                hp=hp,
                dead=dead,
                count=count,
                matched=found,
                dispatch=[1, 2, 3] if found else [],
                confirmed=[0, 0, 1] if found else [],
            ),
            "retail handle, health or knowledge result changed",
        )
    require(len(rows) == 4, "missing registration controls")


def boundaries(folder):
    with (folder / "run.log").open() as f:
        return [line.rstrip() for line in f if line.startswith("nd-boundary tick=")]


def stable(animation):
    # Paired bindings may be allocated in reverse order on the same tick.
    # Compare resolved content SHA, clip, sample time and all other layer
    # fields, ignoring only the ephemeral numeric GLB registry index.
    def layer(item):
        name = re.sub(
            r"^__crysirror/[0-9]+-(?=[0-9a-f]{64}\.glb$)",
            "__crysirror/",
            item["source"],
        )
        return {**item, "source": name}

    return {**animation, "layers": [layer(x) for x in animation["layers"]]}


def verify(old, new):
    _, before, old_result = captured(old)
    _, after, result = captured(new)
    previous = boundaries(old)
    require(
        len(previous) == 2970 and previous == boundaries(new),
        "player or VM progression changed",
    )
    for animation in (True, False):

        def subset(events):
            subset = [
                (t, s) for t, s in events if s.startswith("animate ") == animation
            ]
            return sorted(subset) if animation else subset

        require(subset(before) == subset(after), "script route changed")
    require(
        old_result["script_errors"]
        == ["npc-override-contact-status: Can't find npc: 0xd5c55b48"],
        "wrong baseline for registered guard #4",
    )
    require(not result["script_errors"], "contact or other script error remains")
    for report in (old_result, result):
        require(
            report["log"].count("npc-death 0xd5c55b48, 5 active script listeners") == 1,
            "#4 death not dispatched once",
        )
    traces = samples(old)
    require(
        len(traces) == 462 and traces == samples(new),
        "guard #4 approach layers changed",
    )
    first, second = states(old), states(new)
    for guard, head in ((4, "03"), (5, "05")):
        for section in ("sec-body-med-01", "sec-head-" + head):
            key = section + ":npc-courtyard-" + str(guard)
            a, b = first[key], second[key]
            require(
                a["visible"]
                and b["visible"]
                and a["transform"] == b["transform"]
                and stable(a["animation"]) == stable(b["animation"]),
                "guard pose changed: " + key,
            )
            layers = b["animation"]["layers"]
            if guard == 4:
                require(
                    any(
                        x["clip"] == "flynn-stealth-choke-guard" and x["time"] > 2
                        for x in layers
                    ),
                    "lost paired action",
                )
            else:
                require(has_base(layers), "lost guard #5 idle base")
    return dict(
        matched_boundaries=len(previous),
        matched_approach_sections=len(traces),
        matched_final_layers=4,
        script_errors=[len(old_result["script_errors"]), len(result["script_errors"])],
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for key in ("old", "new", "original"):
        ap.add_argument(key, type=Path)
    args = ap.parse_args()
    witness(args.original)
    print(json.dumps(verify(args.old, args.new)))
