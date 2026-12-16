#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check the lifetime of the two starts of ss-flynn-kills-1.

Inputs: two 9300-step / 16 ms title Continue runs (same flags, save
and gate-stairs fixture as verify_nd_museum_gate_contact.py --stairs),
plus the JSON emitted by replay_nd_track_signals.py. Not an assertion
about live console timings, camera, or the separate player's follow-up.
"""
import argparse, json, re
from pathlib import Path
from verify_nd_museum_gate_contact import data
from verify_nd_museum_well import require


def tracks(folder):
    pattern = re.compile(
        r"^\[native ([\d.]+)\] Some\(\(2cedb59f, 66001558\)\): "
        r"\((wait-for|wait-frames|signal|go|npc-die) \[([0-9a-f]+)[,\]]"
    )
    with (folder / "run.log").open() as f:
        return [(float(m[1]), m[2], m[3]) for l in f if (m := pattern.match(l))]


def activation(t0, actor, *, stale=False):
    result = [(t0, "wait-frames", "0000003c"), (t0, "wait-for", "1997397e")]
    end = t0
    if not stale:
        end = 59.55 if actor == "d5c55b48" else 144.54
        result.extend(
            [
                (round(t0 + 2, 2), "npc-die", actor),
                (round(t0 + 2, 2), "signal", "c793118b"),
                (end, "signal", "1997397e"),
            ]
        )
    return result + [(end, "wait-for", "c793118b"), (end, "go", "d2249ec5")]


def check(old, new, guest):
    g = json.loads(guest.read_text())
    require(
        g["fresh"] == g["other"] == g["reused"] == [0] * 4
        and g["queued"] == [3, 0, 0, 0]
        and g["same"] == g["2"] == [0, 2, 1, 1]
        and g["pulse"] == g["forgotten"] == [0, 1]
        and g["cleared"] == [0, 0],
        "guest signal lifetime",
    )
    a, c, r, o, _, n = data(old, True)
    b, d, s, p, e, m = data(new, True, "museum-courtyard-1-open-gate")
    same = round(141.936 / 0.016) - 5580
    require(a[:same] == b[:same] and (c, r, o) == (d, s, p), "changed approach or active pair")
    first = activation(56.94, "d5c55b48")
    require(
        tracks(old) == first + activation(141.94, "d8867d91", stale=True), "expected stale control"
    )
    current = tracks(new)
    require(current == first + activation(141.94, "d8867d91"), "track lifetime")
    require(
        sum(line.startswith("npc-death 0xd8867d91,") for line in m["log"]) == 1
        and not any(line.startswith("npc-death 0xd8867d91,") for line in n["log"]),
        "Flynn receiver was not changed",
    )
    require(
        (143.936, "task change to museum-courtyard-1-open-gate") in e, "script gate did not advance"
    )
    return {"prefix": same, "second": current[len(first) :], "task": m["task"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("old", "new", "guest"):
        parser.add_argument(name, type=Path)
    print(json.dumps(check(**vars(parser.parse_args()))))
