#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Assert normal Chapter 2 Continue and first-well script results from two real player runs.

Usage: python3 tools/verify_nd_museum_well.py POSITIVE_DIR UP_ONLY_DIR
Each directory contains input.json and a complete ND_TRACE_TRAIN_ROUTE=1 run.log.
Verifies the native-action route; does not assert matching PS3 visuals or audio.
"""
import argparse
import json
import re
from pathlib import Path


def read_run(path):
    actions = json.loads((path / "input.json").read_text())
    events = []
    native = None
    with (path / "run.log").open() as f:
        for line in f:
            if line.startswith("train-route "):
                _, clock, event = line.rstrip().split(" ", 2)
                events.append((float(clock), event))
            elif line.startswith('{"'):
                record = json.loads(line)
                if "runtime" in record:
                    native = record["runtime"]["sessions"][0]["native"]
    if native is None:
        raise ValueError(f"{path}: incomplete player log")
    return actions, events, native


def require(cond, text):
    if not cond:
        raise ValueError(text)


def after(events, at, prefix):
    for time, event in events:
        if time >= at and event.startswith(prefix):
            return time
    raise ValueError(f"missing after {at}: {prefix}")


def pressed(actions, frame):
    return [x for e in actions if e["frame"] == frame for x in e.get("pressed", [])]


def verify(pos, neg):
    a, e, n = read_run(pos)
    b, f, m = read_run(neg)
    require(n["task_chapter"] == m["task_chapter"] == "museum", "wrong chapter")
    require([x for x in a if x["frame"] < 10772] == [x for x in b if x["frame"] < 10772], "different approaches")
    require(pressed(a,7525) == pressed(b,7525) == ["up"], "look action must be fresh d-pad up")
    require(pressed(a,10772) == pressed(a,17155) == ["v"], "boost and upper manhole need triangle")
    require(pressed(b,10772) == ["up"], "negative control is not up only")
    for events in [e, f]:
        t = after(events, 0, "task change to menu")
        t = after(events, t, "task change to museum-start")
        t = after(events, t, "task change to museum-start-pipe-room")
        after(events, t, "region enter rs-flynn-well-climb-1")
    t = after(e, 0, "animate 81c506ea sewer-boost-1-flynn ")
    for signature in ["animate 06f4037a boost-1-ladder-2 ", "animate cde4b742 sewer-boost-1-drake "]:
        require(after(e,t,signature) == t, "boost clips were not scheduled together")
    boost = t
    for prefix in ["region enter rs-drake-up-tube-1","animate 81c506ea flynn-well-climb-1 ",
                   "animate 81c506ea flynn-well-climb-2 ", "region enter rgn-manhole-igc-1"]:
        t = after(e, t, prefix)
    manhole = None
    for phase in ["", "-2", "-3"]:
        next_t = after(e, t, "animate 1c6ddefa exit-manhole" + phase + " ")
        require(next_t > t, "manhole stage order")
        if manhole is None:
            manhole = next_t
        for actor, part in [("81c506ea", "flynn"), ("cde4b742", "drake")]:
            require(after(e,next_t, "animate " + actor + " exit-manhole-" + part + phase + " ") == next_t, "actors not aligned")
        t = next_t
    steam = after(e, t, "task change to museum-steam")
    require(n["task"] == "museum-steam" and n["level"] == "museum-sewer-storage", "wrong destination")
    require(m["task"] == "museum-start-pipe-room" and any(v.startswith("6aa81a8a@") for v in m["hud"]["active"]), "wrong negative result")
    require(not any("sewer-boost-1-flynn " in desc for _,desc in f), "up unexpectedly triggered the boost")
    return {"look":"dpad-up", "boost":"triangle", "boost_s":boost, "manhole_s":manhole, "steam_s":steam,
            "negative_task":m["task"], "storage_errors":n["script_errors"], "storage_unbound":n["missing_natives"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("positive", type=Path)
    parser.add_argument("up_only", type=Path)
    args = parser.parse_args()
    print(json.dumps(verify(args.positive, args.up_only), indent=2))
