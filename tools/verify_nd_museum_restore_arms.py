#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare two real Continue routes with the installed Museum end-callback probe.

OLD NEW: paired 3540-update directories from verify_nd_museum_edge_vault.py,
also with ND_TRACE_NPC_SPAWN_AI. WITNESS: replay_nd_museum_restore_arms.py JSON.
CONTROL: 21560-update storage route from verify_nd_museum_patrol.py, finishing
at the same traversal save with boundary logging. Verifies submitted actors,
not their visibility to a particular camera or downstream melee behavior.
"""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re

from verify_nd_museum_corner import TASK
from verify_nd_museum_edge_vault import extract
from verify_nd_museum_parallel_ai import states
from verify_nd_museum_well import after, read_run, require

PREFIX = "museum-courtyard-1-"
ARM = "upper-balcony-ai"
SAVE = "profile/naughty-dog/local-installed/save/naughty-dog/uc2-progress.json"
RECORDS = [
    ("start", 0),
    ("first-guard-dead", 1),
    ("lower-balcony", 1),
    ("traversal-to-upper-balcony", 2),
    ("upper-balcony", 2),
    ("pre-gate", 3),
    ("gate", 3),
    ("open-gate", 4),
]
ARMS = ["start-ai", "lower-balcony-ai", ARM, "gate-ai"]


def validate_walk(path):
    records = json.loads(path.read_text())
    expected = []
    for callbacks in [True, False]:
        for name, prior in RECORDS:
            done = prior if callbacks else 0
            expected.append(
                dict(
                    callbacks=callbacks,
                    checkpoint=name,
                    status=[3] * done + [0] * (4 - done),
                    eligible=ARMS[done : done + 1],
                )
            )
    require(records == expected, "unmatched retail status or eligibility")


def arm(native):
    return [p["task"] for p in native["parallel_task_scripts"]]


def trace(folder, ai):
    spawns = []
    ticks = []
    with (folder / "run.log").open() as f:
        for row in f:
            if m := re.match(
                r"nd-spawn-ai t=(\S+) actor=npc-courtyard-([45]) archetype=78195970 behavior=bb7a3dd4 ",
                row,
            ):
                spawns.append((float(m[1]), int(m[2])))
            if (
                row.startswith("nd-boundary ")
                and "started=true" in row
                and "task=" + PREFIX in row
            ):
                require(
                    'side=["' + PREFIX + ai + ":" in row,
                    "wrong parallel task in Continue",
                )
                ticks.append(int(row.split()[1][5:]))
    require(ticks == list(range(1175, 3540)), "incomplete parallel history")
    return spawns


def verify(old, new, witness, control):
    validate_walk(witness)
    pre, grips, path, _, before = extract(old)
    post, now, changed, events, actual = extract(new)
    require(
        pre == post and grips == now and path == changed,
        "different player, task, save or input",
    )
    save = (control / SAVE).read_bytes()
    data = json.loads(save)
    require(
        data["version"] == 3
        and data["task"] == [0x6577A65A, 0x02AC79A4]
        and sha256(save).hexdigest() == pre[0],
        "wrong earned checkpoint",
    )
    _, _, prior = read_run(control)
    require(
        prior["task"] == TASK and arm(prior) == [PREFIX + ARM],
        "uninterrupted control did not earn this task with upper AI",
    )
    require(
        arm(before) == [PREFIX + "start-ai"] and arm(actual) == arm(prior),
        "unmatched task arms",
    )
    trigger = after(events, 0, "region enter regionshape-5343")
    require(trigger == post[3] == 46.176, "missed original trigger")
    lost = "native event 0x7451a9aa to 0xa2cf34d6"
    require(
        lost in before["log"] and not any("to 0xa2cf34d6" in t for t in actual["log"]),
        "unmatched mailbox",
    )
    spawns = trace(new, ARM)
    require(
        not trace(old, "start-ai") and spawns == [(46.192, 4), (46.208, 5)],
        "spawn sequence",
    )
    hidden, submitted = states(old), states(new)
    actors = {}
    for number, head, goal in [
        (4, "03", [-106.8479, 12.50764, 41.97726]),
        (5, "05", [-107.9158, 12.50001, 40.03701]),
    ]:
        for model in ("sec-body-med-01", "sec-head-" + head):
            name = f"{model}:npc-courtyard-{number}"
            require(
                not hidden[name]["visible"] and submitted[name]["visible"],
                "actor visibility " + name,
            )
            position = submitted[name]["transform"]["translation"]
            require(math.dist(position, goal) < 0.001, "spawn transform " + name)
            actors[name] = position
    return dict(
        save=post[0],
        input_sha256=post[1],
        control_arm=arm(prior),
        before=arm(before),
        after=arm(actual),
        trigger=trigger,
        spawns=spawns,
        submitted=actors,
        control_warnings=prior["script_errors"],
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("old", "new", "witness", "control"):
        p.add_argument(key, type=Path)
    args = p.parse_args()
    print(json.dumps(verify(**vars(args)), indent=2))
