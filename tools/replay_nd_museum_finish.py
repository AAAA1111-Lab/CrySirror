#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: conditional SP third ground-pair edge, transfer and marker.

Usage: replay_nd_museum_finish.py EBOOT.elf PRIVATE_FIXTURES [MATCHED_RUN.LOG]
Continues replay_nd_museum_chain at 68D404 with the same isolated RNG;
do not substitute a new seed. Supply the consumed receiver queue and 60
points, as checked separately by replay_nd_museum_receiver_points. Skip
the two 12E518 external cues and the hero animation command itself. For
the last 21 ticks input +212=0 makes the 5D4E3C test irrelevant; return
false there and for 5F7F70 (score feedback not simulated). Stop at +100
after the real +234 health change. Not a test of death callbacks or the
global stream position, and not an observation of live console play.
"""
import sys, shutil, json, struct, re, ast, math
from pathlib import Path
from replay_nd_museum_chain import probe as chain, run


def finish(g, u, go, stop, until, edge):
    actor, hero, ctrl, pad = 0xF40E30, 0x2120000, 0x2452000, 0x2450000
    body = u(u(actor + 304))
    timing, clock = 0x2440000, 0x2008000
    rng = u(u(0xE10AE4) - 8180 * 4)
    assert u(rng) == 0xFB44753E  # 5C9230: +3C=3 consumed a third draw.

    def f(at):
        return struct.unpack(">f", g.read(at, 4))[0]

    def accept():
        assert int(g.cmd("p43"), 16) == 0x5D2590
        g.ok("P40=00000000005d2590")
        until(0x5D259C)
        g.write(actor + 456, bytes(1))
        g.word(u(body + 348) + 44, 60)
        stop(0x68E2D8, 0x68E354, actor, hero, u(actor + 500))
        assert f(actor + 348) == 1.0 and f(actor + 344) == 0

    def update():
        g.ok(f"P9={timing:016x}")
        stop(clock, 0x690AC8, actor, hero, ctrl)
        go(0x5CC1E8, actor, hero)
        go(0x5C9738, actor, hero)

    accept()
    assert u(actor + 352) == 4 and u(actor + 420) == 3 and u(actor + 464) == 2
    assert u(actor + 428) == 0x7802740 and u(actor + 452) == 1
    result = dict(edge=edge, queued=None)
    for i in range(1, 49):
        prior = f(actor + 344)
        g.word(pad + 204, 0x40 if i == edge else 0)
        go(0x5CE4A0, actor, pad, hero)
        if i == edge:
            result["previous_phase"] = prior
            result["queued"] = u(actor + 548)
            assert result["queued"] == (3 if 23 <= edge <= 47 else 0), result
            if not result["queued"]:
                return result
        update()
        phase = f(actor + 344)
        if i == 16:
            stop(0x5D1E60, 0x12E518, actor, hero, ctrl, pad)
            assert int(g.cmd("p43"), 16) == 0x5D2DD4
            g.ok("P40=" + g.cmd("p43"))
            g.cmd("c")
            assert int(g.cmd("p40"), 16) == 0x2000100
        elif phase > 0.5 and u(actor + 548):
            break
        else:
            go(0x5D1E60, actor, hero, ctrl, pad)
    assert u(actor + 464) == 3 and i == max(32, edge)
    stop(0x5D1E60, 0x5C903C, actor, hero, ctrl, pad)
    assert int(g.cmd("p15"), 16) == 5
    base = int(g.cmd("p1"), 16) + 112
    pool = [u(base + 4 * k) for k in range(5)]
    assert pool == [0x7802EF0, 0x7802FC8, 0x78030A0, 0x780310C, 0x7803178]
    until(0x5C9044)
    assert u(rng) == 0xF6BD5520
    until(0x5C90D8)
    assert u(rng) == 0x4C7243C8
    until(0x5D4168)
    assert u(actor + 428) == 0x780310C and u(actor + 352) == 3
    if len(sys.argv) == 4:
        with Path(sys.argv[3]).open() as log:
            found = [
                m
                for line in log
                if (
                    m := re.fullmatch(
                        r"nd-open-follow t=57\.008 target=d10446ff phase=[\d.]+ clips=299f209a/1841cbe5 actors=(.*) frame=(.*)\n?",
                        line,
                    )
                )
            ]
        assert len(found) == 1
        p, q, r = ast.literal_eval(found[0][1])
        hp, hq = ast.literal_eval(found[0][2])
        g.write(hero + 192, struct.pack(">4f", *p, 1))
        g.write(body + 192, struct.pack(">8f", *q, 1, *r))
    until(0x68D404)
    assert (u(actor + 500), u(actor + 504)) == (0x299F209A, 0x1841CBE5)
    frame = struct.unpack(">8f", g.read(actor + 272, 32))
    result.update(advance=i, phase=phase, frame=frame, pool=[hex(p - 0x7800000) for p in pool])
    if len(sys.argv) == 4:
        dp = math.dist(frame[:3], hp)
        dq = min(math.dist(frame[4:], hq), math.dist(frame[4:], [-q for q in hq]))
        result.update(point_error_m=dp, rotation_error=dq)
        assert dp < 2e-5 and dq < 3e-6, result
    accept()
    g.word(pad + 204, 0)
    assert u(pad + 212) == 0
    # As in the receiver fixture, but share the active 16ms timer.
    hp = u(body + 348)
    g.word(u(0xE10024) - 32760, 0x2390000)
    g.word(u(u(0xE1045C) - 32752), 0)
    g.word(u(u(0xE106F4) - 32768), timing)
    g.word(timing + 256 + 12, 100)
    go(0xA2214, hp, 1)
    g.word(hp + 44, 60)
    assert f(actor + 444) == 10 and f(actor + 440) == 12
    for pc in (0x5D4E3C, 0x12E518, 0x5F7F70, 0x5D77A4, 0x1BD550, 0x5D9D80):
        g.ok(f"Z0,{pc:x},4")
    for j in range(1, 22):
        go(0x5CE4A0, actor, pad, hero)
        update()
        go(0x5D1E60, actor, hero, ctrl, pad, stop_at=0x5D4E3C)

        def skip():
            g.ok("P3=0000000000000000")
            g.ok("P40=" + g.cmd("p43"))
            g.cmd("c")
            return int(g.cmd("p40"), 16)

        pc = skip()
        if j == 13:
            assert pc == 0x12E518 and int(g.cmd("p43"), 16) == 0x5D2E74
            pc = skip()
        assert u(hp + 44) == 60
        if j < 21:
            assert pc == 0x2000100
        else:
            assert pc == 0x5F7F70 and skip() == 0x5D77A4
            assert int(g.cmd("p43"), 16) == 0x5D272C
            g.ok("z0,5d77a4,4")
            g.cmd("c")
            regs = lambda indexes: [int(g.cmd(f"p{r:x}"), 16) for r in indexes]
            assert regs([64, 67, 3, 4, 5, 6]) == [0x1BD550, 0x5D7924, body, 10001, 0xB934B2B2, hero]
            g.ok("z0,1bd550,4")
            g.cmd("c")
            assert regs([64, 67]) == [0x5D9D80, 0x5D7954] and u(hp + 44) == 0
            result.update(marker_step=j, marker_phase=f(actor + 344), points=u(hp + 44))
    return result


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4):
        raise SystemExit(__doc__)
    qemu = shutil.which("qemu-system-ppc64")
    if not qemu:
        raise SystemExit("qemu-system-ppc64 is required")
    rows = []
    for edge in [24] if len(sys.argv) == 4 else [22, 23, 24, 32, 47, 48]:
        rows.append(
            run(
                Path(sys.argv[1]), qemu, lambda *args: chain(*args, 12, lambda *a: finish(*a, edge))
            )
        )
    print(json.dumps(rows, indent=2))
