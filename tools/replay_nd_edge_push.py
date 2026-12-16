#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Exercise installed BCAS20097 edge-push ownership, veto, clock, heading and travel.

Usage: python3 tools/replay_nd_edge_push.py /path/to/local/EBOOT.elf
       [--player /path/to/anim-player.bin --proto /path/to/proto.pak]
       [--npc /path/to/anim-npc.bin --museum /path/to/anim-museum-to-vista.pak]

The local PPU runs in a private RAM fixture with no title or live level. We
supply registered handles, a flat feature, action states, transforms, native
spawner getter and script event responses. The optional pair additionally
uses dc1.psarc's anim-player.bin and actor27.psarc's proto.pak to measure
resolved leaf translation and inverse climb action points. Lip and top
sweeps use supplied physics responses. The NPC pair resolves both AP state IDs and
samples the installed partner loop in the locator's frame. We supply
the actor handle and resource readiness, not the sampled motion.
No authored asset is emitted. These are isolated
retail calls, not a campaign pass or a reconstruction of the scheduler.
"""
from pathlib import Path
from struct import pack, unpack, unpack_from
import math, json, shutil
from replay_nd_message_button import run
from replay_nd_bar_hand_landing import original_channels
from audit_nd_particle_post import PAK
from audit_nd_campaign_tasks import sid


def fixture(g, u, execute, spatial=False, over=False):
    player, ctl, action = 0x2200000, 0x2210000, 0x2220000
    edge, loc, desc, owner, other = (
        0x2230000,
        0x2240000,
        0x2250000,
        0x2260000,
        0x2270000,
    )
    proc, argv, reply = 0x2280000, 0x2290000, 0x22A0000
    channel, motion = 0x22B0000, 0x22C0000

    def pair(a, x, y):
        g.write(a, pack(">II", x, y))

    def call(pc, *args):
        execute(pc, *args)
        return int(g.cmd("p3"), 16) & 0xFFFFFFFF

    # No running title/diagnostic log or string table in the isolation.
    for pc in (0x84A540, 0x7CFA48):
        g.word(pc, 0x4E800020)
    for obj in (player, owner, other):
        pair(obj + 56, 34, obj)
    pair(u(u(0xE105A8) - 32724), player + 60, 34)
    assert call(0x575744) == player
    g.word(player + 6420, ctl)
    g.word(ctl, 0xD73348)
    assert u(u(u(ctl) + 240)) == 0x555030
    assert u(u(0xD739B8 + 88)) == 0x55F73C
    assert u(u(0xD73928 + 88)) == 0x548484
    g.word(ctl + 440, action)
    g.word(action, 0xD739B8)
    g.word(ctl + 560, 1)
    g.word(ctl + 564, edge)
    g.write(edge + 24, pack(">3f", 0.0, 1.0, 0.0))
    g.write(loc, pack(">8f", 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0))
    g.word(loc + 64, desc)
    g.write(desc + 12, b"\x01")
    g.word(loc + 72, 3)
    g.write(loc + 76, pack(">H", 2))
    slot = u(u(0xE10394) - 32768) + 8
    g.word(slot, loc)
    pair(ctl + 568, slot, 3)
    pair(loc + 128, owner + 60, 34)
    g.write(ctl + 756, b"\x00\x01")
    g.word(player + 292, motion)
    g.word(motion + 164, channel)
    g.word(argv, sid("self"))
    ctx = u(u(0xE10700) - 32332)
    g.word(ctx + 256, 0)
    g.word(ctx, proc)
    pair(proc + 12, owner + 60, 34)
    assert call(0x7C4C74, ctx) == proc
    assert call(0x710C58, u(u(0xE10674) - 32644), sid("self")) == owner
    assert call(0x39D338, ctl + 568) == loc
    assert call(0x3DFD48, loc) == owner
    assert call(0x378B7C, ctl + 564) == 1
    assert call(0x4FFA10, ctl + 560) == 1
    assert call(0x555030, ctl) == owner
    if spatial:
        def read_reg(reg):
            return int(g.cmd(f"p{reg:x}"), 16) & 0xFFFFFFFF

        def resume():
            g.ok(f"P40={read_reg(67):016x}")
            g.cmd("c")
            return read_reg(64)

        def v3(addr):
            return unpack(">3f", g.read(addr, 12))

        # 378B7C validates the descriptor of the dynamic feature. 56B9D8
        # expects the already selected point and the actor-local edge.
        point = ctl + 448
        g.word(ctl + 172, player)
        g.word(action + 4, ctl)
        g.word(desc + 8, edge)
        g.write(edge, pack(">12f", 0, 1.102, 1.053, 0, 1.102, -.971, -.256, .966675, 0, .966675, .256, 0))
        g.write(edge + 60, pack(">H", 0xE016))
        g.write(ctl + 752, pack(">f", 1.102))
        assert call(0x4FFA10, ctl + 560) == 1
        if over:
            # Test the original 562A28 lip clearance, then case zero of
            # 56AAF8. Collision results are injected, not a full GEOM
            # simulation. Keep both AP and hero centred at local Z=.55.
            scratch = 0x2150000
            g.write(scratch + 16, bytes.fromhex("d0230004c02300004e800020"))
            g.word(action, 0xD73588)
            g.word(action + 8, player)
            g.word(action + 20, 2)
            g.write(ctl + 576, pack(">3f", 0., 1.102, .55))
            q = math.sqrt(.5)
            for a in (point, player + 144):
                g.write(a + 16, pack(">16f", 0.,0.,0.,1., 0.,0.,0.,1., 0.,0.,.55,1., 0.,-q,0.,q))
            g.word(0x6C3314, 0x4E800020)  # no host physics context
            g.ok("Z0,6c5258,4")
            checks = []

            def physics(hit):
                at, dv = v3(read_reg(3)), v3(read_reg(4))
                mask, site = u(read_reg(7)), read_reg(67)
                g.write(scratch, pack(">ff", hit, 0.))
                g.ok(f"P3={scratch:016x}")
                g.ok(f"P40={scratch + 16:016x}")
                g.cmd("c")
                radius = unpack(">f", g.read(scratch + 4, 4))[0]
                expected = {
                    0x562BFC: ((.5, 1.532, .55), (-1., 0., 0.), .2, 282),
                    0x56AC84: ((0., 1.75, .55), (-1.6, 0., 0.), .2, 506),
                    0x56AD90: ((-1.6, 1.75, .55), (0., -.75, 0.), .5, 506),
                }[site]
                assert math.dist(at, expected[0]) < 1e-5 and math.dist(dv, expected[1]) < 1e-5
                assert abs(radius - expected[2]) < 1e-5 and mask == expected[3]
                checks.append(dict(site=hex(site), at=at, vector=dv, radius=radius, mask=mask, supplied=hit))
                return read_reg(64)

            for hit in (-1., 0., .5):
                execute(0x562A28, action, stop_at=0x6C5258)
                end_pc = physics(hit)
                assert end_pc == 0x2000100 and read_reg(3) == int(hit < 0.)
            g.word(action, 0xD73C88)
            # 5534A8 would read the current action frame. Supply it from
            # ctl+448 and the already evaluated approach in v2.
            pair(0x5534A8, 0x386301C0, 0x4E800020)
            g.write(scratch + 64, bytes.fromhex("3d200215392900807c4048ce") +
                    pack(">I", 0x48000000 | ((0x56AAF8 - scratch - 76) & 0x3FFFFFC)))
            g.write(scratch + 128, pack(">4f", -1., 0., 0., 0.))
            for hits in ((.5,), (-1., .5)):
                execute(scratch + 64, action, stop_at=0x6C5258)
                for hit in hits:
                    pc = physics(hit)
                assert pc == 0x2000100 and read_reg(3) == 0
            # Begin after 56AF84's state dispatch: case 0, v31=0,
            # r31=this, r29=0, CR4 not equal. Read actual frame at +78.
            shim = scratch + 192
            g.write(shim, pack(">3I", 0x13FFFCC4, 0x2E030000, 0x48000000 | ((0x56B168 - shim - 8) & 0x3FFFFFC)))
            g.ok("Z0,5551e8,4")
            g.ok(f"P1f={action:016x}")
            g.ok("P1d=0000000000000000")
            execute(shim, action, stop_at=0x5551E8)
            pos = v3(read_reg(4) + 48)
            rot = unpack(">4f", g.read(read_reg(4) + 64, 16))
            assert read_reg(3) == ctl and math.dist(pos, (0., 1.102, .55)) < 1e-5
            assert math.dist(rot, (0., -q, 0., q)) < 1e-5
            return {"exit-over": {"casts": checks, "position": pos, "orientation": rot}}
        g.ok("Z0,6c5a10,4")
        placement = []
        for side in (0, 1):
            for x, t in ((0., -1.), (-1.75, .1), (0., .35), (0., .5452689), (0., .85), (-1.75, 1.)):
                g.write(loc, pack(">8f", x, 0., 0., 1., 0., 0., 0., 1.))
                g.write(ctl + 576, pack(">3f", x, 1.102, .55))
                g.write(point, bytes(112))
                execute(0x56B9D8, point, ctl + 560, side, stop_at=0x6C5A10)
                # Supply a horizontal floor and a controlled side fraction.
                # Keep the actual placement, body, selector, orientation,
                # and outside-of-wall offset in the original executable.
                for which, count in ((0x560C40, 10), (0x500A04, 2)):
                    assert read_reg(67) == which and read_reg(5) == count
                    block = read_reg(3)
                    for j in range(count):
                        rec = block + j * 144
                        origin, delta = v3(rec), v3(rec + 16)
                        radius = unpack(">f", g.read(rec + 32, 4))[0]
                        hit = -1.
                        if count == 2:
                            assert math.dist(origin, (x + .5, 1.102 - .35 * j, .55)) < 1e-5
                            assert math.dist(delta, (-.55, 0., 0.) if j else (0., -2., 0.)) < 1e-5
                            assert abs(radius - (.2 if j else .1)) < 1e-6
                            hit = t if j else (radius - origin[1]) / delta[1]
                        g.write(rec + 132, pack(">f", hit))
                    assert resume() == (0x6C5A10 if count == 10 else 0x2000100)
                pos = v3(point + 48)
                assert math.dist(pos, (x + (.3 - t * .55 if t >= 0 else 0.), 0., .55)) < 1e-6
                rot = unpack(">4f", g.read(point + 64, 16))
                assert math.dist(rot, (0., -math.sqrt(.5), 0., math.sqrt(.5))) < 1e-6
                placement.append((side, x, t, pos))
        g.ok("z0,6c5a10,4")

        # Test 55D1C0 -> F4B5C -> 2B8F8 using only a supplied animation
        # delta and live AP. Stop before updating the next-frame placement.
        displacement = []
        for pc in (0x2EDBA0, 0x5534A8, 0x500640):
            g.ok(f"Z0,{pc:x},4")
        for yaw in (-math.pi / 2, 0., math.pi / 3):
            for change in ((0., 0., .008), (.003, .004, 0.), (0., 0., -.009), (0., 0., 0.)):
                g.write(point, bytes(44) + pack(">9f", 1., 0., 0., .55, 0., 0., math.sin(yaw/2), 0., math.cos(yaw/2)))
                g.write(owner + 144, bytes(44) + pack(">9f", 1., -1., 10., 3., 0., 0., 0., 0., 1.))
                execute(0x55D1C0, ctl, stop_at=0x2EDBA0)
                assert read_reg(4) == 0x7339D08C
                g.write(read_reg(5), pack(">8f", *change, 0., 0., 0., 0., 1.))
                assert resume() == 0x5534A8
                g.ok(f"P3={point:016x}")
                assert resume() == 0x500640
                pos = v3(owner + 192)
                length = math.hypot(*change)
                assert math.dist(pos, (math.sin(yaw)*length - 1., 10., 3. + math.cos(yaw)*length)) < 1e-6
                displacement.append((yaw, change, pos))
        return {"placement": placement, "displacement": displacement}
    cases = []

    def test(name, expected_obj, expected_query, channel_rate, expected_rate):
        g.write(channel + 248, pack(">f", channel_rate))
        obj = call(0x555030, ctl)
        assert obj == expected_obj, (name, hex(obj))
        g.word(reply, 0xFFFFFFFF)
        call(0x6743E0, reply, 1, argv)
        yes = u(reply)
        assert yes == expected_query, (name, yes)
        g.word(reply, 0x7FC00000)
        call(0x674DFC, reply, 0, argv)
        rate = unpack(">f", g.read(reply, 4))[0]
        assert rate == expected_rate, (name, rate)
        cases.append((name, bool(obj), bool(yes), channel_rate, rate))

    for rate in (0.0, 0.375, 1.0, 1.5):
        test("live", owner, 1, rate, rate)
    pair(proc + 12, other + 60, 34)
    test("different-proc", owner, 0, 0.75, 0.75)
    pair(proc + 12, owner + 60, 34)
    for name, at, changed in [
        ("stale-owner", loc + 132, pack(">I", 2)),
        ("stale-feature", ctl + 572, pack(">I", 2)),
        ("wrong-location-slot", loc + 76, pack(">H", 3)),
        ("not-type-one", ctl + 560, pack(">I", 2)),
        ("not-push-action", action, pack(">I", 0xD73928)),
        ("no-action", ctl + 440, bytes(4)),
        ("disabled", ctl + 756, b"\x01"),
        ("not-ready", ctl + 757, b"\x00"),
        ("lost-floor", edge + 24, pack(">3f", 1.0, 0.0, 0.0)),
    ]:
        saved = g.read(at, len(changed))
        g.write(at, changed)
        test(name, 0, 0, 0.5, 0.0)
        g.write(at, saved)
    # Registration 56493C: both push actions use +28=2.5 and +32=0.1.
    # Exercise 561998 and read back through the script-facing 674DFC.
    world, clock = 0x22D0000, 0x22E0000
    g.word(u(u(0xE17D38 - 30276) - 32768), world)
    g.word(world + 80, clock)
    assert call(0x46964) == clock
    g.word(action + 8, player)
    g.word(action + 24, 1000)
    g.word(action + 28, 0x40200000)
    g.word(action + 32, u(u(0xE105A0) - 32612))
    rates = []
    for dt in [-1, 0, 1, 30, 100, 150, 300, 375, 600, 749, 750, 751, 900]:
        g.word(clock + 12, 1000 + dt)
        call(0x561998, action)
        rate = unpack(">f", g.read(channel + 248, 4))[0]
        call(0x674DFC, reply, 0, argv)
        assert rate == unpack(">f", g.read(reply, 4))[0]
        assert abs(rate - (0.1 + 0.9 * max(0, min(750, dt)) / 750)) < 1e-6
        rates.append((dt, rate))
    # Supply only a model spawner getter and SS response at the scene boundary;
    # log queried event and receiver. The controller and boolean lookup are retail.
    spawner, table, item, prop, value = (
        0x22F0000,
        0x2300000,
        0x2300100,
        0x2300200,
        0x2300300,
    )
    vt, opd, getter = 0x2310000, 0x2310200, 0x2310300
    g.word(owner, vt)
    g.word(vt + 80, opd)
    pair(opd, getter, 0xE17D38)
    pair(getter, 0x80630040, 0x4E800020)  # lwz r3,64(r3); blr
    g.word(owner + 64, spawner)
    g.word(spawner + 68, table)
    pair(table, item, 1)
    pair(item, 0x019861C9, prop)
    pair(prop, 0x00010000, value)
    gates = []
    for enabled, present, deny, expect in [
        (0, 0, 0, 0),
        (1, 0, 0, 1),
        (1, 1, 0, 1),
        (1, 1, 1, 0),
    ]:
        g.word(value, enabled)
        pair(owner + 68, 0, 0)
        g.write(
            0x820D0,
            pack(
                ">7I",
                0x90850044,
                0x90A50048,
                0x38000000 + deny,
                0x98030000,
                0x38000000 + present,
                0x9003000C,
                0x4E800020,
            ),
        )
        ok = call(0x553C70, ctl)
        assert ok == expect, (enabled, present, deny, ok)
        if enabled:
            assert u(owner + 68) == 0xF7CBF005 and u(owner + 72) == owner
        else:
            assert u(owner + 68) == 0
        gates.append((enabled, present, deny, ok))
    # 558168 -> 5580A4 compares to the active placement, strict >.7.
    entry, system, link = 0x2320000, 0x2330000, 0x2340000
    g.word(entry + 736, player)
    g.word(motion + 152, 1)
    g.word(motion + 8, system)
    g.word(system + 12, 1933168780)
    g.write(system + 48, b"\x01")
    g.word(system + 808, link)
    dirs = []
    for yaw in (0.0, 0.5 * math.pi):
        g.write(
            link + 32,
            pack(
                ">16f",
                0,
                0,
                0,
                1,
                0,
                0,
                0,
                1,
                0,
                0,
                0,
                1,
                0,
                math.sin(yaw / 2),
                0,
                math.cos(yaw / 2),
            ),
        )
        for x, z in (
            (0.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (-1.0, 0.0),
            (1.0, 0.0),
            (0.7, 0.7),
            (0.701, 0.701),
            (0.69, 0.69),
        ):
            g.write(entry + 676, pack(">3f", x, 0, z))
            result = call(0x558168, entry)
            assert result == int((x if yaw else z) > 0.7)
            dirs.append((yaw, x, z, result))
    return {"cases": cases, "rate": rates, "gate": gates, "directions": dirs}


def npc_states(g, u, execute, npc):
    """Option 7 attaches a frame. The native selector chooses the state."""
    process, request = 0x2370000, 0x2371000
    actor, handle, locator = 0x2372000, 0x2373000, 0x2374000
    g.word(process + 12, 0x7339D08C)
    g.word(process + 4, handle)
    g.word(handle, actor)
    g.word(actor + 56, 0xCDEF0123)
    g.word(process + 8, 0xCDEF0123)
    g.write(locator, pack(">8f", 0., 0., 0., 0., 0., 0., 0., 1.) + bytes(96))
    g.word(request, sid("flynn-push-cart-loop"))
    execute(0x7C0B58, request, locator)
    assert u(request + 76) & 0x20000
    rows = []
    for looping, desc in [(0, 0x4658), (1, 0x46A0)]:
        execute(0x230A04, process, request, looping)
        selected = int(g.cmd("p3"), 16) & 0xFFFFFFFF
        _, state, _, flags = unpack_from(">4I", npc, desc)
        assert selected == state and flags == 0x1074
        rows.append(dict(loop=bool(looping), desc=desc, state=hex(state), flags=hex(flags)))
    return rows


CLIMB = {
    "cover-low-r^climb-up": 0xF710, "cover-low-l^climb-up": 0xF638,
    "cover-low-r^climb-up^idle": 0xF7A0, "cover-low-l^climb-up^idle": 0xF6C8,
    "cover-low-r^climb-up^run": 0xF758, "cover-low-l^climb-up^run": 0xF680,
}


def channels(g, u, execute, table, package, name, npc_desc=None):
    """One resolved action leaf; the PPU advances and composes both channels."""
    pages = [package.u32(44 + 12 * i) for i in range(package.u32(16))]
    items = {package.text(max(x for x in pages if x <= pos) + package.u32(pos - 28)): pos
             for pos in package.items["ANIM"]}
    periods, _, _ = original_channels(g, execute, package, [name])
    ctl, layer, node, leaf = 0x2340000, 0x2341000, 0x2342000, 0x2344000
    keys, dest, out, shim, tmp = 0x2345000, 0x2346000, 0x2347000, 0x2008000, 0x2292000
    head = layer + 808
    tr = pack(">8f", 0., 0., 0., 0., 0., 0., 0., 1.)

    def f(addr):
        return unpack(">f", g.read(addr, 4))[0]

    def bind(at, desc, clip, source, deltas):
        flags = unpack_from(">I", table, desc + 12)[0]
        assert flags == (0x1074 if npc_desc is not None else 4)
        g.write(at + 32, tr)
        g.write(at + 64, tr)
        g.write(at + 96, pack(">3I", keys, deltas, 2))
        g.word(at + 120, flags)
        g.word(at + 124, source)
        # Source is an ordinary resolved action leaf. No marker dispatch
        # or reconstruction of the additive skin tree in this probe.
        g.word(source - 4, 0xEF949D7D)
        g.word(source + 8, 0x2500000 + items[clip] - 32)
        g.word(at + 244, tmp + 0x200)
        g.word(at + 256, tmp + 0x300)
        rate = 1. / periods[clip] if periods[clip] else 0.
        g.write(at + 140, pack(">f", rate))
        g.word(at + 192, 0x10000000)
        g.word(at + 204, 1)
        g.write(at + 208, pack(">6f", *([0., 1., 1.] * 2)))

    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.word(ctl + 152, 1)
    g.word(ctl + 8, layer)
    g.word(layer + 12, 0x7339D08C)
    g.write(layer + 48, bytes([1]))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.))
    g.write(layer + 160, tr)
    g.write(tmp + 512, tr)
    g.write(head, pack(">II", node, node))
    g.write(node, pack(">II", head, head))
    g.write(keys, pack(">II", 0x76655CC5, 0xEB87513F))
    desc = npc_desc if npc_desc is not None else (0x116D8 if name == "move-cover-m" else 0x11720)
    if name in CLIMB:
        desc = CLIMB[name]
        assert unpack_from(">I", table, desc + 20)[0] == sid(name)
    bind(node, desc, name, leaf, dest)
    if npc_desc is not None or name in CLIMB:
        g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))
        rows = []
        for phase in (0., 0.1, 0.25, 0.5, 0.7, 0.9, 1.):
            g.write(node + 232, pack(">f", phase))
            execute(0x2E27D0, node)
            execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
            root = unpack(">8f", g.read(tmp + 544, 32))
            assert all(math.isfinite(c) for c in root)
            rows.append(dict(phase=phase, position=root[:3], quaternion=root[4:]))
        return rows
    # Resource and event callbacks are supplied only in private offline RAM.
    # 2E4318, its leaf samplers, and 2EDBA0 stay live. No transition handler:
    # clamp this leaf at the end, do not simulate a graph self-transition.
    g.write(0x2E06E0, pack(">II", 0x38600001, 0x4E800020))
    g.word(0x2E0FF0, 0x4E800020)
    g.write(shim, pack(">II", 0xC0290000, 0x48000000 | ((0x2E4318 - shim - 4) & 0x3FFFFFC)))
    g.write(tmp, pack(">f", 0.016))
    g.word(0xF3704, 0x4E800020)
    rows = []
    for phase in (0., 0.25, 0.7, 0.98, 0.989, 0.992, 0.999, 1.):
        g.write(node + 232, pack(">f", phase))
        execute(0x2E27D0, node)
        g.ok(f"P9={tmp:016x}")
        execute(shim, node, 0, 1, 0)
        now = f(node + 232)
        execute(0x2EDBA0, ctl, 0x7339D08C, out)
        motion = unpack(">3f", g.read(out, 12))
        assert math.isclose(now, min(1., phase + 0.016), abs_tol=1.e-6)
        assert all(math.isfinite(c) for c in motion)
        assert 0.0 < math.hypot(*motion) < 0.018 if phase < 1. else motion == (0., 0., 0.)
        rows.append(dict(phase=phase, end=now, delta=motion, length=math.hypot(*motion)))
    return rows


if __name__ == "__main__":
    import argparse

    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("elf", type=Path)
    cli.add_argument("--player", type=Path)
    cli.add_argument("--proto", type=Path)
    cli.add_argument("--npc", type=Path)
    cli.add_argument("--museum", type=Path)
    args = cli.parse_args()
    if bool(args.npc) != bool(args.museum):
        cli.error("--npc and --museum must be supplied together")
    if bool(args.player) != bool(args.proto):
        cli.error("--player and --proto must be supplied together")
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        cli.error("requires qemu-system-ppc64")
    rows = run(args.elf, qemu, fixture)
    rows.update(run(args.elf, qemu, lambda g, u, e: fixture(g, u, e, True)))
    rows.update(run(args.elf, qemu, lambda g, u, e: fixture(g, u, e, True, True)))
    if args.player:
        player, package = args.player.read_bytes(), PAK(args.proto)
        for name in ("move-cover", "move-cover-m", *CLIMB):
            rows[name] = run(args.elf, qemu, lambda g, u, e: channels(g, u, e, player, package, name))
    if args.npc:
        npc, package = args.npc.read_bytes(), PAK(args.museum)
        states = run(args.elf, qemu, lambda g, u, e: npc_states(g, u, e, npc))
        rows["npc-ap-states"] = states
        name = "flynn-push-cart-loop"
        rows[name] = run(args.elf, qemu, lambda g, u, e: channels(g, u, e, npc, package, name, states[1]["desc"]))
    print(json.dumps(rows, indent=2))
