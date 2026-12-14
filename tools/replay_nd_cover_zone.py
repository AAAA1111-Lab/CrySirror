#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 CoverSkill eligibility for an installed corner and a placed zone.
Supplies an enabled controller (vt+130), no target, config byte 0x20,
a static parent, the selected corner in a one-entry registry, and the current
zone slot. Runs original goal conversion and checks, not selection/ranking,
a live retail trace or a full scene. The caller supplies both installed PAKs.
"""
import argparse, json, math, shutil
from pathlib import Path
from struct import pack, unpack, unpack_from
from audit_nd_particle_post import PAK
from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, go, p, level):
    def put(a, *v):
        g.write(a, pack(f">{len(v)}I", *v))

    def floats(a, *v):
        g.write(a, pack(f">{len(v)}f", *v))

    def values(p, base):
        table = p.u32(base + 0x44)
        return {
            k: p.u32(v + 4)
            for k, v in (
                unpack_from(">2I", p.b, p.u32(table) + 8 * i)
                for i in range(p.u32(table + 4))
            )
        }

    zone = 0x1C500
    props = values(p, 0x20110)
    assert (
        p.text(p.u32(props[0x3AE640B8]))
        == p.text(p.u32(zone + 32))
        == "aiz-propane-guy-1"
    )
    assert 0x7E8C1423 not in props
    values_zone = values(p, zone)
    center = unpack_from(">fff", p.b, zone)
    r, h = [unpack_from(">f", p.b, values_zone[k])[0] for k in (0xA28A0AEC, 0xAC43D55D)]
    assert r == 0.5 and h == 2.0
    at = level.u32(level.items["FEATURE_DB_2"][0] + 8) + 52 * 2
    assert at == 0x166E0
    actor, config, knowledge, skill = 0x2200000, 0x2208000, 0x2209000, 0x2210000
    ap, actvt, registry = 0x2270000, 0x2275000, 0x2280000
    put(actor, actvt)
    q = actvt + 0x500
    put(actvt + 0x130, q)
    put(q, q + 8, 0xE17D38, 0x38600001, 0x4E800020)
    put(actor + 9824, config, knowledge)
    put(actor + 9940, ap)
    put(knowledge + 4496 + 424, 0xFFFFFFFF)
    put(actor + 10024, 0x2276000)
    put(config, 0x20000000)
    floats(actor + 160, 0, 0, 0, 0, 0, 0, 0, 1)
    g.write(actor + 192, p.b[0x20110:0x20130])
    nav = 0x2140000
    put(actor + 5292, nav)
    go(0x2AD9A4, nav)
    block = 0x2480000
    # Restrict the constructor test to the 2025AC..202600 branch.
    # Supply the actor's archetype, navigation and skill table and a
    # scratch allocation in r3 from the earlier call to 1A0F3C.
    arch, table, bag, settings = 0x2220000, 0x2230000, 0x2240000, 0x2250000
    put(actor + 8468, arch)
    put(actor + 6244, table)
    put(table + 4, bag)
    put(bag + 16 * 12 + 8, skill)
    classes = {}
    for key, kind in (("light", 0), ("medium", 1), ("armored", 2), ("armor", 2)):
        put(arch + 20, sid(key))
        go(0x200A88, actor)
        assert u(actor + 10096) == kind
        for override in (0.0, 0.6):
            g.ok(f"P1d={config:016x}")
            for reg in (26, 27, 28):
                g.ok(f"P{reg:x}={actor:016x}")
            g.ok(f"P1e={u(0xe10070):016x}")
            floats(actor + 5924, override)
            g.ok("Z0,202600,4")
            try:
                go(0x2025AC, settings, stop_at=0x202600)
            finally:
                g.ok("z0,202600,4")
            (got,) = unpack(">f", g.read(actor + 5924, 4))
            assert abs(got - (override or 0.375)) < 1.0e-6
            if not override:
                classes[key] = (kind, got)
    put(config, 0x20000000)
    floats(block, classes["light"][1])
    g.ok(f"Pb={block:016x}")
    shim = 0x1800200
    put(shim, 0xC02B0000, 0x48000000 | ((0x2AE090 - shim - 4) & 0x3FFFFFC))
    go(shim, nav)
    (clearance,) = unpack(">f", g.read(nav + 124, 4))
    assert abs(clearance - 0.53027624) < 1.0e-6
    corner, fr, meta, out, el, obj = (
        0x2190000,
        0x2190200,
        0x2190300,
        0x2190400,
        0x2190800,
        0x2190A00,
    )
    floats(fr, 0, 0, 0, 1, 0, 0, 0, 1)
    g.write(corner, level.b[at : at + 52])
    go(0x197F10, fr, corner, meta, out)
    put(obj + 4, 0xAC710200, 1)
    g.write(obj + 16, g.read(u(u(0xE10008) - 32356), 16))
    go(0x29CCC, el, out, 0)
    go(0x2932C, obj + 32, el)
    put(u(0xE0FFFC) - 32768, registry)
    put(registry + 512, 0, 1)
    put(registry + 1024, obj)
    put(ap, 1, 0)
    put(ap + 6416, 1)
    go(0x1B52A8, actor)
    assert int(g.cmd("p3"), 16) == obj
    floats(block, *[clearance] * 4)
    g.ok(f"Pc={block:016x}")
    put(shim + 0x20, 0x7C4060CE, 0x48000000 | ((0x192B94 - shim - 0x24) & 0x3FFFFFC))
    go(shim + 0x20, obj)
    g.ok(f"Pb={block:016x}")
    put(shim + 0x40, 0x7C4059CE, 0x4E800020)
    go(shim + 0x40)
    goal = unpack(">3f", g.read(block, 12))
    raw = unpack_from(">fff", level.b, at)
    normal = unpack_from(">fff", level.b, at + 24)
    length = math.hypot(normal[0], normal[2])
    normal = (normal[0] / length, 0.0, normal[2] / length)
    assert (
        max(abs(goal[i] - raw[i] - (0.1 + clearance) * normal[i]) for i in range(3))
        < 3.0e-5
    ), (raw, normal, goal)
    result = dict(
        classes=classes,
        corner=hex(at),
        raw=raw,
        clearance=clearance,
        goal=goal,
        center=center,
        radius=r,
        half_height=h,
        distance=math.hypot(goal[0] - center[0], goal[2] - center[2]),
        tests={},
    )
    for name, c, slot, expected in (
        ("placed", center, 0, False),
        ("translated to destination", goal, 0, True),
        ("raw point is not the destination", raw, 0, False),
        ("on XZ boundary", (goal[0] + 0.5, goal[1], goal[2]), 0, True),
        ("outside XZ", (goal[0] + 0.51, goal[1], goal[2]), 0, False),
        ("on Y boundary", (goal[0], goal[1] - 2.0, goal[2]), 0, True),
        ("outside Y", (goal[0], goal[1] - 2.01, goal[2]), 0, False),
        ("select primary", center, 0, False),
        ("select secondary", center, 1, True),
        ("wrong type", goal, 0, False),
        ("no current point", goal, 0, False),
    ):
        put(actor + 9832, slot)
        floats(actor + 9840, *c, 1.0, r, h)
        floats(actor + 9872, *goal, 1.0, r, h)
        put(obj + 4, 0xAC710202 if name == "wrong type" else 0xAC710200)
        put(ap, 0 if name == "no current point" else 1)
        go(0x271010, skill, actor)
        code = int(g.cmd("p3"), 16) & 0xFFFFFFFF
        assert code == int(expected), (name, code, expected, result)
        result["tests"][name] = bool(code)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for k in ("elf", "placement", "level"):
        parser.add_argument(k, type=Path)
    args = parser.parse_args()
    checked(
        args.placement,
        "b2ba8c133fcf881f37a90f0747be2b522250ff8cf7a5e706faf39f6a97fb2075",
    )
    checked(
        args.level, "378fe1725efe08261b4f42e20399513308283c593598ebe2a54bd6c1096366b3"
    )
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    result = run(
        args.elf,
        qemu,
        lambda g, u, go: probe(g, u, go, PAK(args.placement), PAK(args.level)),
    )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
