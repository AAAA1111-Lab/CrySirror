#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Replay two stationary sphere/rounded-hull pairs, then the retail Move response.

Inputs: BCAS20097 EBOOT.elf, the owner's uncompressed train-wreck-car-b.pak,
and the P197 retimed New Game replay with nd-player-step and nd-player-exit.
Use independent poses, not a feedback loop. Supply the two convex leaves and
the companion mesh in this prop only, not live masks or subsequent sweeps.
An independent moving-pair control compares edge normals before and after
one measured displacement, without feeding those into this Move replay.
The SPU interpreter uses approximate reciprocal arithmetic. No game data
or traces are stored in this file.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
import struct
import subprocess
from nd_original_post_fixture import fixture
from replay_nd_player_body import check, run

RANGES = [
    (0x17D8, 0x1BC0),
    (0x3DF8, 0x463C),
    (0x4A00, 0x4E74),
    (0x5610, 0x5680),
    (0x7920, 0x7FAC),
    (0x84F8, 0x853C),
    (0x8AC0, 0x8E6C),
    (0x8F78, 0xA4E8),
    (0xA550, 0xB67C),
    (0x11130, 0x112E4),
    (0x112E8, 0x114DC),
    (0x11720, 0x11B3C),
    (0x11CC0, 0x11F00),
]
CAR = "6f666dba50da53d31e723fdb2e90918502c6a9661905567120ebc34256778b16"


