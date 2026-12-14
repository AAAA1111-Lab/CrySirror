#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Ground-to-ledge, BCAS20097: compare CrySirror's aim point with the PPU.

Run with the owner's EBOOT.elf and optionally an ND_TRACE_GROUND_ACQUIRE=1
log. Every record is a *single*, already world-resolved edge. By default,
6C5258 is supplied a miss. --clearance-edge 'Some(1324):0' --tick 20697
additionally compares a miss, an initial overlap and an interior hit at
the first 6CCB08 query for that one edge. Use ND_TRACE_TASK_WINDOW
covering the desired tick. All physical answers are injected. This is not an observation of what the retail
broad phase, a real world or the pose solver would ultimately choose.
"""
import argparse
import json
import math
import re
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run


def traced_edges(path, tick=None):
    def vectors(line):
        return [tuple(map(float, fields.split(","))) for fields in re.findall(r"Vec3\(([^)]+)\)", line)]

    request = 0
    active = tick is None
    with path.open(encoding="utf-8", errors="replace") as log:
        for line in log:
            if tick is not None and line.startswith("nd-boundary tick="):
                active = line.startswith(f"nd-boundary tick={tick} ")
                request = 0
            if not active:
                continue
            if line.startswith("nd-ground-acquire "):
                foot, aim = vectors(line)
                request += 1
            elif line.startswith("nd-ground-projection "):
                if not request:
                    raise ValueError("projection with no preceding acquire")
                a, b, top, wall = vectors(line)
                edge, flags = (field.split("=")[1] for field in line.split()[1:3])
                t = line.split(" t=")[1].strip()
                host = None if t == "None" else float(t.removeprefix("Some(").removesuffix(")"))
                yield request, edge, foot, aim, a, b, top, wall, int(flags, 16), host


def check(g, u, execute, trace, tick=None, clearance_edge=None):
    ctl, ref, edge, out = (0x2340000 + i * 4096 for i in range(4))
    reg = lambda i: int(g.cmd(f"p{i:x}"), 16)
    xyz = lambda address: unpack(">3f", g.read(address, 12))

    def load(foot, aim, a, b, top, wall, flags):
        g.write(ctl, bytes(256))
        g.word(ctl, 0xD813B8)
        g.write(ctl + 144, pack(">8f", *aim, 0, *foot, 1))
        g.write(edge, pack(">12f", *a, *b, *top, *wall))
        g.write(edge + 60, pack(">H", flags))
        g.write(ref, pack(">I", edge) + bytes(20))
        g.write(out, bytes(80))
        execute(0x6D5D60, ctl, ref, out)
        return xyz(out) if reg(3) else None

    def clear_controller(vtable, supplied, first_hit=-1.):
        g.word(ctl, vtable)
        g.write(ctl + 16, bytes(128))
        g.write(ref + 12, pack(">3f", *supplied))
        g.write(out, pack(">III", 1, 1, ref))
        g.ok("Z0,6c5258,4")
        casts = []
        try:
            execute(0x6CFE44, ctl, out, stop_at=0x6C5258)
            while reg(64) == 0x6C5258:
                lr = reg(67)
                assert lr in (0x6CCCA0, 0x4F6AC8) and len(casts) < 2
                value = first_hit if lr == 0x6CCCA0 else -1.
                row = dict(lr=hex(lr), start=xyz(reg(3)), delta=xyz(reg(4)),
                           filter=u(reg(7)), supplied_fraction=value)
                casts.append(row)
                # Save the actual input radius before replacing f1 with
                # the injected query return: stfs f1,4(r3); lfs f1,0(r3); blr.
                g.write(0x2600010, pack(">ff", value, float("nan")))
                g.write(0x2600020, bytes.fromhex("d0230004c02300004e800020"))
                g.ok("P3=0000000002600010")
                g.ok("P40=0000000002600020")
                g.cmd("c")
                row["radius"] = unpack(">f", g.read(0x2600014, 4))[0]
            assert reg(64) == 0x2000100
            assert reg(3) == (ref if first_hit < 0. else 0)
            return dict(accepted=reg(3) == ref, selector=hex(u(u(vtable + 0x8C))), casts=casts,
                        query_point=xyz(ctl + 124), action_point=xyz(ctl + 32 + 48))
        finally:
            g.ok("z0,6c5258,4")

    def case(a, b, wall=(0., 0., -1.)):
        return load((0., 0., 0.), (0., 0., 1.), (a[0], 2.5, a[1]), (b[0], 2.5, b[1]),
                    (0., 1., 0.), wall, 0xA004)

    tests = [
        ((-1., 1.), (1., 2.), (0., 2.5, 1.5)),
        ((0., 1.), (1., 1.), (0., 2.5, 1.)),
        ((1.8, 1.), (.8, 1.), (.9, 2.5, 1.)),
        ((.85, 1.), (1.85, 1.), None),
        ((.1, 1.), (.1, 2.), (.1, 2.5, 1.9)),
        ((-.1, 1.), (-.1, 2.), None),
        ((-1., 3.), (1., 3.), None),
        ((-1., 4.), (2.3, 0.), (.24764, 2.5, 2.48770)),
        ((.8, 1.), (1.8, 1.), (.9, 2.5, 1.)),
    ]
    assert case((-1., 4.), (2.3, 0.), (0., 0., 1.)) is None
    for a, b, expected in tests:
        value = case(a, b)
        assert (value is None) if expected is None else math.dist(value, expected) < 1e-5
    witnesses = [clear_controller(table, (.8, 2.5, 1.)) for table in (0xD813B8, 0xD81488)]
    for result in witnesses:
        assert math.dist(result["query_point"], (.8, 2.5, 1.)) < 1e-5
        assert math.dist(result["action_point"], (.9, 2.5, 1.)) < 1e-5

    rows = []
    clearance = []
    if trace:
        for req, name, foot, aim, a, b, top, wall, flags, host in traced_edges(trace, tick):
            result = load(foot, aim, a, b, top, wall, flags)
            predicted = None if host is None else tuple(x + host * (y - x) for x, y in zip(a, b))
            distance = math.dist(predicted, result) if predicted and result else None
            match = (predicted is result) if distance is None else distance < 1e-4
            rows.append(dict(request=req, edge=name, ppu=result, host=predicted,
                             error_m=distance, match=match))
            if name == clearance_edge:
                if result is None:
                    raise ValueError("specified edge did not project")
                for table in (0xD813B8, 0xD81488):
                    for fraction in (-1., 0., .02):
                        load(foot, aim, a, b, top, wall, flags)
                        outcome = clear_controller(table, result, fraction)
                        cast = outcome["casts"][0]
                        assert cast["filter"] == 474 and abs(cast["radius"] - .2) < 1e-6
                        assert cast["lr"] == "0x6ccca0"
                        assert len(outcome["casts"]) == (2 if fraction < 0. else 1)
                        clearance.append(outcome)
        if not rows:
            raise ValueError("no nd-ground-projection rows")
    if clearance_edge is not None and not clearance:
        raise ValueError("no matching clearance edge")
    return dict(scope="6D5D60 per supplied edge; single-edge controller with injected cast results",
                tick=tick, clearance=clearance,
                fixtures=len(tests) + 1, controllers=witnesses, checked=len(rows),
                mismatches=sum(not row["match"] for row in rows), rows=rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--trace", type=Path)
    parser.add_argument("--tick", type=int)
    parser.add_argument("--clearance-edge")
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = parser.parse_args()
    if (args.tick is not None or args.clearance_edge) and not args.trace:
        parser.error("trace options require --trace")
    if not args.qemu:
        parser.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf, args.qemu, lambda g, u, execute: check(g, u, execute, args.trace, args.tick, args.clearance_edge)), indent=2))
