#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 courtyard: press stream through the first barrier, not the lift.

Supply previous P292 gate-stairs run, extended barrier run and original
--third selector output matched to this run. Inputs: identical headers
to verify_nd_museum_gate_signals.py with a 11560 tick endpoint, plus
ND_TRACE_GRIP=1 ND_TRACE_GROUND_FROM=5580 ND_TRACE_GROUND_ACQUIRE=1.
Use --input PATH to concatenate gate-stairs and the exact barrier suffix.
No save, game, or rendered material is included. This check does not
accept claims that the alarm climb or second yard was completed.
"""
import json, sys
from pathlib import Path
from hashlib import sha256
from verify_nd_museum_gate import stage
from verify_nd_museum_gate_vault import BOUND, TRACK, SAVE
from verify_nd_museum_well import require, read_run, after, pressed
from verify_nd_museum_gate_signals import tracks


def fixture():
    def records(s):
        return json.loads(TRACK.with_name(s + ".json").read_text())

    return records("museum-lower-balcony-gate-stairs") + records("museum-gate-barrier-suffix")


def bounds(f):
    return [l for l in (f / "run.log").open() if l.startswith("nd-boundary ")]


def verify(old, new, original):
    save, hash_ = [x.split()[0] for x in (new / "prior").read_text().splitlines()]
    require(
        save == SAVE and sha256((new / "input.json").read_bytes()).hexdigest() == hash_,
        "save, delta",
    )
    a, b, c = read_run(old)
    x, y, z = read_run(new)
    require([d for d in x if d["frame"] < 9300] == a and x == fixture(), "input prefix or suffix")
    require(
        [d["frame"] for d in x if d["frame"] >= 9300 and d.get("pressed")] == [11393]
        and pressed(x, 11393) == ["space"],
        "only one fresh input",
    )
    l, m = bounds(old), bounds(new)
    require([int(s.split()[1][5:]) for s in m] == list(range(5580, 11560)), "missing gameplay")
    same = 8641 - 5580 + 1
    require(m[:same] == l[:same], "changed prefix")
    require(tracks(old) == tracks(new), "changed Flynn track")
    require(stage(y, z, z["task"])[-1] == 91.152, "wrong gate task")
    real = json.loads(original.read_text())
    require(
        len(real) == 1 and real[0]["point_error_m"] < 2e-5 and real[0]["rotation_error"] < 3e-6,
        "matched frame",
    )
    lines = [
        s.strip()
        for s in (new / "run.log").open()
        if s.startswith("nd-open-") and "target=dc476026" in s
    ]
    for part in [
        "nd-open-sync t=138.064 target=dc476026 clips=0b6ae433/1235e2f3",
        "nd-open-buffer t=138.256 target=dc476026 previous=0.264000 accepted=true",
        "nd-open-follow t=138.400 target=dc476026 phase=0.504000 clips=f021bf73/7f6155a5",
        "nd-open-buffer t=138.784 target=dc476026 previous=0.368000 accepted=true",
        "nd-open-follow t=138.912 target=dc476026 phase=0.512000 clips=d6e8bd1f/e7365660",
        "nd-open-finish t=140.416 target=dc476026 marker=1.500000 before=60 after=0",
    ]:
        require(sum(line.startswith(part) for line in lines) == 1, part)
    t = after(y, 0, "task change to museum-courtyard-1-open-gate")
    require(t == 143.936, "unexpected transition")
    entered = after(y, t, "region enter rgn-gate-igcs-1")
    # Stage::log includes 'camera ' and 'animate ', but not
    # 'animated camera ...' in the train-route log. Use native dispatch.
    calls = []
    grips = []
    with (new / "run.log").open() as trace:
        for line in trace:
            if line.startswith("[native ") and "Some((59346dd5, 66001c3c)):" in line:
                calls.append(line.rstrip())
            if line.startswith("nd-grip-input tick="):
                grips.append(line)
    camera = entered
    require(
        f"[native {camera:.2f}] Some((59346dd5, 66001c3c)): (camera-enable [ffb75566, 9cbea779, 00000000, 0000000c])"
        in calls,
        "activated shot",
    )

    a, b = [
        after(y, camera, f"animate {k} gate-barrier-{v} ")
        for k, v in [("fef33443", "flynn"), ("cde4b742", "drake")]
    ]
    require(a == b, "barrier not paired")
    release = after(y, a, 'camera release Some("59346dd5")')
    task = after(y, release, "task change to museum-courtyard-1-gate-sentry")
    require(abs(release - a - 712 / 30) < 0.05, "clip duration")
    require(z["task"] == "museum-courtyard-1-gate-sentry", "unexpected end")
    require(
        f"[native {release:.2f}] Some((59346dd5, 66001c3c)): (camera-fade-out [ffb75566, 40000000])"
        in calls,
        "timed release",
    )
    require(
        after(y, task, "player cinematic handoff at [-137.36, 7.49, 63.74]") == release,
        "lost root at end",
    )
    t = after(y, task, "player state run-climb-ledge-grab-close ")
    require(t == 182.272, "neutral jump")
    t = after(y, t, "player state climb-ledge-grab-mid-jump-close ")
    t = after(y, t, "player state ledge-grab-climb ")
    t = after(y, t, "player state ledge-grab ")
    late = [g for g in grips if int(g.split()[1][5:]) >= 11393]
    require([int(g.split()[1][5:]) for g in late] == list(range(11421, 11560)), "lost contact")
    require(
        all(
            "edge=11 " in g and "body=Some(" in g and "p0=Vec3(-140.34575, 9.247221, 63.9)" in g
            for g in late
        ),
        "not held gate geometry",
    )
    return dict(
        held=len(late),
        same=same,
        entrance=entered,
        camera=camera,
        barrier=a,
        release=release,
        sentry=task,
        final=m[-1],
    )


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--input":
        with Path(sys.argv[2]).open("x") as file:
            json.dump(fixture(), file)
    elif len(sys.argv) == 4:
        print(json.dumps(verify(*map(Path, sys.argv[1:]))))
    else:
        raise SystemExit(__doc__)
