#!/usr/bin/env python3
"""Measure actual skinned, visible-model foot mesh vs. the Shambhala main deck.
Input is ND_POSE_PROBE_DIR with ND_PROBE_FOOT_ENTITIES set. Does not regenerate
a screenshot, guess contact from an ankle, or assume the camera can see every vertex.
"""
import argparse
import json
import math
from pathlib import Path


def height_at(point, tri):
    x, _, z = point
    a, b, c = tri
    ex, ey, ez = (a[i] - c[i] for i in range(3))
    fx, fy, fz = (b[i] - c[i] for i in range(3))
    nx, ny, nz = ey*fz-ez*fy, ez*fx-ex*fz, ex*fy-ey*fx
    if abs(ny) < 1e-9 or abs(ny) < 0.5 * math.hypot(nx, ny, nz):
        return None
    u = ((x-c[0])*fz - (z-c[2])*fx) / -ny
    w = (ex*(z-c[2]) - ez*(x-c[0])) / -ny
    return c[1]+u*ey+w*fy if min(u, w, 1-u-w) >= -1e-4 else None


def measure(folder, entities):
    state = json.loads((folder / 'contact.json').read_text())
    platform = next(int(key) for key, value in state['surface_owners'].items() if value['name'] == 'sham-plat-1')
    # Original package: binding group 4 / main (joint 5), triangles 167..214.
    deck = [t for b, i, flags, t in state['surfaces'] if b == platform and 167 <= i < 215 and not flags & 128]
    if not deck:
        raise ValueError('missing actual posed main deck')
    output = {}
    for entity in entities:
        feet = [[], []]
        files = list(folder.glob(f'feet-{entity}-*.json'))
        if not files:
            raise ValueError(f'missing skinned-vertex probe for {entity}')
        for file in files:
            for prim, vertex, side, pos in json.loads(file.read_text()):
                hits = [y for tri in deck if (y := height_at(pos, tri)) is not None]
                dy = min((pos[1] - y for y in hits), key=abs) if hits else None
                feet[side].append(dy)
        for side, values in zip(('left', 'right'), feet):
            hits = sorted(d for d in values if d is not None)
            output[f'{entity}/{side}'] = {
                'vertices': len(values), 'over_deck': len(hits),
                'min_vertical_clearance_m': round(hits[0], 4) if hits else None,
                'fifth_percentile_m': round(hits[int((len(hits)-1)*0.05)], 4) if hits else None,
            }
    return output


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('probe', type=Path)
    parser.add_argument('entity', type=int, nargs='+')
    args = parser.parse_args()
    print(json.dumps(measure(args.probe, args.entity), indent=2))
