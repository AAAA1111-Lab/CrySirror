#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify that an untouched first courtyard guard doesn't advance the retail task.

Compare two complete player runs from the SAME earned storeroom Continue with the
same physical input, not from an edited save or a direct task start. This is a
negative control. It does not qualify the actual takedown or the guard's artwork.
"""
import argparse
import json
from pathlib import Path
from verify_nd_museum_well import after, read_run, require


def verify(before, after_fix):
    a, e, n = read_run(before)
    b, f, m = read_run(after_fix)
    require(a == b, "route/controller history changed")
    task = "museum-courtyard-1-start"
    dead = "museum-courtyard-1-first-guard-dead"
    def arrival(events):
        home = after(events,0,"task museum-storage-room level museum-sewer-storage")
        act = after(events,home,"region enter rgn-enter-courtyard-1")
        return after(events,act,"task change to " + task)
    entered=arrival(e)
    require(entered == arrival(f),"different arrival")
    require(a and not a[-1]["down"] and a[-1]["frame"] < entered/.016,"input not released for guard")
    require(n["task_chapter"]==m["task_chapter"]=="museum" and n["task"]==dead and m["task"]==task,
            "wrong tasks; compare known bad and repaired run")
    require(n["player"]==m["player"],"control: player moved")
    require(not any(s=="task change to "+dead for _,s in f),"guard stage was skipped")
    old=after(e,entered,"task change to "+dead)
    require(any(p["task"]==task+"-ai" for p in m["parallel_task_scripts"]), "retail AI task not running")
    return dict(entered=entered, incorrect_neutral_advance=old, old_task=n["task"], fixed_task=m["task"],
                player=m["player"],warnings=m["script_errors"])


if __name__ == "__main__":
    ap=argparse.ArgumentParser(description=__doc__); ap.add_argument("before",type=Path);ap.add_argument("after_fix",type=Path)
    print(json.dumps(verify(**vars(ap.parse_args())),indent=2))
