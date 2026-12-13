#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the earned storeroom Continue, retail lockpick, climb and alarm with raw real input."""
import argparse
import json
from pathlib import Path

from verify_nd_museum_well import after, pressed, read_run, require


def verify(gallery, store, opening=False):
    _, g, n = read_run(gallery)
    a, e, r = read_run(store)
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
    require(pressed(a,round(pick/.016)) == ["v"],"not fresh physical Triangle at lock")
    for text in ("animate 223f8b1b lock-pick-lock-pick 23.17s","animate 2d472105 lock-pick-flynn 23.17s"):
        require(after(e, pick, text) == pick, "lock-pick performance out of sync")
    camera = after(e, pick, 'camera release Some("e8271b37")')
    grab = after(e, camera, 'player state idle-climb-ledge-grab-close')
    require(pressed(a,round(grab/.016)) == ["space"],"not physical climb onto crate")
    region = after(e, grab, "region enter rgn-hack-alarm-1")
    panel = after(e,region,"animate cde4b742 alarm-box-drake 7.60s")
    require(pressed(a,round(panel/.016)) == ["v"],"not fresh physical Triangle at panel")
    require(after(e, panel, "animate 96f2b0b6 alarm-box-deactivate 7.60s") == panel, "box does not animate with hero")
    panel_end = after(e,panel,'camera release Some("fca6ac0d")')
    flynn = after(e,panel_end, "animate 2d472105 door-open-flynn-enter")
    wait = after(e,flynn,"animate 2d472105 door-open-flynn-idle")
    result = dict(gallery_to_storage=end,storage_continue=start,door_region=door,lockpick=pick,
                pick_camera_release=camera,crate_climb=grab,alarm_region=region,alarm=panel,
                panel_camera_release=panel_end,flynn_door_enter=flynn,flynn_wait=wait,
                end_task=r["task"],warnings=r["script_errors"],unbound=r["missing_natives"])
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
    print(json.dumps(verify(**vars(p.parse_args())),indent=2))
