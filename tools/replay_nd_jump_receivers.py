#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolated directional-jump receiver routing.

Only reads your own installed EBOOT.elf. Run the initializer, type
filters, phase and ownership dispatch, and both query traversals.
Graph phase, task fields and receiver hit responses are inputs. Stops
before executing child handlers or world queries. --disposition supplies
the no-child outcome, then checks terminal hand-off to fall or stand
without booting the next skill.
"""
from replay_nd_message_button import run
from pathlib import Path
from struct import pack
import argparse, shutil, json


def probe(g, u, execute):
    # Install the complete receiver table and run each +16 category query.
    execute(0x6F5F24, 1, 65535)
    execute(0x6F11EC)
    t = int(g.cmd("p3"), 16)
    n = u(t + 388)
    assert n == 12
    out = {}
    for i in reversed(range(n)):
        item = u(t + 4 * i)
        name = g.read(u(item + 16), 48).split(b"\0", 1)[0].decode()
        vt = u(item)
        execute(u(u(vt + 16)), item)
        kind = int(g.cmd("p3"), 16)
        flag = []
        for f in (0xD836B8, 0xD836D8):
            execute(u(u(f + 8)), 0, item)
            flag.append(int(g.cmd("p3"), 16) & 255)
        assert flag == [int(kind == 5), 1], (name, flag)
        out[name] = (i, u(item + 12), kind, flag)
    assert [k for k, v in out.items() if v[3][0]] == ["FreeRopeLanding"]
    # Narrow 7339D08C graph head, no character or physical scene.
    owner, actor, anim, ctrl, node, task = range(0x2310000, 0x2370000, 65536)
    for a, v in (
        (owner + 172, actor),
        (actor + 292, anim),
        (anim + 152, 1),
        (anim + 8, ctrl),
        (ctrl + 4, 2),
        (ctrl + 12, 0x7339D08C),
        (ctrl + 808, node),
        (node, ctrl + 808),
        (task, 0xD80A68),
    ):
        g.word(a, v)
    g.write(ctrl + 48, b"\1")
    skill = 0x2370000
    g.word(skill + 4, actor)
    g.word(skill + 184, task)
    execute(0x6EEE08, skill)
    gate = int(g.cmd("p3"), 16) & 255
    assert gate == 0
    # D83088 +0 consumes actor+576.y and the already-computed
    # support bit at actor+768. No geometry or input is synthesized.
    ground = u(t + 8)
    assert u(ground) == 0xD83088 and u(u(u(ground))) == 0x6F5808
    supported = []
    for vy in (-1.0, -1e-5, 0.0, 1e-5, 1.0):
        for bit in (0, 1):
            g.write(actor + 576, pack(">4f", 1.0, vy, -1.0, 0.0))
            g.write(actor + 768, bytes([bit]))
            execute(0x6F5808, ground, owner)
            accept = int(g.cmd("p3"), 16) & 255
            assert accept == int(vy <= 0.0 and bit), (vy, bit, accept)
            supported.append((vy, bit, accept))
    for b in (0x6C7D18, 0x6C7D50, 0x6C7F28):
        g.ok(f"Z0,{b:x},4")
    sampled = []
    for phase in (0, 0.08, 0.09999, 0.1, 0.10001, 0.11, 0.5, 1.0):
        g.write(node + 232, pack(">f", phase))
        for claimed in [False, True]:
            g.word(task + 32, u(t + 8) if claimed else 0)
            for reg, v in [
                (24, task),
                (25, task),
                (26, owner),
                (27, task),
                (28, owner),
                (30, u(0xE17D38 - 30328)),
            ]:
                g.ok(f"P{reg:x}={v:016x}")
            stop = 0x6C7D18 if claimed else 0x6C7F28 if phase > 0.1 else 0x6C7D50
            execute(0x6C7CF0, stop_at=stop)
            sampled.append((phase, claimed, hex(stop)))
    # Reach the original timeout gate both with and without the +208
    # precomputed support result. Stop before the request at 6EE594.
    for b in (0x6C7BB8, 0x6C7D80):
        g.ok(f"Z0,{b:x},4")
    g.ok("z0,6c7d50,4")
    expiry = []
    for phase in (0.64999, 0.65, 0.65001, 0.89999, 0.9, 0.90001):
        # Let the installed block load the phase in F31; stop before
        # entering the already checked collision traversal.
        g.write(node + 232, pack(">f", phase))
        g.word(task + 32, 0)
        for reg, v in [
            (24, task),
            (25, task),
            (26, owner),
            (27, task),
            (28, owner),
            (30, u(0xE17D38 - 30328)),
        ]:
            g.ok(f"P{reg:x}={v:016x}")
        execute(0x6C7CF0, stop_at=0x6C7F28)
        for contact in [False, True]:
            for claimed in [False, True]:
                g.word(task + 32, u(t + 8) if claimed else 0)
                g.word(task + 208 + 52, 1 if contact else 0)
                for reg, v in [
                    (24, task),
                    (26, owner),
                    (27, task),
                    (30, u(0xE17D38 - 30328)),
                ]:
                    g.ok(f"P{reg:x}={v:016x}")
                end = (phase > (0.9 if contact else 0.65)) and not claimed
                stop = 0x6C7D80 if end else 0x6C7BB8
                execute(0x6C7D50, stop_at=stop)
                expiry.append((phase, contact, claimed, end))
    # Exercise each original reverse search but supply class eligibility
    # at the virtual +0 calls; these are not geometry/receiver hit tests.
    query, candidates = 0x2380000, 0x2390000
    g.word(query + 4, owner)
    g.write(candidates, bytes(48))
    g.ok("Z0,6ff73c,4")
    rows = []
    for vt in (0xD836B8, 0xD836D8):
        for take in [[11], []] if vt == 0xD836B8 else [[7, 2], [2], [], [0], [11, 8]]:
            g.word(query, vt)
            g.word(query + 12, 0)
            execute(0x6FF5F0, query, 0, 0, 0, 0, 0, candidates, stop_at=0x6FF73C)
            seen = []
            while int(g.cmd("p40"), 16) == 0x6FF73C:
                item = int(g.cmd("p3"), 16)
                j = next(i for i in range(n) if item == u(t + 4 * i))
                assert int(g.cmd("p4"), 16) == owner
                assert int(g.cmd("p0"), 16) == u(u(u(item)))
                seen.append(j)
                g.ok(f"P3={int(j in take):016x}")
                g.ok("P40=00000000006ff740")
                g.cmd("c")
            assert int(g.cmd("p40"), 16) == 0x2000100
            exp = list(range(11, max(take + [0]) - 1, -1)) if vt == 0xD836D8 else [11]
            assert seen == exp, (seen, exp)
            assert u(query + 12) == (u(t + 4 * max(take)) if take else 0)
            rows.append((hex(vt), take, seen, hex(u(query + 12))))
    return dict(
        types=out,
        generic_fall_gate=gate,
        ground=supported,
        gates=sampled,
        expiry=expiry,
        order=rows,
    )


def disposition(g, u, execute):
    owner, actor, anim, ctrl, node, task = range(0x2310000, 0x2370000, 65536)
    toc = 0xE17D38
    for a, v in (
        (actor, 0xD72488),
        (actor + 6432, owner),
        (owner, 0xD82EE8),
        (owner + 172, actor),
        (owner + 184, task),
        (actor + 292, anim),
        (anim + 152, 1),
        (anim + 8, ctrl),
        (ctrl + 4, 2),
        (ctrl + 12, 0x7339D08C),
        (ctrl + 808, node),
        (node, ctrl + 808),
        (task, 0xD80A68),
        (task + 32, 0),
        (task + 208, 0xD83608),
    ):
        g.word(a, v)
    g.write(ctrl + 48, b"\1")
    g.write(task + 96, b"\1")
    assert (
        u(u(0xD82EE8 + 0x48)) == 0x6EFEEC
        and u(u(0xD80A68 + 4)) == 0x6C6D6C
        and u(0x6C6D6C) == 0x4E800020
    )
    assert u(u(0xD72488 + 0x220)) == 0x5BDC2C
    assert g.read(u(u(toc - 30568) - 32716), 5) == b"Fall\0"

    def regs(*pairs):
        for i, v in pairs:
            g.ok(f"P{i:x}={v:016x}")

    for pc in (0x6C7F28, 0x6C7BB8, 0x5BDC2C, 0x64948C, 0x6F15E0):
        g.ok(f"Z0,{pc:x},4")
    rows = []
    for prediction in (0, 1):
        for t in (0.64999, 0.65000, 0.65001, 0.90000, 0.90001):
            g.write(0xF75098, b"\0\0")
            g.write(node + 232, pack(">f", t))
            g.word(task + 260, prediction)
            # Read the live phase from this supplied head into F31, then
            # skip the receiver scan (test assumes no child was found).
            regs(
                (24, task),
                (25, task),
                (26, owner),
                (27, task),
                (28, owner),
                (30, u(toc - 30328)),
            )
            execute(0x6C7CF0, stop_at=0x6C7F28)
            regs((24, task), (26, owner), (27, task), (30, u(toc - 30328)))
            execute(0x6C7D50, stop_at=0x6C7BB8)
            issued = g.read(0xF75098, 2)
            assert issued == (b"\1\1" if t > (0.9 if prediction else 0.65) else b"\0\0")
            for supported in (False, True):
                dispatch = None
                if any(issued):
                    g.write(actor + 768, bytes([supported]))
                    regs((25, actor), (31, actor), (30, u(toc - 30304)))
                    dispatch = 0x64948C if supported else 0x5BDC2C
                    execute(0x6F1548, stop_at=dispatch)
                    assert int(g.cmd("p3"), 16) == actor
                rows.append(
                    [
                        prediction,
                        t,
                        supported,
                        issued.hex(),
                        hex(dispatch) if dispatch else None,
                    ]
                )
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument(
        "--disposition",
        action="store_true",
        help="check the no-child terminal gate separately",
    )
    args = parser.parse_args()
    print(
        json.dumps(
            run(args.elf, args.qemu, disposition if args.disposition else probe),
            indent=2,
        )
    )
