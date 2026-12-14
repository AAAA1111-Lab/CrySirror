#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the earned storeroom Continue, retail lockpick, climb and alarm with raw real input."""
import argparse
import json
import re
from pathlib import Path

from verify_nd_museum_well import after, pressed, read_run, require


def event_inputs(store):
    """Pair each event with the preceding host boundary, not the pausable VM clock."""
    current = None
    events = {}
    with (store / "run.log").open() as trace:
        for line in trace:
            if line.startswith("nd-boundary "):
                match = re.match(r"nd-boundary tick=(\d+) .*?keys=([a-f0-9]+) ", line)
                require(match, "unreadable input boundary")
                current = (int(match[1]), int(match[2], 16))
            elif line.startswith("train-route ") and current is not None:
                _, time, event = line.rstrip().split(" ", 2)
                if event.startswith(("animate cde4b742 lock-pick-drake ",
                                     "player state idle-climb-ledge-grab-close ",
                                     "animate cde4b742 alarm-box-drake ")):
                    key = (float(time), " ".join(event.split()[:3]))
                    require(key not in events, "duplicate interaction")
                    events[key] = current
    require(bool(events), "missing ND_TRACE_TASK_WINDOW at the interactions")
    return events


def verify(gallery, store, opening=False, boundaries=False):
    _, g, n = read_run(gallery)
    a, e, r = read_run(store)
    # crysirror-core/service.rs: V (bit 60) and Space (bit 1) are the
    # physical keys before the emulated pad mapping. No tolerance window.
    inputs = event_inputs(store) if boundaries else {}

    def fresh(time, event, button, bit):
        if not boundaries:
            return pressed(a,round(time/.016)) == [button]
        tick, keys = inputs.get((time, event), (None, 0))
        return tick is not None and bool(keys & bit) and pressed(a, tick) == [button]

    require(n["task_chapter"] == r["task_chapter"] == "museum","wrong chapter")
    enter = after(g, 0, "task museum-steam-vault level museum-sewer-storage")
    after(g, enter, "task change to museum-catwalk")
    show = after(g, enter, "animate cde4b742 courtyard-reveal-drake 14.50s")
    release = after(g, show, 'camera release Some("87540e6b")')
    end = after(g, release, "region enter rs-task-catwalk-complete-1")
    require(after(g, end, "task change to museum-storage-room") == end, "catwalk did not finish naturally")
    start = after(e, 0, "task museum-storage-room level museum-sewer-storage")
    require(sum(s == "task change to museum-storage-room" for _,s in e)==1, "reload during normal route")
    door = after(e,start,"region enter rs-lock-pick-igc-1")
    pick = after(e,door,"animate cde4b742 lock-pick-drake 23.17s")
    require(fresh(pick, "animate cde4b742 lock-pick-drake", "v", 1 << 60),"not fresh physical Triangle at lock")
    for text in ("animate 223f8b1b lock-pick-lock-pick 23.17s","animate 2d472105 lock-pick-flynn 23.17s"):
        require(after(e, pick, text) == pick, "lock-pick performance out of sync")
    camera = after(e, pick, 'camera release Some("e8271b37")')
    grab = after(e, camera, 'player state idle-climb-ledge-grab-close')
    require(fresh(grab, "player state idle-climb-ledge-grab-close", "space", 1 << 1),"not physical climb onto crate")
    region = after(e, grab, "region enter rgn-hack-alarm-1")
    panel = after(e,region,"animate cde4b742 alarm-box-drake 7.60s")
    require(fresh(panel, "animate cde4b742 alarm-box-drake", "v", 1 << 60),"not fresh physical Triangle at panel")
    require(after(e, panel, "animate 96f2b0b6 alarm-box-deactivate 7.60s") == panel, "box does not animate with hero")
    panel_end = after(e,panel,'camera release Some("fca6ac0d")')
    flynn = after(e,panel_end, "animate 2d472105 door-open-flynn-enter")
    wait = after(e,flynn,"animate 2d472105 door-open-flynn-idle")
    result = dict(gallery_to_storage=end,storage_continue=start,door_region=door,lockpick=pick,
                pick_camera_release=camera,crate_climb=grab,alarm_region=region,alarm=panel,
                panel_camera_release=panel_end,flynn_door_enter=flynn,flynn_wait=wait,
                end_task=r["task"],warnings=r["script_errors"],unbound=r["missing_natives"])
    if boundaries:
        result["input_ticks"] = {event: tick for (_, event), (tick, _) in inputs.items()}
    if opening:
        trigger = after(e,wait,"region enter rgn-open-door-2")
        act = after(e,trigger,"animate 2d472105 door-open-flynn ")
        require(act == trigger and after(e,trigger,"animate 87179460 door-open ") == act,
                "Flynn and the real door did not open together on return")
        require(not any(wait < t < trigger and s.startswith("animate 87179460 door-open ")
                        for t,s in e),"door opened before returning")
        result.update(return_to_door=trigger,flynn_open=act)
    return result


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("gallery",type=Path)
    p.add_argument("store",type=Path)
    p.add_argument("--opening", action="store_true", help="also require physical return and Flynn opening the real door")
    p.add_argument("--boundaries", action="store_true",
                   help="require ND_TRACE_TASK_WINDOW and physical key bits on each trigger tick")
    print(json.dumps(verify(**vars(p.parse_args())),indent=2))
