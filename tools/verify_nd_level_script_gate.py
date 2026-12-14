#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compare paired 920-step post-Chloe native reports (P255 and P256).

Start train-wreck-boxcar-1-wake-up using the same installed game, keyboard
track train-wreck-first-wake-to-museum.json, empty profiles, 16 ms ticks,
--frames 920 --headless --no-audio. This is an exact regression test, not
a general silence check: it also checks what *should* remain resident.
See replay_nd_level_script_gate.py for the independent retail PPU test.
"""

import argparse
import json
from pathlib import Path


def native(path):
    with path.open() as log:
        for line in log:
            if line.startswith('{"output":'):
                return json.loads(line)["runtime"]["sessions"][0]["native"]
    raise ValueError(f"missing final player report in {path}")


PREMATURE = [
    "ss-museum-start-flynn-controller-1: state script 0x744bd3ae is not loaded",
    "ss-flashlight-controller-2: state script 0x447cc724 is not loaded",
    "ss-start-hint-controller-1: state script 0xafa35610 is not loaded",
    "ss-sewer-start-1: state script 0x08e12321 is not loaded",
    "region rs-flynn-well-climb-1 state script 0xd626551a is not loaded",
    "region rgn-control-hint-1 state script 0x5223ec74 is not loaded",
]


def check(before, after):
    if before["script_errors"] != PREMATURE or after["script_errors"]:
        raise ValueError("expected precisely six failed museum starts before, none after")
    if after["script_error"] is not None or after["missing_natives"]:
        raise ValueError("unresolved script or native error")
    if (after["task"], after["level"]) != ("train-wreck-boxcar-1", "train-wreck-b"):
        raise ValueError("not in the live boxcar after wake-up")
    sewer = "museum-sewer-start"
    if sewer not in after["packages"] or not any(
        name == "level-load-train-wreck-first-1" and scheme == 4
        and sewer in shown and sewer in hidden
        for name, scheme, shown, hidden in after["load_regions"]
    ):
        raise ValueError("missing overlap between residency and no-display sets")
    for key in ("level", "task", "player", "player_state", "load_regions",
                "packages", "levels", "loaded", "missing_natives", "script_error"):
        if before[key] != after[key]:
            raise ValueError(f"unexpected change in {key}")
    # Seven descriptors: six rejected, one originally resolved in ss-global.
    # Require exactly that specific process to disappear, not merely one fewer.
    reflection = "8bf07522:8e93ac28"  # rs-302-to-303-refl-3 at +464A0
    expected = [state for state in before["states"] if state != reflection]
    if (before["states"].count(reflection) != 1 or expected != after["states"]
            or before["processes"] != after["processes"] + 1):
        raise ValueError("expected only the cached museum reflection process to disappear")
    for current in (before, after):
        if [(entry["task"], entry["state"]) for entry in current["parallel_task_scripts"]] != [
            ("train-wreck-weather", "3ed2be7a")
        ]:
            raise ValueError("weather state changed")
    return {"retained_packages": len(after["packages"]), "errors_before": len(PREMATURE),
            "errors_after": 0, "deferred_state": reflection, "player": after["player"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(check(native(args.before), native(args.after)), indent=2))
    except (OSError, ValueError, KeyError, IndexError, TypeError) as error:
        raise SystemExit(f"not qualified: {error}") from None
