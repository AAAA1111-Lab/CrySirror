#!/usr/bin/env python3
"""Check original world-space anchors at the vista handoff; no game running or graphics required.

Supply separate ND_POSE_PROBE_DIR directories for ordinary vista entrance samples at
61.984, 62.000, 62.016, the paired right-input 62.016, and 65.856 seconds.
These are original package coordinates, not a PS3 video comparison. No
assumption about an ankle height or arbitrary scene-wide floor is made.
"""
import argparse
import json
import math
from pathlib import Path


def load(folder):
    return json.loads((Path(folder) / "contact.json").read_text())


def point(sample, owner, index, vertex=0):
    return next(v[3][vertex] for v in sample["surfaces"] if v[0] == owner and v[1] == index)


def require(ok, reason):
    if not ok:
        raise SystemExit("FAIL: " + reason)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("outgoing", "incoming", "next", "right", "progress"):
        p.add_argument(name)
    args = p.parse_args()
    samples = [load(v) for v in vars(args).values()]
    deck_id = next(int(k) for k, v in samples[0]["surface_owners"].items() if v["name"] == "sham-plat-1")
    for s in samples:
        require(s["surface_owners"][str(deck_id)]["name"] == "sham-plat-1", "wrong platform")
        require(math.dist(point(s, 0, 18420), (-130.37431, 35.33007, -94.05962)) < .005,
                "fixed vista scenery changed or sample taken in wrong level")
    clips = [next(shot for shot in s["shots"] if shot["id"] == 0xc68c7541) for s in samples]
    for clip, name, phase in zip(clips, ["platform-building-begin-collapse"] + ["building-collapse"] * 4,
                                  [9.584, 0, .016, .016, 3.856]):
        require(clip["name"] == name and abs(clip["t"] - phase) < .002, "mismatched clip phase")
    deck = [point(s, deck_id, 194) for s in samples]
    require(math.dist(deck[0], deck[1]) < .05 and math.dist(deck[1], deck[2]) < .05,
            "platform discontinuity")
    require(math.dist(deck[4], (-108.755, 43.097, -75.344)) < .05,
            "platform translated away from original world coordinates")
    require(math.dist(deck[2], deck[3]) < .002, "movement input moved the deck")
    dx = math.dist(samples[2]["root"], samples[3]["root"])
    require(dx > .01, "player did not respond on the first gameplay tick")
    print(f"PASS: floor handoff {math.dist(deck[0], deck[1]):.5f} m, first input delta {dx:.5f} m")
    print("Separate open checks: visible actor snap, live-passenger support, surviving the slide.")


if __name__ == "__main__":
    main()
