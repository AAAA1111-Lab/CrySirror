#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Identify the surface behind a zero-time ledge-clearance hit.

Inputs: adapter run log with ND_TRACE_TASK_WINDOW, ND_TRACE_GROUND_FROM
and ND_TRACE_GROUND_ACQUIRE, ND_POSE_PROBE_DIR/contact.json exported
after --frames T (start of T), and the matching JSON from
replay_nd_ground_ledge_projection.py --tick T --clearance-edge ...
Optional --previous T0,T1,... compares the same rigid's triangles in the
last support frame. This option assumes the named triangles are on the
same rigid group as the actor. It is not a retail collision-filter oracle.
"""
import argparse
import json
import math
from pathlib import Path
import re
from measure_nd_dynamic_contacts import EXCLUDED, addmul, seg_tri, sub, dot, cross
from replay_nd_ground_ledge_projection import traced_edges


def step_rows(path, wanted):
    rows = {}
    with path.open(encoding="utf-8", errors="replace") as log:
        for line in log:
            if not line.startswith("nd-player-step tick="):
                continue
            tick = int(line.split()[1].split("=")[1])
            if tick not in wanted:
                continue
            hit = re.search(r"prior=Support \{ entity: (\d+), group: (\d+) \}", line)
            if not hit:
                raise ValueError(f"missing moving support at {tick}")

            def vector(key):
                return json.loads(line.split(" " + key + "=", 1)[1].split("]", 1)[0] + "]")

            rows[tick] = (int(hit[1]), int(hit[2]), vector("pre"), vector("frame"))
    if rows.keys() != wanted:
        raise ValueError(f"missing steps {wanted-rows.keys()}")
    return rows


def local(v, m):
    a, b, c = m[:3], m[4:7], m[8:11]
    det = dot(a, cross(b, c))
    v = sub(v, m[12:15])
    return [dot(v, cross(i, j)) / det for i, j in ((b, c), (c, a), (a, b))]


def world(v, m):
    return [m[12 + j] + sum(v[i] * m[4 * i + j] for i in range(3)) for j in range(3)]


def gradient(point, triangle):
    def dist(i, e):
        v = list(point)
        v[i] += e
        return seg_tri(v, v, triangle)

    normal = [dist(i, 1e-6) - dist(i, -1e-6) for i in range(3)]
    length = math.hypot(*normal)
    if length < 1e-11:
        raise ValueError("center lies on triangle; need the backend face normal")
    return [d / length for d in normal]


def measure(trace, contact, projection, previous):
    tick = projection["tick"]
    cast = projection["clearance"][0]["casts"][0]
    rows = step_rows(trace, set(previous) | {tick})
    entity, group, root, base = rows[tick]
    if any(v[:2] != (entity, group) for v in rows.values()):
        raise ValueError("changed rigid group")
    features = {(r["body"], r["index"]): r for r in contact["features"]}
    endpoints = []
    for _, edge, foot, _, p0, p1, *_ in traced_edges(trace, tick):
        if math.dist(root, foot) > 1e-5:
            raise ValueError("step/acquire mismatch")
        match = re.fullmatch(r"Some\((\d+)\):(\d+)", edge)
        if not match or int(match[1]) != entity:
            continue
        f = features.get((entity, int(match[2])))
        if f is not None:
            endpoints.extend((math.dist(p0, f["p0"]), math.dist(p1, f["p1"])))
    if not endpoints or max(endpoints) > 1e-5:
        raise ValueError("support differs from contact export")
    offset = sub(cast["start"], root)
    points = {k: world(local(addmul(v[2], offset, 1.0), v[3]), base) for k, v in rows.items()}
    hits = []
    for body, index, pat, tri in contact["surfaces"]:
        if pat & EXCLUDED:
            continue
        p = cast["start"]
        gap = seg_tri(p, p, tri)
        if gap > cast["radius"]:
            continue
        n = gradient(p, tri)
        owner = contact["surface_owners"].get(str(body), {}).get("name")
        sweep_dot = dot(n, cast["delta"])
        hits.append(
            dict(
                body=body,
                owner=owner,
                triangle=index,
                pat=hex(pat),
                gap=gap,
                normal=n,
                into=sweep_dot < 0,
                gap_by_tick={k: seg_tri(v, v, tri) for k, v in points.items()}
                if body == entity
                else None,
            )
        )
    return dict(
        tick=tick,
        support=[entity, group],
        max_endpoint_error=max(endpoints),
        cast=cast,
        overlaps=hits,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("contact", type=Path)
    parser.add_argument("projection", type=Path)
    parser.add_argument("--previous", type=lambda text: list(map(int, text.split(","))), default=[])
    a = parser.parse_args()
    print(
        json.dumps(
            measure(
                a.trace,
                json.loads(a.contact.read_text()),
                json.loads(a.projection.read_text()),
                a.previous,
            ),
            indent=2,
        )
    )
