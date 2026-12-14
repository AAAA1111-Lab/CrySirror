#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Same recorded shot, two retail door decisions. Not a full New Game pass."""
import argparse
import json
from pathlib import Path

from verify_nd_museum_well import after, read_run, require


def verify(fixed, before):
    a,e,n = read_run(fixed)
    b,f,m = read_run(before)
    require(a == b, "different player input")
    common = []
    for ev, nat in [(e,n),(f,m)]:
        require(nat["task_chapter"] == "train-wreck-first", "not the genuine first chapter")
        t = 0
        stamps = []
        for sig in ["task change to train-wreck-cattle-car",
                    "animate cde4b742 cattle-car-exit-drake-fail",
                    "animate aa8bef4a cattle-car-exit-lock-anim-b",
                    "animate da422cd3 cattle-car-exit-chain-anim-b"]:
            t = after(ev, t, sig)
            stamps.append(t)
        common.append(stamps)
    require(common[0] == common[1], "changed preceding state, shot, or lock/chain timing")
    hit = common[0][-2]
    old = after(f, hit, "animate cde4b742 cattle-car-exit-drake-fail")
    new = after(e, hit, "animate cde4b742 cattle-car-exit-drake-success")
    require(old == new and abs(new - hit - 1.6) < .002, "not the same interaction")
    next_task = after(e,new,"task change to train-wreck-flaming-boxcar")
    require(m["missing_natives"].get("get-script-state",0) > 0, "old query was not missing")
    require("get-script-state" not in n["missing_natives"], "query remains unbound")
    return {"first_cattle": common[0][0], "initial_locked_attempt": common[0][1], "hit": hit,
            "failed_before": old, "opened_after": new, "next_task": next_task,
            "old_missing_calls": m["missing_natives"]["get-script-state"],
            "remaining_missing": n["missing_natives"], "diagnostics": n["script_errors"]}


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("fixed", type=Path)
    p.add_argument("before", type=Path)
    print(json.dumps(verify(**vars(p.parse_args())), indent=2))
