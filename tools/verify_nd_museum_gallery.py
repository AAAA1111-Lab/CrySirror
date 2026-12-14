#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the post-valve Continue without treating midair task advances as landings."""
import argparse
import json
from pathlib import Path

from verify_nd_museum_well import after, pressed, read_run, require


def verify(current, before=None, prompt=None):
    a, e, n = read_run(current)
    require(
        n["task_chapter"] == "museum" and not n["missing_natives"],
        "wrong chapter or missing natives",
    )
    for tick, key in [(2952, "space"), (3990, "space"), (4750, "c"), (6260, "c"), (8780, "c")]:
        require(pressed(a, tick) == [key], f"missing fresh {key} at {tick}")
    moves = [s for _, s in e if s.startswith("task change to museum-")]
    tasks = ["task change to museum-steam-vault", "task change to museum-catwalk"]
    start = after(e, 0.0, "task change to menu")
    t = after(e, start, tasks[0])
    times = {}
    for name, text in [
        ("swing", "player state ledge-overhead-swing-jump-long at "),
        ("catwalk", tasks[1]),
        ("grab", "player state 2-hand-grab at "),
        ("transfer", "player state 2-hand-grab-2 at "),
        ("hang", "player state ledge-grab at "),
        ("top", "player state climb-onto-1-75m^idle at "),
        ("window", "region enter rs-flynn-to-window-1"),
        ("catch", "player state fall-grab-edge at "),
        ("ledge", "player state ledge-grab at "),
        ("lower", "player state ledge-grab at "),
        ("hall", "player state fall-land-soft-idle at "),
        ("modal", "region enter rs-drake-in-range-1"),
        ("start", "animate cde4b742 courtyard-reveal-drake 14.50s"),
        ("release", 'camera release Some("87540e6b")'),
    ]:
        t = after(e, t + 0.001, text)
        times[name] = t
    require(
        after(e, times["modal"], "animate a1a34f3c courtyard-reveal-flynn 14.50s")
        == times["start"],
        "unsynchronized reveal",
    )
    require(abs(times["release"] - times["start"] - 14.5) < 0.017, "truncated reveal")
    if prompt is not None:
        b, f, m = read_run(prompt)
        require(
            [x for x in a if x["frame"] < 8780] == [x for x in b if x["frame"] < 8780],
            "different lead-ins",
        )
        require(
            not pressed(b, 8780)
            and m["task"] == "museum-catwalk"
            and max(x["frame"] for x in b) > 8780,
            "negative control is not a wait at the confirmation card",
        )
        require(
            after(f, 0.0, "region enter rs-drake-in-range-1") == times["modal"]
            and not any(s.startswith("animate cde4b742 courtyard-reveal-drake") for _, s in f),
            "missing or bypassed card in negative control",
        )
    if pressed(a, 10667) or before is not None:
        require(pressed(a, 10667) == ["space"], "missing close climb input")
        require(n["task"] == "museum-storage-room", "storeroom not reached")
        times["launch"] = after(e, t, "player state idle-climb-short-close at ")
        times["flight"] = after(e, times["launch"], "player state climb-short-close-mid-jump at ")
        times["exit"] = after(e, times["flight"], "player state climb-short-close-run at ")
        times["ready"] = after(e, times["exit"], "player state run at ")
        end = after(e, times["ready"], "region enter rs-task-catwalk-complete-1")
        tasks.append("task change to museum-storage-room")
        require(after(e, end, tasks[-1]) == end, "catwalk completion was not synchronous")
        times["storage"] = end
    if before is not None:
        b, f, m = read_run(before)
        require(a == b and pressed(a, 10667) == ["space"], "not the same physical climb attempt")
        require(m["task"] == "museum-catwalk", "prior build not blocked")
        t0 = after(f, t, "player state run-jump-long at ")

        def boundary(path):
            with (path / "run.log").open() as f:
                return next(
                    (s.strip() for s in f if s.startswith("nd-boundary tick=10667 ")), None
                )

        origin = boundary(before)
        require(
            origin is not None
            and origin == boundary(current)
            and "task=museum-catwalk " in origin
            and "keys=202 pos=Some([-117.799, 7.500, 81.383])" in origin,
            "different approach/heading, or boundary tracing unavailable",
        )
        require(times["launch"] == t0, "different launch time")

        def initial_pose(events):
            return next(
                s.split(" at ")[1].split(":")[0]
                for x, s in events
                if x == t0 and s.startswith("player state ")
            )

        require(initial_pose(e) == initial_pose(f), "different launch root or heading")
    require(moves == tasks, f"unexpected change or reload: {moves}")
    return dict(
        events=times, warnings=n["script_errors"], unbound=n["missing_natives"], task=n["task"]
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("current", type=Path)
    p.add_argument("--before", type=Path)
    p.add_argument("--prompt", type=Path)
    print(json.dumps(verify(**vars(p.parse_args())), indent=2))
