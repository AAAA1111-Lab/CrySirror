#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Replay the released Museum guards' patrol selector and arrival notifications.

Pass the matching BCAS20097 EBOOT.elf, museum-courtyard-1-ingame10.pak
and ai.bin. Runs only the movement requests, arrival conditions and event
builder in isolated guest RAM, not live PS3 timing. The fixture supplies
empty higher-priority input, two actor vtable query values, no AP, empty
or successful navigation for intermediate goals, an actor physically
arrived at each goal, and a valid named script receiver. No installed
game data is changed or bundled. --gate samples all first-route knots
of guards 6, 7 and 9 via the actual 23D9F0 arrival branch. The mailbox
substitutes for the receiver lookup and event queue only. --orders
samples the three second routes including both directions, supplying
a deterministic interval to the original waiting branch. --starts
accepts a JSON object mapping guard IDs (eight hex digits) to the
observed pre-dispatch positions. Defaults to previous route endpoints.
See also replay_nd_entry_patrol.py.
"""
import argparse
import json
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from

from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_shimmy_stop import checked


def probe(g, u, go, p, ai, placement, base, nav, starts=None):
    def ret():
        return int(g.cmd("p3"), 16) & 0xFFFFFFFF

    def put4(a, *v):
        g.write(a, pack(f">{len(v)}I", *v))

    def until(pc, stop, *args):
        g.ok(f"Z0,{stop:x},4")
        try:
            go(pc, *args, stop_at=stop)
        finally:
            g.ok(f"z0,{stop:x},4")

    actor, config, knowledge, skill = 0x2200000, 0x2208000, 0x2209000, 0x2210000
    registry, md, table, bag = 0x2220000, 0x2240000, 0x2250000, 0x2260000
    props = p.u32(placement + 0x44)
    records = dict(
        unpack_from(">II", p.b, p.u32(props) + 8 * i) for i in range(p.u32(props + 4))
    )

    def text(tag):
        return p.text(p.u32(p.u32(records[tag] + 4)))

    key = p.u32(base)
    previous = {0x8680C: 0x85A8C, 0x85C0C: 0x85BAC, 0x8599C: 0x85B7C, 0x867DC: 0x85BDC}
    orders = base in previous and base != 0x8680C
    if base not in previous:
        assert sid(text(0x6405A12B)) == key
    assert sid(text(0xFD77D45D)) == 0x78195970
    assert unpack_from(">II", ai, 0x7E8) == (0x78195970, 0x7980)
    (mask,) = unpack_from(">Q", ai, 0x79A0)
    n = p.u32(base + 24)
    g.word(actor + 9824, config)
    g.word(actor + 9828, knowledge)
    g.word(actor + 6244, table)
    g.word(table + 4, bag)
    g.word(bag + 31 * 12 + 8, skill)
    vt = u(u(0xE101BC) - 32716)
    assert u(u(vt + 12)) == 0x2962B4
    g.word(skill, vt)
    put4(config + 188, key, 0xFFFFFFFF, 0)

    apps = [
        u(u(x) - off)
        for x, off in ((0xE101BC, 32648), (0xE100FC, 32688), (0xE0FDC4, 32632))
    ]
    assert len(set(apps)) == 1
    g.word(apps[0] + 8, registry)
    path = registry + 16
    g.word(registry, 1)
    g.word(path + 8, md)
    g.write(md, p.b[base : base + 48])
    # Relocate both route properties, positions, inverse arc table,
    # cumulative distances and all the per-knot property arrays.
    for col, (field, size) in enumerate(
        [(20, 24), (28, n * 16), (36, 4 * 31 * (n - 1)), (40, 4 * (n - 1))], start=1
    ):
        start = p.u32(base + field)
        dst = md + 0x1000 * col
        g.word(md + field, dst)
        g.write(dst, p.b[start : start + size])
    arr = p.u32(base + 44)
    assert p.u32(arr) == n and n <= 18
    nt = p.u32(arr + 4)
    g.word(md + 44, md + 0x900)
    put4(md + 0x900, n, nt, md + 0x930)
    for i in range(nt):
        k, t, v = unpack_from(">III", p.b, p.u32(arr + 8) + 12 * i)
        out = md + 0xA00 + i * 0x80
        put4(md + 0x930 + i * 12, k, t, out)
        g.write(out, p.b[v : v + 4 * n])
    g.word(path + 112, md + 0x4000)
    g.word(path + 116, md + 0x3000)
    pos = p.b[placement : placement + 12] + pack(">f", 1)
    ident = pack(">8f", 0, 0, 0, 0, 0, 0, 0, 1)
    if base in previous:
        # npc-set-patrol-route 22DBC8 -> 1CDFC0 with -1, after
        # ss-museum +1595C or +1DA7C/1DA8C. Supply only an observed
        # actor location, never a cursor or canned movement response.
        old = previous[base]
        assert sid(text(0x6405A12B)) == p.u32(old)
        prev = p.u32(old + 28) + (p.u32(old + 24) - 1) * 16
        pos = p.b[prev : prev + 16]
        if starts is not None and orders:
            name = p.text(p.u32(placement + 32))
            pos = pack(">4f", *starts[f"{sid(name):08x}"], 1)
        put4(config + 188, 0, 0, 0)
        until(0x1CDFC0, 0x1B1D7C, actor, key, 0xFFFFFFFFFFFFFFFF)
        assert (u(config + 188), u(config + 192)) == (key, 0xFFFFFFFF)
    g.write(actor + 160, ident + pos + p.b[placement + 16 : placement + 32])
    g.write(path + 144, ident + ident)
    results = dict(
        route=hex(key), effective_mask=hex(mask), controls=[], arbitration=[], goals=[]
    )
    for grant, flag, route in (
        (mask, 0, key),
        (mask & ~(1 << 31), 0, key),
        (mask, 0x80000000, key),
        (mask, 0, 0),
        (mask, 0, key),
    ):
        g.write(config + 32, pack(">Q", grant))
        g.word(path, flag)
        g.word(config + 188, route)
        go(0x1CAB78, actor)
        expected = bool(grant >> 31 & 1 and flag == 0 and route == key)
        assert ret() == (skill if expected else 0)
        results["controls"].append(
            dict(mask=hex(grant), flags=hex(flag), key=hex(route), selected=expected)
        )

    # Known test domain: empty action queue, no valid target, actor
    # slots +15C and +130 return false/true. No prescribed skill winner.
    ap, move, actvt = 0x2270000, 0x2274000, 0x2275000
    g.word(actor + 9940, ap)
    g.word(knowledge + 4496 + 424, 0xFFFFFFFF)
    g.word(actor + 5332, move)
    g.word(actor + 10024, 0x2276000)
    g.word(actor, actvt)
    for offset, value in ((0x15C, 0), (0x130, 1)):
        q = actvt + offset * 4
        g.word(actvt + offset, q)
        put4(q, q + 8, 0xE17D38, 0x38600000 + value, 0x4E800020)
    slots = {
        2: 0xD69E38,
        19: u(u(0xE101AC) - 32660),
        26: 0xD697A8,
        30: u(u(0xE1019C) - 32552),
        31: vt,
        32: u(u(0xE10198) - 32544),
    }
    assert sum(1 << i for i in slots) == mask
    for i, v in slots.items():
        if i == 31:
            continue
        obj = skill + 0x400 * (i + 1)
        g.word(bag + i * 12 + 8, obj)
        g.word(obj, v)
    for level in (0, 1, 2, 3, 4, 0):
        g.word(knowledge + 5200, level)
        go(0x1CAB78, actor)
        choice = ret()
        selected = next((i for i in slots if u(bag + i * 12 + 8) == choice), -1)
        assert selected == 31
        results["arbitration"].append(dict(knowledge=level, selected=selected))
    assert selected == 31
    # Initialize the spline basis. No action point on these routes.
    until(0x3B2A0, 0x3B314, apps[0])
    put4(0x23B330, 0x38600000, 0x4E800020)
    go(0x29B6C, md + 0x800, actor + 144)
    assert g.read(md + 0x800, 16) == pos
    # 23B784: node found (+48 != 0) uses the Hermite subgoal.
    # An empty navigation registry instead takes the direct knot fallback.
    if nav:
        put4(0x2BE310, 0x38000001, 0x90040030, 0x4E800020)
    until(0x296610, 0x1A628C, skill, actor)
    s = skill + 32
    if orders:
        results.update(start=unpack(">3f", pos[:12]), order_mode=u(s + 12))
        assert u(s + 12) == (1 if base == 0x85C0C else 2)
    for _ in range(40):
        target = unpack(">4f", g.read(s + 176, 16))
        segment = u(s + 16)
        (fraction,) = unpack(">f", g.read(s + 20, 4))
        (delay,) = unpack(">f", g.read(s + 28, 4))
        at_end = segment == n - 2 and fraction == 1.0
        mode = int(g.cmd("p8"), 16)
        backwards = int(g.read(s + 24, 1)[0])
        if orders:
            assert mode == (0 if delay else 2)
            assert fraction == 1 - backwards
        else:
            assert mode == (0 if at_end else 2)
        assert int(g.cmd("p7"), 16) == 1
        assert u(s) == int(0 < fraction < 1)
        if fraction == 1.0 or orders:
            knot = unpack_from(">4f", p.b, p.u32(base + 28) + (segment + 1 - backwards) * 16)
            if orders:
                # At -132m, one matching FMA roundoff is already 15um.
                # Use representable f32 steps rather than 10um absolute.
                bits = lambda v: unpack(">I", pack(">f", v))[0]
                assert max(abs(bits(e) - bits(f)) for e, f in zip(knot, target)) <= 2
            else:
                assert max(abs(e - f) for e, f in zip(knot, target)) < 1.0e-5
        results["goals"].append(
            dict(
                segment=segment,
                fraction=fraction,
                xyz=target[:3],
                state=u(s),
                end_mode=mode,
                delay=delay,
            )
        )
        g.write(actor + 192, pack(">4f", *target))
        g.word(move + 268, 1)
        go(0x23B068, s, actor)
        assert ret() == int(delay == 0.0)
        g.word(move + 268, 0)
        go(0x23B068, s, actor)
        assert ret() == 1
        if orders or base in (0x85BAC, 0x85B7C, 0x85BDC):
            # Isolate the original skill's named-event branch. Use the
            # installed route and an answering dummy recipient only. Read
            # both live arguments from the actual call, including no-call
            # controls on unmarked knots. No behavior on other guest code.
            mailbox = 0x2280000
            put4(mailbox, 0, 0, 0, 0)
            put4(0x710C58, 0x3D800228, 0x908C0000, 0x38600341, 0x4E800020)
            put4(0x820D0, 0x3D800228, 0x908C0004, 0x90AC0008, 0x4E800020)
            if delay:
                # +160 resets before the real state-2 timer; substitute
                # 1.5 guest seconds per tick only for the supplied clock.
                until(0x23D9F0, 0x23DAD0, s, actor)
                assert u(s) == 2 and u(s + 160) == 0
                put4(0x46938, 0x3D800228, 0xC02C0010, 0x4E800020)
                g.write(mailbox + 16, pack(">f", 1.5))
                for step in (1.5, 3.0):
                    go(0x23D940, s, actor)
                    assert u(s) == 2 and unpack(">f", g.read(s + 160, 4))[0] == step
                if delay == 3:
                    until(0x23D940, 0x1A628C, s, actor)
            elif at_end and not orders:
                until(0x23D9F0, 0x23DAA4, s, actor)
            else:
                until(0x23D9F0, 0x1A628C, s, actor)
            who, event, proc = unpack(">3I", g.read(mailbox, 12))
            row = results["goals"][-1]
            row.update(receiver=hex(who), event=hex(event), pid=hex(proc))
            if orders:
                row.update(backwards=bool(backwards))
            if (not orders and at_end) or (
                orders and len(results["goals"]) == {0x8599C: 21, 0x85C0C: 3, 0x867DC: 19}[base]
            ):
                results.update(nav_success=nav)
                return results
            continue
        if at_end:
            assert delay == (3.0 if base == 0x85A8C else 0.0)
            # Stop at named receiver lookup before answering that dependency.
            until(0x23D9F0, 0x710C58, s, actor)
            recipient = int(g.cmd("p4"), 16)
            assert recipient == 0x16C13068
            put4(0x710C58, 0x38600001, 0x4E800020)
            until(0x23D9F0, 0x820D0, s, actor)
            event = int(g.cmd("p4"), 16)
            assert int(g.cmd("p5"), 16) == 1
            assert (
                event
                == {0x85A8C: 0xCC659089, 0x85ABC: 0x9C533D96, 0x8680C: 0x98922021}[base]
            )
            results.update(nav_success=nav, receiver=hex(recipient), event=hex(event))
            return results
        until(0x23D318, 0x1A628C, s, actor)
    raise AssertionError("failed to terminate")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("elf", "placement", "ai"):
        parser.add_argument(field, type=Path)
    parser.add_argument("--gate", action="store_true")
    parser.add_argument("--orders", action="store_true")
    parser.add_argument("--starts", type=Path)
    args = parser.parse_args()
    if args.starts and not args.orders:
        parser.error("--starts requires --orders")
    if args.gate and args.orders:
        parser.error("choose one gate pass")
    starts = json.loads(args.starts.read_text()) if args.starts else None
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    checked(
        args.placement,
        "620cc538c3bd5a866cbb2400e5a14b28ec4d17efff83f3321fd7e6cdac9d5ea6",
    )
    ai = checked(
        args.ai, "4170a2fbc35b8610df5c21b366e9900323c2a5d1deac9f092b810877aefd9c5e"
    )
    p = PAK(args.placement)
    results = []
    gate = {
        0x85BAC: [0xF5EFF103, 0x68D276C3, 0xFC87C2D0],
        0x85B7C: [0xF5EFF103, 0, 0],
        0x85BDC: [0],
    }
    routes = [
        (0x730D0, 0x85A8C, (2, 3)),
        (0x733C0, 0x85ABC, (5, 13)),
        (0x730D0, 0x8680C, (3, 3)),
    ]
    if args.gate:
        routes = [
            (0x71A70, 0x85BAC, (3, 3)),
            (0x710F0, 0x85B7C, (3, 3)),
            (0x723C0, 0x85BDC, (1, 1)),
        ]
    if args.orders:
        routes = [
            (0x71A70, 0x85C0C, (3, 3)),
            (0x710F0, 0x8599C, (21, 21)),
            (0x723C0, 0x867DC, (19, 19)),
        ]
    for spawn, route, lengths in routes:
        for nav in (False, True):
            result = run(
                args.elf,
                qemu,
                lambda g, u, go: probe(g, u, go, p, ai, spawn, route, nav, starts),
            )
            if args.gate:
                observed = [(r["event"], r["receiver"], r["pid"]) for r in result["goals"]]
                assert observed == [
                    (hex(e), "0xe0dbd7d6" if e else "0x0", "0x341" if e else "0x0")
                    for e in gate[route]
                ]
            if args.orders:
                goals = result["goals"]
                knots = [int(r["segment"] + r["fraction"]) for r in goals]
                assert knots == {
                    0x85C0C: [1, 2, 3],
                    0x8599C: [*range(16, -1, -1), *range(1, 5)],
                    0x867DC: [*range(4, 9), *range(7, -1, -1), *range(1, 7)],
                }[route]
                for i, row in zip(knots, goals):
                    delay = {(0x85C0C, 3): 1_000_000, (0x867DC, 4): 3}.get((route, i), 0)
                    event = {(0x85C0C, 3): 0x26CE6738, (0x867DC, 6): 0x0C14972C}.get((route, i), 0)
                    assert row["delay"] == delay and row["event"] == hex(event)
                    assert row["receiver"] == ("0xe0dbd7d6" if event else "0x0")
                    assert row["pid"] == ("0x341" if event else "0x0")
            assert len(result["goals"]) == lengths[nav]
            results.append(result)
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