def leaves(raw):
    if hashlib.sha256(raw).hexdigest() != CAR:
        raise ValueError("expected uncompressed BCAS20097 train-wreck-car-b.pak")
    # List shape leaves, using the +40 local pointer fixups of this exact
    # installed pack. Preserve the SoA order of the original vertices.
    for offset, count in [(0x40CC0, 8), (0x40760, 10)]:
        assert struct.unpack_from(">I", raw, offset + 76)[0] == count
        assert struct.unpack_from(">I", raw, offset + 8)[0] == 0x13
        radius = struct.unpack_from(">f", raw, offset + 16)[0]
        points = [
            [
                struct.unpack_from(">f", raw, offset + 96 + i // 4 * 48 + k * 16 + i % 4 * 4)[0]
                for k in range(3)
            ]
            for i in range(count)
        ]
        yield radius, points


def triangles(raw):
    # Same pack, 0x1f3c0 hkpStorageExtendedMeshShape. One subpart,
    # zero triangle shell, 16-bit indices in eight-byte records.
    count = struct.unpack_from(">I", raw, 0x1F4A0 + 16)[0]
    assert count == 2325
    for i in range(count):
        idx = struct.unpack_from(">3H", raw, 0x33C60 + 8 * i)
        points = [struct.unpack_from(">3f", raw, 0x20770 + 16 * j) for j in idx]
        yield points, [(min(x), max(x)) for x in zip(*points)]


def rotate(frame, p):
    return [sum(frame[4 * j + k] * p[j] for j in range(3)) for k in range(3)]


def inverse(frame, p):
    return [sum((p[k] - frame[12 + k]) * frame[4 * j + k] for k in range(3)) for j in range(3)]


def inputs(log, step):
    ticks = {}
    with log.open() as f:
        for line in f:
            if line.startswith("nd-player-step tick="):
                t = int(line.split()[1][5:])
                if 24995 <= t <= 25010:
                    assert "prior=Support { entity: 1292, group: 1 }" in line
                    ticks[t] = [
                        json.JSONDecoder().raw_decode(line.split(" " + key + "=")[1])[0]
                        for key in ("pre", "post", "frame")
                    ]
            if line.startswith("nd-player-exit tick=25010 "):
                # Recover the prop bind offset in the support frame. 108
                # is the -Z face of the first leaf, triangulated by hull().
                face = next(
                    row[3]
                    for row in json.loads(line.split(" surfaces=")[1])
                    if row[:3] == [1292, 108, 19]
                )
                break
        else:
            raise ValueError("expected P197 retimed trace through tick 25010")
    assert list(ticks) == list(range(24995, 25011))
    frame = ticks[25010][2]
    offsets = []
    for v, i in zip(face, (6, 4, 0)):
        p = inverse(frame, v)
        offset = [a - b for a, b in zip(p, step[1][i])]
        offset[2] += step[0]
        offsets.append(offset)
    assert max(math.dist(offsets[0], o) for o in offsets) < 1e-5
    return offsets[0], ticks


def sphere_tolerances(g, u, execute):
    # Isolate the body of the original constructor and slot loop. In
    # particular the SPU default at 2A50 is not authoritative: 2DD8
    # through 2DEC copy slot+32, and 2E00/2E24 use slot+36.
    ctor, slots = u(0xE103A0), u(0xE1039C)
    config = u(ctor - 32764)
    assert config == u(slots - 32768)
    temp, out = 0x2390000, 0x2391000
    g.word(temp + 68, 0x2392000)
    for start, stop, registers in (
        (0x3AF5A0, 0x3AF65C, {29: config, 30: ctor}),
        (0x3AAC1C, 0x3AAC94, {6: out, 11: 5, 25: 2, 26: 5, 30: slots, 31: temp}),
    ):
        g.ok(f"Z0,{stop:x},4")
        for index, value in registers.items():
            g.ok(f"P{index:x}={value:016x}")
        execute(start, stop_at=stop)
        g.ok(f"z0,{stop:x},4")
    assert u(config + 7228) == u(config + 7232) == 0x34000000
    for slot in (out, out + 64):
        assert u(slot + 32) == u(slot + 36) == 0x34000000
    return struct.unpack(">f", g.read(out + 32, 4))[0]


def sweep_settings(g, u, execute):
    # 3B1C74, 3B1D54: world info then agent config. The intervening
    # 998F98 preset only writes +116/+120/+124. 3C6368 exports the
    # input via job+16; 2974..29F0 fetches *(*(job+16)+248).
    world_info, collision_input, settings = 0x2393000, 0x2394000, 0x2395000
    for lo, hi, regs in [
        (0x999244, 0x9992B4, {30: u(0xE11210), 31: world_info}),
        (0x9918D8, 0x991924, {3: settings, 24: world_info, 29: collision_input, 30: u(0xE1120C)}),
    ]:
        g.ok(f"Z0,{hi:x},4")
        for reg, v in regs.items():
            g.ok(f"P{reg:x}={v:016x}")
        execute(lo, stop_at=hi)
        g.ok(f"z0,{hi:x},4")
    assert u(collision_input + 248) == settings
    assert g.read(settings, 8) == g.read(world_info + 148, 8) == struct.pack(">fI", 0.01, 20)
    return struct.unpack(">fI", g.read(settings, 8))


def sweep_controls(exe, job, bind, mesh):
    # The three edge examples also exercise crysirror-physics without
    # any game assets. A small reachable positive gap reports t=0.
    inputs = []

    def request(center, points, step):
        values = [len(inputs), 0.15, 0.0, *center, 3, *(x for p in points for x in p), *step]
        inputs.append(" ".join(map(str, values)))

    for y, z in [
        (0.35, 0.104),
        (0.35, 0.1085),
        (0.35, 0.14),
        (0.159, 0.0),
        (0.161, 0.0),
        (0.9, 0.0),
    ]:
        request(
            (0.0, y, z), [(-1.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 0.0, -2.0)], (0.0, -0.7, 0.0)
        )

    # P199 T18273: measured carrier and two foot positions only.
    # Use the installed indexed triangles in their own local space.
    frame = [
        0.8043325,
        -0.014009088,
        -0.5940143,
        0.0,
        0.5936502,
        -0.02323699,
        0.8043875,
        0.0,
        -0.025071919,
        -0.9996317,
        -0.010373712,
        0.0,
        13.075855,
        -8.801168,
        -1.6452004,
        1.0,
    ]
    step = [-0.7 * frame[i] for i in (1, 5, 9)]
    for x, y, z in [(15.862292, -12.456989, 2.3194528), (15.860445, -12.457645, 2.317655)]:
        center = [c - b for c, b in zip(inverse(frame, (x, y + 0.35, z)), bind)]
        for index in (761, 770):
            request(center, mesh[index][0], step)
    lines = subprocess.check_output(
        [str(exe), str(job)], input="\n".join(inputs) + "\n", text=True
    ).splitlines()
    assert len(lines) == len(inputs)
    results = []
    for i, line in enumerate(lines):
        idx, start, swept, *value = line.split()
        assert (int(idx), int(start), int(swept)) == (i, 0, int(i != 5)), line
        results.append(list(map(float, value)))
    for hit, (ny, t) in zip(
        results,
        [
            (0.72233826, 0.34481183),
            (0.69314504, 0.35094652),
            (0.41292918, 0.40932238),
            (1.0, 0.0),
            (1.0, 0.011 / 0.7),
        ],
    ):
        assert abs(hit[1] - ny) < 1e-5 and abs(hit[3] - t) < 1e-5, hit
    edge = [(rotate(frame, hit[:3])[1], hit[3]) for hit in results[6:]]
    for i, (ny, t) in enumerate(edge):
        assert (ny > 0.707) == (i < 2), edge
        expected = (0.709444, 0.331676) if i < 2 else (0.692627, 0.334269)
        assert math.dist((ny, t), expected) < 1e-4, edge
    return edge


def solve(args):
    raw = args.car.read_bytes()
    hulls = list(leaves(raw))
    mesh = list(triangles(raw))
    bounds = []
    bind, ticks = inputs(args.trace, hulls[0])
    requests = []
    for t, (pre, _, frame) in ticks.items():
        for radius in (0.4, 0.5):
            for height in (radius, 1.8 - radius):
                p = inverse(frame, (pre[0], pre[1] + height, pre[2]))
                centre = [v - b for v, b in zip(p, bind)]
                nearby = [
                    (0.0, tri)
                    for tri, box in mesh
                    if all(a - radius <= x <= b + radius for (a, b), x in zip(box, centre))
                ]
                bounds.append((len(requests), len(nearby) + len(hulls)))
                for shell, points in hulls + nearby:
                    args_in = [
                        len(requests),
                        radius,
                        shell,
                        *centre,
                        len(points),
                        *(v for point in points for v in point),
                        0.0,
                        0.0,
                        0.0,
                    ]
                    requests.append(" ".join(map(str, args_in)))
    with fixture(
        args.elf, "HavokWwsSpherecast", RANGES, "nd_spu_body_contact.cpp", args.objdump, args.cxx
    ) as (_, exe, job):
        output = subprocess.check_output(
            [str(exe), str(job)], input="\n".join(requests) + "\n", text=True
        )
        # 2A2C loads 134B0; 2A44..2A50 install lane 2 at
        # input+160. A contacted plane reported to the start collector
        # at 4234 is not necessarily a lateral impact at 42FC.
        epsilon = run(args.elf, args.qemu, sphere_tolerances)
        assert job.read_bytes()[0x134B8:0x134BC] == struct.pack(">f", epsilon)
        settings = run(args.elf, args.qemu, sweep_settings)
        edge_motion = sweep_controls(exe, job, bind, mesh)
        probes = []
        inward = []
        for h in (0.49, 0.5):
            for k in (-1000.0, -2.0, -1.01, -1.0, -0.99, -0.5, 0.0, 1.0, 1000.0):
                probes.append(
                    " ".join(
                        map(
                            str,
                            [
                                len(probes),
                                0.5,
                                0.0,
                                0.0,
                                h,
                                0.0,
                                3,
                                -1.0,
                                0.0,
                                -1.0,
                                0.0,
                                0.0,
                                1.0,
                                1.0,
                                0.0,
                                -1.0,
                                0.02,
                                k * epsilon,
                                0.0,
                            ],
                        )
                    )
                )
                inward.append(k < -1.0)
        edge = subprocess.check_output(
            [str(exe), str(job)], input="\n".join(probes) + "\n", text=True
        ).splitlines()
        assert len(edge) == len(probes)
        for i, row in enumerate(edge):
            assert tuple(map(int, row.split()[:3])) == (i, 1, inward[i]), row
    rows = output.splitlines()
    assert len(rows) == len(requests)
    first = {}
    excess = mesh_starts = 0
    cases = []
    predictions = {}
    for t, (pre, post, frame) in ticks.items():
        for radius in (0.4, 0.5):
            pair = [[], []]
            for slot in range(2):
                start, count = bounds[2 * len(cases) + slot]
                for leaf in range(count):
                    row_id = start + leaf
                    idx, hit, sweep, *values = rows[row_id].split()
                    assert sweep == "0"
                    assert int(idx) == row_id
                    if hit == "1":
                        nx, ny, nz, dist = map(float, values)
                        if dist >= 0:
                            continue
                        if slot == leaf == 0:
                            first.setdefault(radius, t)
                        pair[slot].append(rotate(frame, (nx, ny, nz)) + [dist])
                        mesh_starts += int(leaf >= 2)
                # 17d8 collector, five closest signed starts per slot.
                excess += max(0, len(pair[slot]) - 5)
                retained = pair[slot][:5]
                for hit in pair[slot][5:]:
                    weakest = max(range(5), key=lambda i: retained[i][3])
                    if hit[3] < retained[weakest][3]:
                        retained[weakest] = hit
                pair[slot] = retained
            idx = f"{t}:{radius}"
            delta = [b - a for a, b in zip(pre, post)]
            cases.append((idx, radius, pre, delta, pair))
            # Select after clamping, preserving the first on equal lengths.
            corrections = [(-x * d, max(0.0, -y * d), -z * d) for x, y, z, d in pair[0] + pair[1]]
            predictions[idx] = max(
                corrections, key=lambda c: math.hypot(*c), default=(0.0, 0.0, 0.0)
            )
    assert first == {0.4: 24999, 0.5: 24997}, first
    result = run(args.elf, args.qemu, lambda g, u, e: check(g, u, e, cases))
    measured = {row["id"]: row["correction"] for row in result["supplied"]}
    errors = {key: math.dist(value, measured[key]) for key, value in predictions.items()}
    assert max(errors.values()) < 1e-5, errors
    for t, expected in [
        (25000, (0.029019, 0.0, 0.095392)),
        (25001, (0.069388, 0.081034, -0.020902)),
        (25010, (0.024302, 0.266339, -0.006801)),
    ]:
        assert math.dist(measured[f"{t}:0.5"], expected) < 1e-5
    return dict(
        scope="two hulls plus one mesh, not live world; trailing motion sweep supplied miss",
        requests=len(requests),
        query_mask_controls=4,
        initial_sweep_controls=len(probes),
        ppu_slot_tolerance=epsilon,
        ppu_sweep_settings=settings,
        edge_sweep_y_fraction=edge_motion,
        mesh_starts=mesh_starts,
        excess_starts=excess,
        ppu_controls=result["stationary_controls"],
        paired_samples=len(cases),
        max_error=max(errors.values()),
        first_step_overlap=first,
        corrections=measured,
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ("elf", "car", "trace"):
        cli.add_argument(name, type=Path)
    cli.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    cli.add_argument("--objdump", default="gobjdump")
    cli.add_argument("--cxx", default="c++")
    args = cli.parse_args()
    if not args.qemu:
        cli.error("qemu-system-ppc64 is required")
    print(json.dumps(solve(args), indent=2))
