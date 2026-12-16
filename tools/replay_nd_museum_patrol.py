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
--lower takes museum-courtyard-2-ingame10.pak instead: five initial
placement routes, including the shared path of actors 12 and 13. Does
not execute a dialogue. --lower-orders uses the same package and
replays ss-museum +15E9C's first -1 orders for guards 9 and 10 from
their separate unpatrolled placements. --lower-cap covers #12's
npc-use-cap, skill 26 vs 31 admission and movement request with
substituted actor/spawner lookups, AP liveness and acceptance.
Does not execute steering, occupancy, animation or release timing.
--belltower uses museum-courtyard-2-ingame10.pak with the initial
placement for #3 and #4's observed position on its old route before
the order change. Supplies one-second ticks, checking both equality
and departure. This is not a claim about a live console's frame rate.
--rooftop uses museum-courtyard-1-ingame10.pak. It starts from
npc-rooftops-2's own placement, not an injected script patrol order,
and follows the return-only delay with the same one-second ticks.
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


def probe(g, u, go, p, ai, placement, base, nav, starts=None, lower=False, lower_cap=False):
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
    tower = lower and base in (0x9389C, 0x942EC)
    rooftop = not lower and base == 0x8695C
    orders = tower or rooftop or (base in previous and base != 0x8680C)
    initial_order = tower or (lower and base in (0x9446C, 0x944CC))
    if initial_order:
        assert 0x6405A12B not in records
    elif base not in previous:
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
    if arr:
        assert p.u32(arr) == n and n <= 18
    else:
        assert lower and base in (0x9431C, 0x943AC, 0x944CC)
    nt = p.u32(arr + 4) if arr else 0
    g.word(md + 44, md + 0x900 if arr else 0)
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
    if tower and base == 0x942EC:
        # The host stops one reach tolerance short of the old final
        # knot (+942BC). Supply its measured position, not the cursor.
        assert p.u32(0x942BC) == 0x71D28D0B
        pos = pack(">4f", -210.37209, 15.074736, 70.802505, 1)
    if initial_order or base in previous:
        # The first order to lower 9/10 has no old spline or knot.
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
    if lower_cap:
        # Isolate the original CAP request, check the registered priority,
        # use actual placement columns, and capture the real movement payload.
        assert key == 0x715BB50B
        target, cols, resident, arg = 0x22A0000, 0x22A1000, 0x22A2000, 0x22B0000
        actorid = sid(p.text(p.u32(placement + 32)))
        anchor = 0x7D2D0
        task = sid(p.text(p.u32(anchor + 32)))
        assert (actorid, task) == (0xD22404DC, 0x5EA1D707)
        tab = p.u32(anchor + 68)
        rows, ncols = p.u32(tab), p.u32(tab + 4)
        fields = dict(unpack_from(">II", p.b, rows + i * 8) for i in range(ncols))
        assert p.u32(p.u32(fields[0x7DBC3381] + 4)) == 0xB2574254
        assert p.u32(p.u32(fields[0x6E5CA26B] + 4)) == 0xC5D34
        put4(target + 68, cols, 0)
        put4(cols, cols + 16, ncols)
        g.write(cols + 16, p.b[rows : rows + ncols * 8])
        # Actor lookup, symbol logger and spawner lookup.
        put4(0x1E2968, 0x3C600220, 0x4E800020)
        put4(0x84A540, 0x38600000, 0x4E800020)
        put4(0xC0E60, 0x3C60022A, 0x4E800020)
        put4(arg, actorid, task, 0xFFFFFFFF)
        go(0x22AA40, arg + 8, 2, arg)
        assert u(arg + 8) == 0 and u(config + 200) == task
        output = {"request": hex(u(config + 200)), "sid": hex(actorid), "controls": []}
        cap = u(bag + 26 * 12 + 8)
        assert u(u(u(cap) + 12)) == 0x26E210
        for cooked, active, goal, allowed in [
            (0, 0, key, mask),
            (task, 0, key, mask),
            (task, resident, key, mask),
            (task, resident, 0, mask),
            (task, resident, key, mask & ~(1 << 26)),
        ]:
            g.word(config + 200, cooked)
            g.word(target + 72, active)
            g.word(config + 188, goal)
            g.write(config + 32, pack(">Q", allowed))
            go(0x1CAB78, actor)
            choice = ret()
            selected = next((i for i in slots if u(bag + i * 12 + 8) == choice), -1)
            output["controls"].append(
                [
                    hex(cooked),
                    bool(active),
                    bool(goal),
                    bool(allowed >> 26 & 1),
                    selected,
                ]
            )
        assert [r[-1] for r in output["controls"]] == [31, 31, 26, 26, 31]
        # A live object alone cannot substitute for an action pack spawner.
        g.write(config + 32, pack(">Q", mask))
        g.word(cols + 4, 0)
        go(0x1CAB78, actor)
        assert ret() == skill
        output["missing_property"] = 31
        g.word(cols + 4, ncols)

        g.word(config + 188, 0)
        # 195298 → 7FA3C, 29CCC, 1963A0 on this unparented spawner.
        # Supply a zero package origin, the matching installed AP record
        # and no global registration. Keep the real object's local offset.
        origin, loc, frame, record = 0x22B1000, 0x22B1100, 0x22B1200, 0x22B1300
        assert p.u32(anchor + 64) == 0 and p.u32(placement + 48) == sid("SecurityGuard")
        assert 0x7E8C1423 not in records
        assert unpack_from(">I", ai, 0x13560 + 4)[0] == 0xC5D34
        g.write(record, ai[0x13560:0x135A0])
        g.write(target, p.b[anchor : anchor + 32])
        g.word(target + 60, origin)
        put4(0x194428, 0x4E800020)
        go(0x7FA3C, loc, target)
        go(0x29CCC, frame, loc, 0)
        go(0x1963A0, resident, frame, origin, record, 0)
        assert u(resident + 4) == 0xAC710202 and u(resident + 156) == record
        output["offset"] = unpack_from(">3f", g.read(resident + 16, 12))
        # Pass the security guard's default F1 to the original radius
        # initializer, then V2 to its AP destination evaluator (2CBAB0).
        navctx, shim, scratch = 0x22C0000, 0x1800200, 0x22B2000

        def invoke(pc):
            g.ok(f"Pb={scratch:016x}")
            g.ok(f"Pc={scratch+16:016x}")
            put4(
                shim, 0xC02B0000, 0x7C4060CE, 0x48000000 | ((pc - shim - 8) & 0x3FFFFFC)
            )
            go(shim, navctx if pc == 0x2AE090 else resident)

        go(0x2AD9A4, navctx)
        g.write(scratch, pack(">f", 0.375))
        invoke(0x2AE090)
        clearance = unpack_from(">f", g.read(navctx + 124, 4))[0]
        assert abs(clearance - 0.53027624) < 1.0e-6
        output["target"] = []
        for radius in [0.0, clearance]:
            g.write(scratch + 16, pack(">4f", *[radius] * 4))
            invoke(0x192614)
            g.ok(f"Pb={scratch+32:016x}")
            put4(shim + 64, 0x7C4059CE, 0x4E800020)
            go(shim + 64)
            output["target"].append(unpack_from(">3f", g.read(scratch + 32, 12)))
        assert all(
            max(abs(a - b) for a, b in zip(got, expected)) < 3e-5
            for got, expected in zip(
                output["target"],
                [(-168.102295, 4.520847, 65.327278), (-167.57202, 4.520847, 65.327278)],
            )
        )
        # The AP enable flag (13A114 → v+34) and existence at spawner+72
        # are independent. Only the latter is a 26E210 precondition.
        assert u(u(u(resident) + 0x34)) == 0x191C18
        output["enabled"] = []
        for bit in (0, 1):
            go(0x191C18, resident, bit)
            assert u(resident + 140) >> 31 == 1 - bit
            go(0x1CAB78, actor)
            assert ret() == cap
            output["enabled"].append(dict(enabled=bit, skill=26))
        # 22DEBC compares the selected object with the requested slot,
        # not the existence of any movement job.
        output["using"] = []
        for slot in (26, 31, 2):
            g.word(actor + 9936, u(bag + 12 * slot + 8))
            row = []
            for request in (26, 31, 2):
                put4(arg, actorid, request, 0xFEEEFEEE)
                go(0x22DEBC, arg + 8, 2, arg)
                row.append(u(arg + 8))
                assert row[-1] == int(request == slot)
            output["using"].append([slot, row])
        g.word(actor + 9936, cap)
        # Synthetic object ticket and controlled movement acceptance, not a live AP.
        ticket = 0x917552
        g.word(resident + 8, ticket)
        until(0x26DB5C, 0x2CCBF0, cap, actor)
        payload = int(g.cmd("p4"), 16)
        output["move"] = [hex(u(payload + k)) for k in (84, 88, 96)]
        output["controller"] = [hex(u(cap + k)) for k in (20, 28)]
        assert output["move"] == ["0x4", hex(ticket), "0x2"]
        assert u(cap + 28) == ticket
        put4(0x2CCBF0, 0x38600001, 0x4E800020)
        go(0x26DB5C, cap, actor)
        output["ticket_accepted"] = [hex(u(cap + k)) for k in (20, 28)]
        assert u(cap + 20) == 3 and u(cap + 28) == ticket
        assert u(actor + 5340) == 1
        put4(0x1A2BB4, 0x38600000, 0x4E800020)
        # Isolate the navigation callback. Supply the same AP instance
        # through the ticket resolver, an installed one-choice clip list
        # and a deterministic zero draw. Stop at animation dispatch.
        owner, state, move = 0x22D0000, 0x22D1000, 0x22D2000
        g.word(actor + 5332, move)
        g.word(actor + 5352, owner)
        g.word(owner + 32, state)
        vt = state + 256
        sink = state + 512
        g.word(state, vt)
        g.word(vt + 64, vt + 112)
        put4(vt + 112, sink, 0xE17D38)
        put4(sink, 0x4E800020)
        put4(0x193320, 0x3C60022A, 0x60632000, 0x4E800020)
        put4(0x1ED7F4, 0x3D60022D, 0xC02B0110, 0x4E800020)
        assert unpack_from(">II", ai, 0x1356C) == (1, 0x13608)
        g.write(record + 0x80, ai[0x13608:0x13610])
        g.word(record + 16, record + 0x80)
        g.write(resident + 144, pack(">2f", -1.0, -1.0))
        assert u(u(u(cap) + 24)) == 0x26DBE4
        g.word(move + 268, 0)
        go(0x26DBE4, cap, actor)
        assert u(cap + 20) == 3
        g.word(move + 268, 3)
        until(0x26DBE4, sink, cap, actor)
        loop = int(g.cmd("p4"), 16) & 0xFFFFFFFF
        assert loop == 0x813C282B and u(cap + 20) == 4
        output["arrival"] = [3, 4, hex(loop)]
        go(0x26E330, cap, actor)
        output["exit"] = [hex(u(cap + 28)), hex(u(config + 200))]
        assert u(cap + 28) == 0xFFFFFFFF and u(config + 200) == 0
        put4(0x1E2968, 0x38600000, 0x4E800020)
        put4(arg + 8, 0xFFEEDDCC)
        go(0x22AA40, arg + 8, 2, arg)
        assert u(arg + 8) == 0 and u(config + 200) == 0
        output["no_actor_result"] = 0
        return output
    # Initialize the spline basis. No action point on these routes.
    until(0x3B2A0, 0x3B314, apps[0])
    put4(0x23B330, 0x38600000, 0x4E800020)
    go(0x29B6C, md + 0x800, actor + 144)
    assert g.read(md + 0x800, 16) == pos
    # 23B784: node found (+48 != 0) uses the Hermite subgoal.
    # An empty navigation registry instead takes the direct knot fallback.
    if nav:
        put4(0x2BE310, 0x38000001, 0x90040030, 0x4E800020)
    if lower and placement == 0x87200:
        # Actor 13 projects beyond the very same route used by actor 12.
        # End mode 1, last segment t=1: 23D790 -> 23D7A4, no AP,
        # 23D8E4 sets state 8 rather than issuing a movement request.
        until(0x296610, 0x23D8EC, skill, actor)
        assert (u(skill + 32), u(skill + 44), u(skill + 48), u(skill + 52)) == (
            8, 1, 0, 0x3F800000
        )
        results.update(nav_success=nav, terminal_state=8, segment=0, fraction=1.0)
        return results
    until(0x296610, 0x1A628C, skill, actor)
    s = skill + 32
    if initial_order and not orders:
        results.update(start=unpack(">3f", pos[:12]), order_mode=u(s + 12))
        assert u(s + 12) == 1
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
            assert mode == (0 if at_end or delay else 2)
        assert int(g.cmd("p7"), 16) == 1
        assert u(s) == int(0 < fraction < 1)
        if fraction == 1.0 or orders:
            knot = unpack_from(">4f", p.b, p.u32(base + 28) + (segment + 1 - backwards) * 16)
            if orders or lower:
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
        if orders or lower or base in (0x85BAC, 0x85B7C, 0x85BDC):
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
                # a deterministic delta for the supplied clock.
                until(0x23D9F0, 0x23DAD0, s, actor)
                assert u(s) == 2 and u(s + 160) == 0
                put4(0x46938, 0x3D800228, 0xC02C0010, 0x4E800020)
                if tower or rooftop:
                    assert delay in ((2,) if rooftop else (3, 4, 5))
                g.write(mailbox + 16, pack(">f", 1.0 if tower or rooftop else 1.5))
                steps = range(1, int(delay) + 1) if tower or rooftop else (1.5, 3.0)
                for step in steps:
                    go(0x23D940, s, actor)
                    assert u(s) == 2 and unpack(">f", g.read(s + 160, 4))[0] == step
                if tower or rooftop or delay == 3:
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
                orders and len(results["goals"]) == {
                    0x8599C: 21, 0x85C0C: 3, 0x867DC: 19, 0x9389C: 5, 0x942EC: 9, 0x8695C: 7,
                }[base]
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
    parser.add_argument("--lower", action="store_true")
    parser.add_argument("--lower-cap", action="store_true")
    parser.add_argument("--lower-orders", action="store_true")
    parser.add_argument("--belltower", action="store_true")
    parser.add_argument("--rooftop", action="store_true")
    parser.add_argument("--gate", action="store_true")
    parser.add_argument("--orders", action="store_true")
    parser.add_argument("--starts", type=Path)
    args = parser.parse_args()
    if args.starts and not args.orders:
        parser.error("--starts requires --orders")
    if sum((args.gate, args.orders, args.lower, args.lower_orders, args.lower_cap, args.belltower, args.rooftop)) > 1:
        parser.error("choose one gate pass")
    lower = args.lower or args.lower_orders or args.lower_cap or args.belltower
    starts = json.loads(args.starts.read_text()) if args.starts else None
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        parser.error("qemu-system-ppc64 not found")
    checked(
        args.placement,
        "794fcd1db9f6afa8eec3c324dda3e4b2c1d272d86a907fa84fffdcf045867439" if lower else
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
    if args.lower_cap:
        result = run(
            args.elf,
            qemu,
            lambda g, u, go: probe(
                g, u, go, p, ai, 0x86F80, 0x944FC, False, lower=True, lower_cap=True
            ),
        )
        print(json.dumps(result, indent=2))
        return
    if args.lower:
        routes = [
            (0x85CB0, 0x9431C, (2, 2)),
            (0x85F90, 0x9434C, (4, 6)),
            (0x86210, 0x943AC, (5, 5)),
            (0x86F80, 0x944FC, (1, 1)),
            (0x87200, 0x944FC, (0, 0)),
        ]
    if args.lower_orders:
        routes = [
            (0x86A70, 0x9446C, (4, 4)),
            (0x86D00, 0x944CC, (6, 7)),
        ]
    if args.belltower:
        routes = [(0x84700, 0x9389C, (5, 5)), (0x84CA0, 0x942EC, (9, 9))]
    if args.rooftop:
        routes = [(0x72A70, 0x8695C, (7, 7))]
    for spawn, route, lengths in routes:
        for nav in (False, True):
            result = run(
                args.elf,
                qemu,
                lambda g, u, go: probe(g, u, go, p, ai, spawn, route, nav, starts, lower),
            )
            if args.belltower or args.rooftop:
                result["placement"] = hex(spawn)
                goals = result["goals"]
                knots = [g["segment"] + 1 - g["backwards"] for g in goals]
                expected, delays = {
                    0x9389C: ([1, 0, 1, 0, 1], [5, 5]),
                    0x942EC: ([2, 1, 0, 1, 2, 3, 2, 1, 0], [4, 0, 0, 3]),
                    0x8695C: ([1, 2, 1, 0, 1, 2, 1], [2, 0, 0]),
                }[route]
                assert knots == expected
                for i, row in zip(knots, goals):
                    assert row["delay"] == delays[i]
                    assert row["event"] == row["receiver"] == row["pid"] == "0x0"
            if args.lower_orders:
                result["placement"] = hex(spawn)
                for i, row in enumerate(result["goals"]):
                    delay = spawn == 0x86A70 and i == 0
                    signal = spawn == 0x86A70 and i == 3
                    assert row["delay"] == (3.0 if delay else 0.0)
                    assert row["event"] == ("0x23c2027f" if signal else "0x0")
                    assert row["receiver"] == ("0x1ceec340" if signal else "0x0")
                    assert row["pid"] == ("0x341" if signal else "0x0")
                    midway = nav and spawn == 0x86D00 and i == 4
                    assert row["fraction"] == (0.5 if midway else 1.0)
            if args.lower:
                result["placement"] = hex(spawn)
                for i, row in enumerate(result["goals"]):
                    signal = spawn == 0x86F80
                    assert row["delay"] == 0.0
                    assert row["event"] == ("0xc2bdbf82" if signal else "0x0")
                    assert row["receiver"] == ("0x1ceec340" if signal else "0x0")
                    assert row["pid"] == ("0x341" if signal else "0x0")
                    midway = nav and spawn == 0x85F90 and i in (1, 4)
                    assert row["fraction"] == (0.5 if midway else 1.0)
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
