#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Minimum separation in metres of each dynamic body from exported solid triangles.

Pass ND_POSE_PROBE_DIR directories with ND_CONTACT_LOCATOR set. Negative
separation means overlap. A nearest triangle can be a wall, not a floor;
this is not a count of solver manifolds or a visible-geometry measurement.
"""
import argparse
import json
import math
from pathlib import Path

# collision.rs: PAT_PASS_THRU | PAT_WATER
EXCLUDED = 1 << 10 | 1 << 14


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def addmul(p, d, f):
    return tuple(x + f * y for x, y in zip(p, d))


def cross(a, b):
    return a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]


def seg_point(x, y, p):
    v = sub(y, x)
    q = addmul(x, v, min(1.0, max(0.0, dot(v, sub(p, x)) / max(1e-20, dot(v, v)))))
    return math.dist(q, p)


def seg_seg(x, y, a, b):
    u, v, w = sub(y, x), sub(b, a), sub(x, a)
    uu, vv, uv, uw, vw = dot(u, u), dot(v, v), dot(u, v), dot(u, w), dot(v, w)
    det = uu * vv - uv * uv
    if det > 1e-20:
        t = (uv * vw - vv * uw) / det
        s = (uu * vw - uv * uw) / det
        if 0 <= t <= 1 and 0 <= s <= 1:
            return math.dist(addmul(x, u, t), addmul(a, v, s))
    return min(seg_point(x, y, a), seg_point(x, y, b), seg_point(a, b, x), seg_point(a, b, y))


def seg_tri(x, y, tri):
    a, b, c = tri
    n = cross(sub(b, a), sub(c, a))
    length = math.hypot(*n)
    edges = [(a, b), (b, c), (c, a)]
    d = min(seg_seg(x, y, j, k) for j, k in edges)
    if length <= 1e-10:
        return d

    def inside(p):
        return all(dot(cross(sub(k, j), sub(p, j)), n) >= -1e-11 for j, k in edges)

    hx, hy = (dot(sub(p, a), n) for p in (x, y))
    if hx * hy < 0 and inside(addmul(x, sub(y, x), hx / (hx - hy))):
        return 0.0
    if inside(x):
        d = min(d, abs(hx) / length)
    if inside(y):
        d = min(d, abs(hy) / length)
    return d


def measure(folder):
    state = json.loads((folder / "contact.json").read_text())
    locator = state.get("locator") or {}
    caps = locator.get("dynamic_capsules")
    if not caps:
        raise ValueError(f"{folder}: no dynamic capsules; check locator and handoff time")
    surfaces = []
    for owner, i, flags, tri in state["surfaces"]:
        if flags & EXCLUDED:
            continue
        ranges = [(min(c), max(c)) for c in zip(*tri)]
        surfaces.append((ranges, owner, i, tri))
    if not surfaces:
        raise ValueError(f"{folder}: no solid triangles in export")
    output = []
    for body, ((x, y), r) in enumerate(caps):
        box = [(min(c), max(c)) for c in zip(x, y)]
        # Triangle and capsule-axis AABBs give a lower bound on distance;
        # do not discard a nearer polygon outside a fixed probe margin.
        def bound(entry):
            return sum(max(lo - b, a - hi, 0.0) ** 2 for (lo, hi), (a, b) in zip(entry[0], box))

        nearest = math.inf
        for entry in sorted(surfaces, key=bound):
            if bound(entry) > nearest * nearest:
                break
            _, owner, i, tri = entry
            dist = seg_tri(x, y, tri)
            if dist < nearest:
                nearest = dist
                contact = (owner, i)
        owner, i = contact
        name = state["surface_owners"].get(str(owner), {}).get("name")
        output.append(
            dict(body=body, gap_m=round(nearest - r, 6), owner=owner, name=name, triangle=i)
        )
    return dict(
        actor=locator.get("name"), nearest=min(output, key=lambda x: x["gap_m"]), capsules=output
    )


def self_test():
    tri = [(0, 0, 0), (0, 0, 1), (1, 0, 0)]
    assert math.isclose(seg_tri((0.25, -1, 0.25), (0.25, 1, 0.25), tri), 0)
    assert math.isclose(seg_tri((0.25, 1, 0.25), (0.25, 2, 0.25), tri), 1)
    assert math.isclose(seg_tri((-1, 1, 0.25), (-1, -1, 0.25), tri), 1)
    assert math.isclose(seg_tri((0.2, 0.5, -1), (0.2, 0.5, 2), tri), 0.5)

    assert math.isclose(seg_tri((0, 0, 0), (0, 0, 0), tri), 0.0)
    assert math.isclose(seg_tri((1, 0, 0), (1, 0, 0), [(0, 0, 0)] * 3), 1.0)


if __name__ == "__main__":
    self_test()
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("probes", type=Path, nargs="+")
    args = p.parse_args()
    print(json.dumps({str(folder): measure(folder) for folder in args.probes}, indent=2))
