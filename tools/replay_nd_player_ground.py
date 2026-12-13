#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolate 545C38's two grounding paths and a gravity consumer.

The offline harness loads only the owner's hash-checked ELF. It does NOT run
a level or Havok. We observe real query inputs and inject documented shape
results. On rejection we stop at the secondary controller 544E18, not a
claimed fall. On acceptance we also run 4FE530 with the grounded byte from
545C38, through its velocity reset up to the downstream update.
--trace/--tick additionally check a missed stance against the local exported
triangles: the original code constructs the probes and consumes the hits;
the intersection itself is our independent calculation, not a PS3 sample.
"""
import argparse
import json
import math
import shutil
from pathlib import Path
from struct import pack, unpack
from replay_nd_message_button import run

DONE = 0x2000100
FALLBACK = 0x544E18


def read_exit(trace, tick):
    step, surfaces = None, None
    with trace.open() as rows:
        for line in rows:
            if line.startswith(f"nd-player-step tick={tick} "):
                step = json.loads(line.split(" post=")[1].split(" frame=")[0])
            if line.startswith(f"nd-player-exit tick={tick} "):
                surfaces = json.loads(line.split(" surfaces=")[1])
                break
    if step is None or not surfaces:
        raise ValueError(f"Need the step and exit at tick {tick} including contact triangles")
    return step, surfaces


def probe(start, delta, radius, surfaces):
    from measure_nd_dynamic_contacts import EXCLUDED, addmul, seg_tri

    # First sphere contact is where segment-to-triangle distance reaches
    # the radius. Distance over the growing segment is monotone. Normal is
    # the point-distance gradient at contact; no interpolation of PAT bits.
    best = None
    for owner, index, pat, tri in surfaces:
        if pat & EXCLUDED or seg_tri(start, addmul(start, delta, 1), tri) > radius:
            continue
        if seg_tri(start, start, tri) <= radius:
            raise ValueError("initial penetration: cannot infer Havok recovery")
        lo, hi = 0.0, 1.0
        for _ in range(40):
            t = (lo + hi) * 0.5
            if seg_tri(start, addmul(start, delta, t), tri) > radius:
                lo = t
            else:
                hi = t
        center = addmul(start, delta, hi)

        def d(i, h):
            q = tuple(x + h if j == i else x for j, x in enumerate(center))
            return seg_tri(q, q, tri)

        n = [(d(i, 1e-7) - d(i, -1e-7)) / 2e-7 for i in range(3)]
        assert abs(math.hypot(*n) - 1) < 1e-5
        hit = dict(fraction=hi, normal=n, pat=pat, owner=owner, triangle=index, radius=radius)
        if best is None or hi < best["fraction"]:
            best = hit
    return best


def audit(g, u, execute, observed=None):
    entry, vec, controller, modifier = 0x2008000, 0x2380000, 0x2300000, 0x2370000

    def read(k):
        return int(g.cmd(f"p{k:x}"), 16)

    def put(k, v):
        g.ok(f"P{k:x}={v:016x}")

    def resume(pc):
        put(64, pc)
        g.cmd("c")
        return read(64)

    origin = (2.0, 3.0, 4.0, 1.0)
    g.write(vec, pack(">4f", *origin))
    # lvx v2,0,r9; b 545C38. The caller supplies the current foot position.
    g.write(
        entry,
        pack(
            ">II",
            0x7C0000CE | (2 << 21) | (9 << 11),
            0x48000000 | ((0x545C38 - entry - 4) & 0x3FFFFFC),
        ),
    )
    g.word(0x6C3314, 0x4E800020)  # no world initialization
    for pc in (0x6C5A10, 0x6C5258, FALLBACK, 0x4FCC30):
        g.ok(f"Z0,{pc:x},4")
    assert u(u(0xD720D8 + 8)) == 0x4FE530

    def start(standing):
        g.write(controller, bytes(288))
        g.write(controller + 218, b"\1")
        g.write(controller + 256, bytes([int(standing)]))
        put(9, vec)
        execute(entry, controller, stop_at=0x6C5A10 if standing else 0x6C5258)

    def result(name, pc, accepted, pat):
        assert pc == (DONE if accepted else FALLBACK), (name, hex(pc))
        assert g.read(controller + 256, 1) == bytes([accepted]), name
        if accepted:
            assert u(controller + 224) == pat
            assert g.read(controller + 216, 1) == bytes([int(bool(pat & 0x1000))])
            # Modifier enabled, non-zero prior fall velocity. It must be
            # reset without sampling dt. No claim that this is the sole
            # gravity producer in any particular scene.
            g.write(modifier + 4, b"\1")
            g.write(modifier + 8, pack(">f", -2.0))
            execute(0x4FE530, modifier, controller - 512, stop_at=0x4FCC30)
            assert u(modifier + 8) == 0
        return {
            "case": name,
            "next": "grounded+gravity reset" if accepted else "controller fallback",
        }

    def close(a, b):
        assert all(abs(x - y) < 1e-6 for x, y in zip(a, b)), (a, b)

    def v3(at):
        return unpack(">3f", g.read(at, 12))

    # Contact 0x10 is the train ledge material. Each index must independently
    # be able to latch a grounded result. Bit 7 NoStand, bit 12 Stairs.
    standing = []
    for name, slot, y, pat, accepted in [
        ("miss", -1, 0.999, 16, False),
        ("outer", 0, 0.999, 16, True),
        ("middle", 1, 0.999, 16, True),
        ("inner", 2, 0.999, 16, True),
        ("no stand", 1, 1.0, 128, False),
        ("steep", 1, 0.7069, 16, False),
        ("threshold", 0, 0.707, 16, False),
        ("above threshold", 1, 0.7071, 16, True),
        ("stairs", 1, 0.5, 4096, True),
        ("stairs + no stand", 2, 0.5, 4096 + 128, True),
    ]:
        start(True)
        base, flt = read(3), read(4)
        assert u(flt) == 26 and read(5) == 3 and read(7) == 128 and read(8) == 8
        for j in range(3):
            rec = base + j * 144
            radius = unpack(">f", g.read(rec + 32, 4))[0]
            close((radius,), (0.15 / (1 << j),))
            close(v3(rec), (2.0, 3.2 + radius, 4.0))
            close(v3(rec + 16), (0.0, -0.7, 0.0))
            g.write(rec + 36, bytes(100))
            if j == slot:
                g.write(rec + 36, pack(">3f", 0.0, y, (1.0 - y * y) ** 0.5))
                g.word(rec + 68, pat)
            g.write(rec + 132, pack(">f", 0.2 if j == slot else -1.0))
        standing.append(result(name, resume(0x540F28), accepted, pat))
    landing = []
    for name, height, y, pat, accepted in [
        ("miss", -1.0, 1.0, 16, False),
        ("flat", 0.2, 1.0, 16, True),
        ("no stand", 0.2, 1.0, 128, False),
        ("steep", 0.2, 0.7069, 16, False),
        ("stairs", 0.2, 0.6, 4096, True),
    ]:
        start(False)
        close(v3(read(3)), (2.0, 3.35, 4.0))
        close(v3(read(4)), (0.0, -0.4, 0.0))
        assert u(read(7)) == 282
        out = read(6)
        # Save f1 (radius), and load the supplied hit fraction for return.
        g.write(entry + 16, pack(">II", 0xD8290010, 0xC8290018))
        g.write(vec + 24, pack(">d", height))
        put(9, vec)
        put(64, entry + 16)
        g.cmd("s")
        g.cmd("s")
        close(unpack(">d", g.read(vec + 16, 8)), (0.1,))
        g.write(out, pack(">3f", 0.0, y, (1.0 - y * y) ** 0.5))
        g.word(out + 32, pat)
        landing.append(result(name, resume(0x540D24), accepted, pat))
    report = {"standing": standing, "landing": landing}
    if observed is not None:
        foot, surfaces = observed
        g.write(vec, pack(">4f", *foot, 1.0))
        start(True)
        base = read(3)
        hits = []
        assert u(read(4)) == 26 and read(5) == 3
        for j in range(3):
            rec = base + j * 144
            radius = unpack(">f", g.read(rec + 32, 4))[0]
            hit = probe(v3(rec), v3(rec + 16), radius, surfaces)
            if hit is None:
                raise ValueError("expected three positive standing contacts in this fixture")
            hits.append(hit)
            g.write(rec + 36, bytes(100))
            g.write(rec + 36, pack(">3f", *hit["normal"]))
            g.word(rec + 68, hit["pat"])
            g.write(rec + 132, pack(">f", hit["fraction"]))
        report["trace"] = dict(
            foot=foot,
            geometry=hits,
            ppu=result("injected geometry", resume(0x540F28), True, hits[0]["pat"]),
        )
    # F4B30 → 29AF4 writes position relative to the active parent.
    # A later 29B6C (F39E0) samples that local, not a delta applied to
    # the last world position. Exercise with a real generation/index pair.
    actor, owner, handles = 0x2400000, 0x2401000, 0x2402000
    root = actor + 144
    g.word(u(0xE10394) - 32768, handles)
    g.word(handles + 4, owner)
    g.write(owner + 72, pack(">IH", 42, 1))
    g.write(root + 8, pack(">II", handles + 4, 42))
    g.write(root + 48, pack(">8f", 1, 2, 3, 0, 0, 0, 0, 1))
    g.write(owner, pack(">8f", 10, 20, 30, 1, 0, 0, 0, 1))
    execute(0x29B6C, vec, root)
    close(v3(vec), (11, 22, 33))
    g.write(vec, pack(">4f", 17, 25, 38, 1))
    local_entry = entry + 64
    g.write(
        local_entry, pack(">II", 0x7C4048CE, 0x48000000 | ((0xF4B30 - local_entry - 4) & 0x3FFFFFC))
    )
    put(9, vec)
    execute(local_entry, actor)
    local = v3(root + 48)
    close(local, (7, 5, 8))
    for t in (0.0, 1.5, 2.7, 0.0):
        g.write(owner, pack(">8f", 10 - t, 20, 30, 1, 0, math.sin(t / 2), 0, math.cos(t / 2)))
        execute(0x29B6C, vec, root)
        c, s = math.cos(t), math.sin(t)
        expected = (10 - t + 7 * c + 8 * s, 25, 30 - 7 * s + 8 * c)
        assert math.dist(expected, v3(vec)) < 1e-5
        assert v3(root + 48) == local
    return dict(report, unchanged_parent_local=local)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    p.add_argument(
        "--trace",
        type=Path,
        help="ND_TRACE_GROUND_FROM + ND_TRACE_NPC_SUPPORT=player log with missed standing contact",
    )
    p.add_argument("--tick", type=int, help="input step number (not the following boundary)")
    a = p.parse_args()
    if (a.trace is None) != (a.tick is None):
        p.error("--trace and --tick must be used together")
    observed = read_exit(a.trace, a.tick) if a.trace is not None else None
    if not a.qemu:
        p.error("qemu-system-ppc64 is required")
    print(json.dumps(run(a.elf, a.qemu, lambda g, u, e: audit(g, u, e, observed)), indent=2))
