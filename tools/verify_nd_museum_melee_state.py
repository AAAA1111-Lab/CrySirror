#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Check a real Museum Continue through the split upper guard interaction.

Arguments: pre-notification, notification-only, corrected run directories,
then JSON witnesses from replay_nd_museum_melee_state.py and
replay_nd_museum_event_payload.py. Normal inputs; ND_TRACE_TASK_WINDOW=1000:3970,
ND_TRACE_TRAIN_ROUTE=1. This does not test full combat, player alignment, or
uninterrupted progression from earlier chapters.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re

from audit_nd_campaign_tasks import sid
from verify_nd_museum_well import read_run, require

EVENT = "player-pair 46176a87 target d10446ff, 1 active script listeners"
PREFIX = "museum-courtyard-1-"
SAVE = "f00d70671846a3b31640a095459675fee0d6171fc6aa0e583375d6544b860577"
TRACK = "41fb172ab6dfb502f099b9902c4f319366235df5e136518cc188b7dc82283ffa"


def witnesses(pair, payload):
    rows = json.loads(pair.read_text())
    args = json.loads(payload.read_text())
    require(
        len(rows) == 14
        and {(r["index"], r["actor"]) for r in rows}
        == {(i, actor) for i in range(31, 38) for actor in ("d5c55b48", "d10446ff")},
        "wrong descriptor set",
    )
    for row in rows:
        require(
            (row["event"], row["arg_type"], row["packet_type"]) == ("0x46176a87", 3, 1),
            "wrong notification",
        )
        require(
            row["polls"]
            == [
                [1, 0.0, 1, 0],
                [2, 0.0, 1, 0],
                [2, 0.8999, 1, 0],
                [2, 0.9, 0, 0],
                [2, 1.0, 0, 0],
                [3, 0.0, 0, 0],
            ],
            "wrong partner gate",
        )
        if row["index"] == 35:
            family = "open-fw-rnh-haymaker"
            require(row["name"] == family and row["row"] == "0xf4f920", "wrong entry")
    for name in ("npc-courtyard-4", "npc-courtyard-5"):
        ids = (
            name,
            f"pos-flynn-{name}-kill-1",
            "ss-museum-courtyard-1-flynn-controller-1",
        )
        require(
            args[name]
            == [
                dict(tag=3, value=f"{sid(s):08x}", symbol=f"{sid(s):08x}") for s in ids
            ],
            "incorrect symbol encoder/reader",
        )


def captured(folder):
    actions, events, native = read_run(folder)
    require(
        hashlib.sha256((folder / "input.json").read_bytes()).hexdigest() == TRACK,
        "changed input track",
    )
    require((folder / "prior").read_text().split()[0] == SAVE, "different v3 save")
    require(
        actions[-2] == {"frame": 3490, "down": ["z"], "pressed": ["z"]},
        "missing Square",
    )
    ticks = {}
    with (folder / "run.log").open() as log:
        for line in log:
            if m := re.match(
                r"nd-boundary tick=(\d+) ms=(\d+).*? keys=([^ ]+)(?: pos=(.*))?$",
                line.strip(),
            ):
                tick = int(m[1])
                require(
                    tick not in ticks and int(m[2]) == tick * 16,
                    "duplicate or irregular tick",
                )
                ticks[tick] = (m[3], m[4])
    require(list(ticks) == list(range(1000, 3970)), "incomplete boundary trace")
    require(
        (7.984, "task change to menu") in events
        and (17.584, "task change to " + PREFIX + "traversal-to-upper-balcony")
        in events
        and (46.176, "task change to " + PREFIX + "upper-balcony") in events
        and (53.184, "region enter rs-force-sighting-1") in events,
        "wrong route",
    )
    require(not native["missing_natives"], "unresolved native")
    for actor, role in (("cde4b742", "hero"), ("d10446ff", "npc")):
        require(
            (55.824, f"animate {actor} {role}-open-fw-rnh-haymaker-enter 0.33s")
            in events,
            "not the same pair entry",
        )
    return [ticks[i] for i in range(1175, 3491)], events, native


def verify(before, intermediate, corrected):
    a, _, old = captured(before)
    b, _, mid = captured(intermediate)
    c, events, result = captured(corrected)
    require(a == b == c, "approach changed before pair")
    require(
        EVENT not in old["log"] and not old["script_errors"],
        "old run did not reproduce",
    )
    for n in (mid, result):
        require(
            n["log"].count(EVENT) == 1
            and any("PLAYER MELEED NPC 5" in x for x in n["log"]),
            "partner did not receive #5",
        )
    require(
        len(mid["script_errors"]) == 5 and any("BAD TARGET" in x for x in mid["log"]),
        "notification-only negative control missing",
    )
    require(
        not any("BAD TARGET" in x or "OUR TARGET NPC" in x for x in result["log"]),
        "bad partner target persists",
    )
    route = [
        s
        for s in (corrected / "run.log").read_text().splitlines()
        if s.startswith("scripted-nav 55.840")
    ]
    require(
        len(route) == 1
        and "target=[-106.8479, 12.50764, 41.97726]" in route[0]
        and "goal_poly=Some((4, 0))" in route[0]
        and "path=Some(" in route[0],
        "wrong move-to target on opposite guard",
    )
    pair = [
        (t, s)
        for t, s in events
        if t >= 55.824 and s.startswith(("animate fef33443", "animate d5c55b48"))
    ]
    require(
        sorted(pair)
        == sorted(
            [
                (56.864, "animate fef33443 flynn-stealth-choke 2.60s"),
                (56.864, "animate d5c55b48 flynn-stealth-choke-guard 2.30s"),
            ]
        ),
        "missing or unpaired helper action",
    )
    require(
        "npc-death 0xd5c55b48, 5 active script listeners" in result["log"],
        "no script notification for opposite guard",
    )
    from verify_nd_museum_parallel_ai import states

    sections = states(corrected)
    for section in ("sec-head-03", "sec-body-med-01"):
        record = sections[section + ":npc-courtyard-4"]
        require(
            record["visible"]
            and any(
                l["clip"] == "flynn-stealth-choke-guard"
                and l["weight"] > 0
                and l["time"] > 2.0
                for l in record["animation"]["layers"]
            ),
            "actor submission did not consume its own clip",
        )
    # This is separate from the event payload regression. A verified defect
    # stays visible here; --require-clean is the full script criterion.
    residual = result["script_errors"]
    require(
        not residual
        or residual == ["npc-override-contact-status: Can't find npc: 0xd5c55b48"],
        "unexpected errors after the partner action",
    )
    return {
        "matched_pre_action_updates": len(c),
        "paired_entries": pair,
        "remaining_errors": residual,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("old", "middle", "new", "pair", "payload"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--require-clean", action="store_true")
    args = parser.parse_args()
    witnesses(args.pair, args.payload)
    report = verify(args.old, args.middle, args.new)
    print(json.dumps(report))
    if args.require_clean:
        require(not report["remaining_errors"], "residual script errors")
