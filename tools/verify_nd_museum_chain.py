#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Verify the matched SP first follow-up, not a completed encounter.
Inputs: failing and candidate lower-balcony replay directories, and
replay_nd_museum_chain.py EBOOT.elf fixtures candidate/run.log output.
"""
from pathlib import Path
import json, sys, re, math
from verify_nd_museum_contact_lifetime import boundaries
from verify_nd_museum_entry_motion import positions
from verify_nd_museum_melee_state import EVENT, SAVE
from verify_nd_museum_well import read_run, require


def verify(old, new, probe):
    a, b = boundaries(old), boundaries(new)
    track = (new / "input.json").read_bytes()
    require(track == (old / "input.json").read_bytes(), "inputs differ")
    require(
        [
            k["frame"]
            for k in json.loads(track)
            if "z" in k.get("pressed", []) and k["frame"] >= 3379
        ]
        == [3490, 3523],
        "not the matched test",
    )
    require(len(a) == len(b) == 2970 and a[:2523] == b[:2523], "different prefix")
    x, y = positions(a), positions(b)
    before = (old / "run.log").read_text()
    after = (new / "run.log").read_text()
    require(
        "nd-open-frame t=56.352 target=d10446ff stage=2 entry=None" in before,
        "not the immediate transition",
    )
    require(
        "nd-open-frame t=56.352" not in after
        and after.count("nd-open-buffer t=56.352 target=d10446ff previous=0.264000 accepted=true")
        == 1,
        "input lost or bypassed",
    )
    require(
        re.findall(r"^nd-open-points .*", after, re.M)
        == [
            "nd-open-points t=56.160 target=d10446ff before=100 after=80",
            "nd-open-points t=56.496 target=d10446ff before=80 after=60",
        ],
        "receiver payment at wrong time",
    )
    reports = json.loads(probe.read_text())
    require(len(reports) == 1, "need the matched position probe")
    guest = reports[0]
    require(
        (guest["edge"], guest["advance"], guest["row"]) == (12, 21, "0x2740")
        and guest["point_error_m"] < 2e-5
        and guest["rotation_error"] < 3e-6,
        "locator",
    )
    require(after.count("nd-open-follow t=56.496 target=d10446ff") == 1, "wrong handoff")
    for role, id in [("hero", "cde4b742"), ("npc", "d10446ff")]:
        require(
            after.count(f"train-route 56.496 animate {id} {role}-open-fw-idhs-bent-punch-head ")
            == 1,
            "wrong role",
        )
    for folder in (old, new):
        require((folder / "prior").read_text().split()[0] == SAVE, "different v3 save")
    _, _, result = read_run(new)
    require(
        not result["script_errors"]
        and result["log"].count(EVENT) == 1
        and result["log"].count("npc-death 0xd5c55b48, 5 active script listeners") == 1,
        "script/partner regression",
    )
    jump = lambda p, t: math.dist(p[t], p[t + 1])
    return dict(
        old_edge_m=jump(x, 3523),
        new_edge_m=jump(y, 3523),
        new_handoff_m=jump(y, 3532),
        peak_step_m=max(jump(y, j) for j in range(3523, 3553)),
        locator_error_m=guest["point_error_m"],
        quat_error=guest["rotation_error"],
    )


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    print(json.dumps(verify(*map(Path, sys.argv[1:])), indent=2))
