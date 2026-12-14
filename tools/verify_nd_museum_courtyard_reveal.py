#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify the original museum courtyard camera release against its stuck predecessor.

Uses a normally written steam-vault Continue and identical hands-off input at the
end of the two-character performance. This is not a numerical PS3 camera match.
"""
import argparse
import json
import math
from pathlib import Path

from verify_nd_museum_well import after, read_run, require


def verify(fixed, old):
    a, e, n = read_run(fixed)
    b, f, m = read_run(old)
    require(a == b and a[-1] == {"frame": 6941, "down": []}, "different input or not neutral")
    times = []
    for events, native in [(e, n), (f, m)]:
        require((native["task_chapter"], native["task"]) == ("museum", "museum-catwalk"), "wrong chapter/task")
        times.append([after(events, 0, text) for text in [
            "task museum-steam-vault level museum-sewer-storage", "task change to museum-catwalk",
            "player state run-ledge-hang-drop", "animate a1a34f3c courtyard-reveal-flynn 14.50s",
            "animate cde4b742 courtyard-reveal-drake 14.50s",
        ]])
        require(sum(s == "task change to museum-catwalk" for _, s in events) == 1, "checkpoint was reloaded")
    require(times[0] == times[1], "route or performance timing changed")
    start = times[0][-1]
    release = after(e, start, 'camera release Some("87540e6b")')
    handoff = after(e, start, 'player cinematic handoff at')
    require(release == handoff and abs(release - start - 435/30) <= .020, "camera did not return on authored cue")
    require(not any(s == 'camera release Some("87540e6b")' and t >= start for t,s in f), "old case did release")
    require(m["animated_camera_owner"] == "87540e6b" and n["animated_camera_owner"] is None, "incorrect camera ownership")
    require(math.dist(m["player"], n["player"]) < .01, "actor position changed at neutral")
    require(math.dist(n["presented_camera"]["eye"], m["presented_camera"]["eye"]) > .1, "no actual camera difference")
    return {"start": start, "release": release, "handoff": handoff, "old_camera": m["presented_camera"],
            "new_camera": n["presented_camera"], "player": n["player"], "unbound": n["missing_natives"],
            "diagnostics": n["script_errors"]}


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("fixed", type=Path)
    p.add_argument("old", type=Path)
    print(json.dumps(verify(**vars(p.parse_args())), indent=2))
