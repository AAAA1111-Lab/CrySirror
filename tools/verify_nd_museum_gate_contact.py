#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Title > Continue and release from run into a front pair at the Museum gate.

Use two 7880 update runs with the full museum-lower-balcony-gate-contact track,
16 ms steps, trace flags ND_TRACE_{COVER_PAIR,GROUND_PAIR,TRAIN_ROUTE}=1,
ND_TRACE_TASK_WINDOW=5580:7880, ND_TRACE_NATIVES= (all). Then JSON outputs from
replay_nd_museum_ground_frame.py and replay_nd_museum_entry_motion.py --running.
For --stairs substitute the gate-stairs track, 9300 updates (including in
the task window), and --stairs on both guest probes. Intro root checks
condition on the requested primary; they do not prove the RNG or the
completion of a subsequent combo or the partner's separate tracks.
Checks first frame, 16 live roots, sync ownership, command times, not bone parity.
"""
import argparse, ast, math, re, json
from pathlib import Path
from hashlib import sha256
from replay_nd_museum_ground_frame import (
    NINE,
    RUNNER,
    MOVE_SECONDS,
    SIX,
    STAIR_RUNNER,
    STAIR_SECONDS,
    STAIR_YAW,
    SIX_YAW,
)
from verify_nd_museum_entry_motion import norm_error
from verify_nd_museum_gate import GATE, stage
from verify_nd_museum_gate_vault import SAVE, BOUND, TRACK
from verify_nd_museum_well import require, read_run, after


def data(folder, stairs=False, end_task=GATE):
    suffix, end, presses, start = (
        ("stairs", 9300, (8609, 8642, 8675), 137.728)
        if stairs
        else ("contact", 7880, (7366, 7399, 7432), 117.84)
    )
    save, track = [s.split()[0] for s in (folder / "prior").read_text().splitlines()]
    require(
        save == SAVE and sha256((folder / "input.json").read_bytes()).hexdigest() == track,
        "save/input hash",
    )
    inputs, events, native = read_run(folder)
    require(
        inputs
        == json.loads(TRACK.with_name(f"museum-lower-balcony-gate-{suffix}.json").read_text()),
        "wrong fixture",
    )
    milestones = stage(events, native, end_task)
    require(
        milestones[-1] == 91.152
        and after(events, milestones[-1], "animate fef33443 courtyard-1-vault-2") == 93.264,
        "entry regression",
    )
    roots = []
    contact = []
    bounds = []
    opens = []
    for line in (folder / "run.log").open():
        if line.startswith("nd-boundary "):
            bounds.append(line)
        elif line.startswith('ND_COVER_PAIR {"t":' + str(start) + ","):
            contact.append(json.loads(line.split(" ", 1)[1]))
        elif line.startswith("nd-open-"):
            opens.append(line.strip())
        elif m := re.match(
            r"nd-combo-root t=([\d.]+) seconds=([\d.]+) pos=(\[.+?\]) rot=(\[.+?\])", line
        ):
            if start <= float(m[1]) < round(start + 0.336, 3):
                roots.append((float(m[1]), float(m[2]), json.loads(m[3]), json.loads(m[4])))
    require([int(b.split()[1][5:]) for b in bounds] == list(range(5580, end)), "partial trace")
    require(
        [BOUND.match(bounds[i - 5580])[2] for i in presses] == ["10000000000000"] * 3,
        "buttons",
    )
    require(len(contact) == 1, "moving contact")
    c = contact[0]
    elapsed, peer, hero, other = (
        (STAIR_SECONDS, 0xDC476026, STAIR_RUNNER, SIX)
        if stairs
        else (MOVE_SECONDS, 0xE408DD9B, RUNNER, NINE)
    )
    require(
        c["state"][0] == "run"
        and abs(c["state"][1] - elapsed) < 1e-6
        and c["clip"]["clip"] == "move"
        and c["peer"]["id"] == peer
        and c["peer"]["hp"] == 100
        and math.dist(c["hero"], hero) < 1e-6
        and math.dist(c["peer"]["p"], other) < 1e-6,
        "unmatched hero/receiver",
    )
    if stairs:
        require(
            abs(c["yaw"] - STAIR_YAW) < 1e-6 and abs(c["peer"]["yaw"] - SIX_YAW) < 1e-6,
            "stair facing",
        )
        require(
            "nd-open-finish t=119.360 target=e408dd9b marker=0.333333 before=60 after=0" in opens,
            "#9 finish lost",
        )
    return bounds, c, roots, opens, events, native


def check(old, new, witness, roots, stairs=False):
    who, press, sync, clips, same, role, actor = (
        ("dc476026", 137.728, 138.064, "0b6ae433/1235e2f3", 3030, "backhand", 6)
        if stairs
        else ("e408dd9b", 117.840, 118.176, "05ddc2cf/1c82c40f", 1787, "haymaker", 9)
    )
    frame = f"nd-open-frame t={press:.3f} target={who} stage=0 "
    a, x, prior, first, _, _ = data(old, stairs)
    b, y, trace, current, _, _ = data(new, stairs)
    require(x == y and a[:same] == b[:same], "changed controls or previous state")
    require(
        not prior
        and any(
            l.startswith(frame) and l.endswith("predecessor=None" if stairs else "idle=None")
            for l in first
        ),
        "not failing control",
    )
    require(len(trace) == 21, "continuous intro")
    (f,) = json.loads(witness.read_text())
    require(
        f["primary"] == f"guard{actor}"
        and f["victim"] == actor
        and f["descriptor"] == "0xf40e30"
        and f["intro"] == "0x875656b6",
        "guest selection",
    )
    (raw,) = [l for l in current if l.startswith(frame)]
    point, q = ast.literal_eval(raw.split("entry=Some(")[1].split(") predecessor=")[0])
    require(
        "RetiringRun" in raw
        and math.dist(point, f["world_position"]) < 1e-5
        and norm_error(q, f["world_rotation"]) < 1e-5,
        "wrong frame",
    )
    guest = json.loads(roots.read_text())[f"hero-open-fw-rnh-{role}-enter"]
    require(len(guest) == 16, "guest length")
    if stairs:
        require(
            guest[5][-4] < 1
            and guest[6][-4] == 1
            and guest[6][-2] > 0
            and all(r[-5] == 0 and r[-4] == 1 for r in guest[7:13])
            and guest[12][-1] == 1
            and guest[13][-1] == 0,
            "retiring leaf wrap/detach",
        )
    dp = dq = 0.0
    for row, (clock, time, pos, rot) in zip(guest, trace):
        require(
            abs(clock - press - row[0] * 0.016) < 1e-5 and abs(time - row[0] * 0.016) < 1e-5,
            "clock divergence",
        )
        dp = max(dp, math.dist(row[2:5], pos))
        dq = max(dq, norm_error(row[5:9], rot))
    require(dp < 0.00008 and dq < 0.00001, "motion divergence")
    require(
        f"nd-open-points t={sync:.3f} target={who} before=100 after=80" in current
        and any(
            l.startswith(f"nd-open-sync t={sync:.3f} target={who} clips={clips}") for l in current
        ),
        "no shared handoff",
    )
    return dict(same_boundaries=same, clock=press, root_error_m=dp, rotation_error=dq, stage1=sync)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ("old", "new", "witness", "roots"):
        p.add_argument(arg, type=Path)
    p.add_argument("--stairs", action="store_true")
    args = p.parse_args()
    print(json.dumps(check(**vars(args)), indent=2))
