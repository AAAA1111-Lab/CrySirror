#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Upper-balcony Continue, stationary SP intro; no claim on target selection, gameplay pose or defeat.

Pass pre/post run directories (verify_nd_museum_melee_state.py trace settings
plus ND_TRACE_GROUND_PAIR=1), then JSON outputs of replay_nd_museum_ground_frame.py
and replay_nd_museum_entry_motion.py respectively.
"""
import argparse
import ast
import json
import math
import re
from pathlib import Path

from verify_nd_museum_contact_lifetime import boundaries
from verify_nd_museum_melee_state import EVENT, captured
from verify_nd_museum_well import require


def norm_error(a, b):
    return min(math.dist(a, b), math.dist(a, [-x for x in b]))


def positions(lines):
    return {
        int(m[1]): json.loads(m[2])
        for line in lines
        if (m := re.match(r"nd-boundary tick=(\d+).*? pos=Some\((\[.+?\])\)$", line))
    }


def check(old, new, frames, roots, sync=None):
    frames = json.loads(frames.read_text())
    require(
        [f["descriptor"] for f in frames] == ["0xf40e30"] * 3 + ["0xf498f0", "0xf49e50"],
        "unexpected original selector / controls",
    )
    f = frames[0]
    require(
        f["primary"] == "guard5"
        and f["difficulty"] == 2
        and f["profile_override"] is None
        and f["victim"] == 5
        and f["intro"] == "0x875656b6"
        and f["roles"][1] == ["0x6d5355d4", "0x7cfade87"],
        "wrong intro",
    )
    orig = json.loads(roots.read_text())
    for action in ("haymaker", "backhand"):
        rows = orig[f"hero-open-fw-rnh-{action}-enter"]
        require(
            len(rows) == 16
            and all(abs(r[5]) + abs(r[7]) < 1e-6 for r in rows)
            and all(
                i == r[0] and abs(r[1] - min(1, i * 0.016 / 0.2)) < 1e-5 for i, r in enumerate(rows)
            ),
            "wrong original clocks",
        )
    rows = orig["hero-open-fw-rnh-haymaker-enter"]
    a, events0, oa = captured(old)
    b, events1, ob = captured(new)
    require(a == b, "changed pre-press controls or position")
    before, after = boundaries(old), boundaries(new)
    require(before[:2491] == after[:2491], "VM divergence before contact")
    for result in (oa, ob):
        require(
            not result["script_errors"]
            and result["log"].count("npc-death 0xd5c55b48, 5 active script listeners") == 1,
            "#4 contact regression",
        )
    x, y = positions(before), positions(after)
    delta = math.dist(x[3490], x[3491])
    require(delta > 1.97, "not the failing baseline")
    with (new / "run.log").open() as log:
        trace = []
        entries = []
        moves = []
        for line in log:
            if m := re.fullmatch(
                r"nd-open-sync t=([\d.]+) target=(\w+) clips=(\w+)/(\w+) frame=Some\((.+)\)\n?",
                line,
            ):
                moves.append(
                    (float(m[1]), m[2], [int(x, 16) for x in m.group(3, 4)], ast.literal_eval(m[5]))
                )
            if m := re.match(
                r"nd-open-frame t=55\.824 target=d10446ff stage=0 entry=Some\((.+?)\) (?:idle|predecessor)=Some\(",
                line,
            ):
                entries.append(ast.literal_eval(m[1]))
            if m := re.match(
                r"nd-combo-root t=([\d.]+) seconds=([\d.]+) pos=(\[.+?\]) rot=(\[.+?\])", line
            ):
                trace.append((float(m[1]), float(m[2]), json.loads(m[3]), json.loads(m[4])))
    require(
        len(entries) == 1
        and math.dist(entries[0][0], f["world_position"]) < 1e-5
        and norm_error(entries[0][1], f["world_rotation"]) < 1e-5,
        "incorrect original anchor",
    )
    require(len(trace) >= len(rows), "missing continuous placed roots")
    if sync:
        witness = json.loads(sync.read_text())
        require([r["start"] for r in witness] == ["0x1844", "0x18b0"], "wrong intro rows")
        for r in witness:
            require(
                r["rate"] == 3
                and len(r["phase"]) == 21
                and r["phase"][-1] == 1
                and all(abs(x - 0.048 * (i + 1)) < 1e-5 for i, x in enumerate(r["phase"][:-1]))
                and r["stage"] == 2
                and r["switch_phase"] == 0
                and r["frame_retained"],
                "wrong dispatch",
            )
        require(
            len(moves) == 1
            and moves[0][1] == "d10446ff"
            and moves[0][2] == [int(x, 16) for x in witness[1]["role_ids"]]
            and moves[0][3] == entries[0],
            "missing or different sync",
        )
        dt = len(witness[1]["phase"])
        require(
            len(trace) > dt + 1
            and abs(moves[0][0] - 55.824 - 0.016 * dt) < 1e-6
            and abs(trace[dt][0] - moves[0][0]) < 1e-6
            and trace[dt][1] == 0
            and abs(trace[dt + 1][1] - 0.016) < 1e-6
            and abs(trace[dt - 1][1] - 0.320) < 1e-6,
            "timing",
        )
        require(ob["log"].count(EVENT) == 1, "re-issued player event")
        for actor, role in (("cde4b742", "hero"), ("d10446ff", "npc")):
            prefix = f"animate {actor} {role}-open-fw-rnh-haymaker "
            require(not any(x.startswith(prefix) for _, x in events0), "baseline already advances")
            require(
                [t for t, x in events1 if x.startswith(prefix)] == [moves[0][0]],
                "unresolved sync clip",
            )
        print(
            "Paired sync: intro +%d ticks, one player event, both clips at %.3f" % (dt, moves[0][0])
        )
    e = []
    q = []
    w = []
    for (i, weight, px, py, pz, *tail), (t, elapsed, p, rot) in zip(rows, trace):
        require(abs(elapsed - 0.016 * i) < 1e-5, "phase gap")
        e.append(math.dist([px, py, pz], p))
        q.append(norm_error(tail[:4], rot))
        w.append(math.dist([px, py, pz], y[3491 + i]))
    print(
        json.dumps(
            dict(
                press_frame=3490,
                samples=len(e),
                old_jump_m=delta,
                new_jump_m=math.dist(y[3490], y[3491]),
                first_step_m=math.dist(y[3491], y[3492]),
                max_root_error_m=max(e),
                max_quat_error=max(q),
                max_published_error_m=max(w),
            ),
            indent=2,
        )
    )
    require(
        max(e) < 0.0001 and max(q) < 0.0001 and max(w) < 0.001,
        "original root or publication mismatch",
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("old", "new", "frames", "roots"):
        parser.add_argument(key, type=Path)
    parser.add_argument(
        "--sync", type=Path, help="replay_nd_museum_sync.py result; require automatic handoff"
    )
    check(**vars(parser.parse_args()))
