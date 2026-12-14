#!/usr/bin/env python3
"""Qualify an ordinary Uncharted 2 New Game replay by default.

--post-flynn instead checks only the separate burning-tree checkpoint route.
It requires ND_TRACE_TRAIN_ROUTE=1 and ND_TRACE_SPEECH=1 without the New Game
guard. It cannot prove the initial visit, prior snow beats, or full chapter.

For New Game, read a combined stderr/stdout log from the desktop headless player with
ND_TRACE_TRAIN_ROUTE=1, ND_VERIFY_TRAIN_ROUTE=first and ND_TRACE_SPEECH=1.
Accumulate streaming events: the adapter's final native log is a bounded ring.
Do not run scripts, alter saves, or infer visual fidelity from a passing route.
"""
import argparse
import json
import math
import re
from pathlib import Path

TASKS = """movie-intro-cliffhanger train-wreck-climb train-wreck-bench-climb
train-wreck-treadmill movie-intro-flashback-flynn train-wreck-burning-tree
train-wreck-cattle-car train-wreck-flaming-boxcar train-wreck-tanker-exp
movie-intro-flashback-chloe train-wreck-boxcar-1-wake-up train-wreck-boxcar-1
train-wreck-boxcar-2 movie-wrk-find-dagger museum-start""".split()
TRANSITION = re.compile(r"train-route ([\d.]+) task change to (\S+)$")
SEWER = re.compile(r"train-route [\d.]+ task museum-start level museum-sewer-start: player at (\[.+?\])")
SPEECH = re.compile(r"retail-speech [\d.]+ actor \w+ line (mus-(?:drk|fln)-n-enter-sewer-001) channel \d+ duration ([\d.]+)")
FIRE = re.compile(r"train-route [\d.]+ animate \w+ tanker-explode-1 ")
EVIDENCE = dict(train_route_verified=True, train_window_playable=True,
                train_interior_views=3, train_shutter_beats=3,
                train_exterior_playable=True, train_summit_beats=3,
                train_roof_playable=True, train_treadmill_beats=5,
                train_treadmill_playable=True, train_treadmill_checkpoint_reloads=0,
                train_snow_beats=15)

def check(path, *, post_flynn=False):
    seq, lines, fire, sewer, result = [], [], False, None, None
    with path.open() as source:
        for line in source:
            line = line.rstrip()
            if post_flynn and line.startswith("train-route 0.000 task train-wreck-burning-tree level train-wreck-a-fg: player at "):
                seq.append("train-wreck-burning-tree")
            elif m := TRANSITION.fullmatch(line):
                name = m[2]
                if name in TASKS or seq:
                    seq.append(name)
            elif FIRE.match(line) and seq and seq[-1] == "train-wreck-tanker-exp":
                fire = True
            elif m := SEWER.match(line):
                sewer = json.loads(m[1])
            elif m := SPEECH.match(line):
                if seq and seq[-1] == "museum-start" and float(m[2]) > 0:
                    lines.append(m[1])
            elif line.startswith('{"output":'):
                result = json.loads(line)
    expected = TASKS[TASKS.index("train-wreck-burning-tree"):] if post_flynn else TASKS
    if seq != expected:
        raise ValueError(f"checkpoint, replay stopped, or unexpected route/reload: {seq}")
    if not fire or sewer is None or result is None:
        raise ValueError("missing tanker animation, sewer spawn, or final player report")
    n = result["runtime"]["sessions"][0]["native"]
    wrong = {k: n.get(k) for k,v in EVIDENCE.items()
             if type(n.get(k)) is not type(v) or n[k] != v}
    if not post_flynn and wrong:
        raise ValueError(f"on-disc identity or authored gameplay checks failed: {wrong}")
    if (n["task_chapter"], n["task"], n["level"]) != ("museum", "museum-start", "museum-sewer-start"):
        raise ValueError("wrong end chapter/task/level")
    if not n["player_state"].startswith("idle ") or n["script_error"] is not None:
        raise ValueError("not idle under normal control at the end or active script error")
    motion = math.dist(sewer[::2], n["player"][::2])
    if not 3 <= motion <= 6:
        raise ValueError(f"last ordinary forward-and-release motion was {motion:.2f} m")
    first = ("mus-drk-n-enter-sewer-001", "mus-fln-n-enter-sewer-001")
    if tuple(lines[:2]) != first:
        raise ValueError(f"missing/incorrect actual sewer speech submission: {lines}")
    report = dict(route=seq, snow_checks=n.get("train_snow_beats"), sewer_motion_m=round(motion,2),
                opening_lines=lines[:2], retained_script_diagnostics=n["script_errors"],
                retained_missing_natives=n["missing_natives"])
    if post_flynn:
        report["from_checkpoint"] = True
    return report

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("log", type=Path)
    p.add_argument("--post-flynn", action="store_true", help="only qualify the train-wreck-burning-tree checkpoint suffix")
    args = p.parse_args()
    try:
        print(json.dumps(check(args.log, post_flynn=args.post_flynn),indent=2))
    except (OSError, ValueError, KeyError, IndexError, TypeError) as e:
        raise SystemExit(f"not qualified: {e}") from None
