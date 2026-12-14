#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare Museum upper-balcony guard submissions, not pixel-accurate motion.

Use the Continue inputs/trace flags of verify_nd_museum_melee_state.py plus
ND_TRACE_NPC_VISUAL=npc-courtyard-4, and the original PPU witness JSON from
replay_nd_museum_guard_pose.py.
"""
import argparse
import json
from pathlib import Path
import re

from verify_nd_museum_melee_state import captured
from verify_nd_museum_parallel_ai import states
from verify_nd_museum_well import require


def witness(path):
    p = json.loads(path.read_text())
    zero = "0" * 32
    base = "fffffffe00000001ffffc00000060000"
    require(
        p["guard"]["masks"]
        == {
            "0x1704c": base,
            "0x17068": zero,
            "0xb9f0": zero,
            "0xb9d8": base,
            "0x5684": base,
        },
        "unexpected aware joint masks",
    )
    decode = ["0x60004", "0x2140000", "0x0", "0x0"]
    blend_null = ["0xa0002", "0x1", "0x70006", "0x0", "0x1", "0x0", "0x2", "0x3f800000"]
    require(
        p["guard"]["commands"] == decode + 2 * blend_null,
        "original queue did not keep the bound base",
    )
    require(
        p["unbound"]["commands"] == ["0xa0002", "0x0"]
        and p["same-coverage-control"]["commands"] == decode,
        "negative controls failed",
    )


def has_base(layers):
    return any(
        row["clip"] == "grd-idle-c-nw" and not row.get("additive", False) and row["weight"] > 0
        for row in layers
    )


def samples(folder):
    pattern = re.compile(
        r"^nd-npc-visual t=(\S+) actor=d5c55b48 entity=(\d+) state=(\w+) layers=(.*)$"
    )
    result = {}
    with (folder / "run.log").open() as f:
        for line in f:
            m = pattern.match(line)
            if not m:
                continue
            t, actor, state, payload = m.groups()
            ms = round(float(t) * 1000)
            if 53184 <= ms <= 56864:
                key = (ms, actor)
                require(key not in result, "duplicate submission")
                result[key] = (state, json.loads(payload))
    return result


def verify(old, new):
    earlier, route0, old_result = captured(old)
    current, route1, new_result = captured(new)
    # Animation requests are submitted from a per-actor HashMap.
    # Compare (time, actor, clip, duration), not same-tick map order.
    # Keep the exact ordering for all non-animation events.
    def timeline(rows):
        return (
            [row for row in rows if not row[1].startswith("animate ")],
            sorted(row for row in rows if row[1].startswith("animate ")),
        )

    require(
        earlier == current and timeline(route0) == timeline(route1),
        "player approach or event trace changed",
    )
    require(
        old_result["script_errors"] == new_result["script_errors"],
        "script errors changed",
    )
    before, after = samples(old), samples(new)
    actors = {a for _, a in before}
    expected = {(t, a) for t in range(53184, 56865, 16) for a in actors}
    require(
        len(actors) == 2 and set(before) == set(after) == expected,
        "not a continuous head/body trace",
    )
    for key in sorted(expected):
        state, layers = before[key]
        state2, fixed = after[key]
        require(state == state2, "NPC state changed")
        if key[0] == 53184:
            require(
                state == "fd496248" and has_base(layers) and has_base(fixed),
                "no pre-transition idle",
            )
        else:
            require(
                state == "a05b6c4e" and not layers,
                "baseline missing-layer state not reproduced",
            )
            require(has_base(fixed), f"lost aware base at {key}")
    for actor in actors:
        times = {
            layer["time"]
            for (ms, entity), (_, layers) in after.items()
            if entity == actor and ms > 53184
            for layer in layers
            if layer["clip"] == "grd-idle-c-nw" and layer["weight"] > 0
        }
        require(len(times) == 230, "not advancing a live clip every tick")
    previous, updated = states(old), states(new)
    for section in ("sec-body-med-01", "sec-head-05"):
        name = section + ":npc-courtyard-5"
        require(
            previous[name]["visible"] and updated[name]["visible"],
            "not a visible submission",
        )
        require(
            not (previous[name].get("animation") or {}).get("layers"),
            "expected empty final guard",
        )
        require(
            has_base(updated[name]["animation"]["layers"]), "no base on final guard"
        )
    return dict(
        pre_action_updates=len(current),
        guard4_ticks=(len(expected) // 2) - 1,
        guard5_bound_sections=2,
        residual_errors=new_result["script_errors"],
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("old", "new", "original"):
        ap.add_argument(name, type=Path)
    args = ap.parse_args()
    witness(args.original)
    print(json.dumps(verify(args.old, args.new)))
