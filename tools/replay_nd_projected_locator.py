#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Resolve the BCAS20097 side-entry call site and project its action frame.

Uses the owner's ELF, ss-train-wreck.bin and train-wreck-climb-fg-ingame10.pak.
No game bytes are shipped. Native object lookup and frame inputs are supplied;
14BD3C..14BDD8, both matrix reads, axis choice and the write are retail code.
Optional --contact supplies the resolved locator and actor from an adapter
contact export, not observation of a live PS3 session.
"""
import argparse
import json
import math
from pathlib import Path
import shutil
from struct import pack, unpack, unpack_from
from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_npc_ground_adjust import sid
from replay_nd_shimmy_stop import checked


def decode(script, fg):
    def word(addr):
        return unpack_from(">I", script, addr)[0]

    assert fg.text(fg.u32(0x12140)) == "rs-perch-entrance-1"
    assert fg.u32(0x12150) == fg.u32(0x1CEF0) == 0x19320
    p = fg.u32(0x12164)
    tags = {fg.u32(i): fg.text(fg.u32(i + 8)) for i in range(p, p + 36, 12) if fg.u32(i + 4) == 3}
    assert tags == {
        0x3C748AC6: "side",
        sid("anim"): "drake-bench-side",
        sid("ap-ref"): "ap-ref-train-car-1",
    }
    assert fg.text(fg.u32(0x1CED0)) == tags[sid("ap-ref")]

    def command(i):
        return list(script[code + i * 4 : code + i * 4 + 4])

    def sym(i):
        return word(syms + command(i)[2] * 4)

    # Preceding event on this performer: fresh Cross (mask 4)
    # goes to the side entry. Do not conflate the controller's own
    # held input with a separate second press from the script.
    code, syms = word(0x17428), word(0x1742C)
    assert code == 0x2E4A4 and sym(0) == sid("pad-button-pressed?")
    assert command(1) == [12, 1, 1, 0] and command(2) == [12, 2, 4, 0]
    assert command(5) == [0x1B, 0, 0, 2] and command(6) == [0x2F, 11, 0, 0]
    assert sym(7) == sid("go") and sym(8) == 0x3F494411 and command(10) == [0x1C, 0, 0, 1]
    code, syms = word(0x17448), word(0x1744C)
    assert code == 0x2E50C and sym(0) == sid("tag-symbol") and sym(1) == sym(4) == 0x3C748AC6
    assert command(5) == [0x1D, 0, 0, 1] and command(6) == [0x2F, 37, 0, 0]
    assert sid(tags[sym(1)]) != sym(4)
    assert sym(37) == sid("wait-animate") and sym(38) == sid("player") and sym(40) == sid("anim")
    assert (
        command(43) == [12, 3, 7, 0]
        and sym(44) == sid("get-spawner-locator-projected")
        and sym(46) == sid("ap-ref")
    )
    assert command(50) == [0x1C, 4, 4, 1] and command(63) == [0x1C, 0, 0, 8]
    assert command(51) == [12, 5, 2, 0] and command(53) == [12, 7, 4, 0]
    assert sym(52) == sym(54) == 0x3E99999A  # explicit .30 s blend in/out
    # Second shared Cross. This time the state pointer resolves
    # through the main track to a plain bound locator, NOT projection.
    code, syms = word(0x1A218), word(0x1A21C)
    assert code == 0x39E44 and sym(0) == sid("pad-button-pressed?")
    assert command(1) == [12, 1, 1, 0] and command(2) == [12, 2, 4, 0]
    assert command(5) == [0x1B, 0, 0, 2] and command(6) == [0x2F, 11, 0, 0]
    assert sym(7) == sid("go") and sym(8) == word(0x3264) == 0x299758D9
    track = word(word(word(0x3264 + 8) + 12) + 4)
    assert word(track) == sid("main") and word(word(track + 8) + 4) == 0x1A228

    # The pre-slide region and the destination spawner are children
    # of the same moving car (not the previous car's bench).
    assert fg.text(fg.u32(0xA550)) == "regionshape-3578"
    assert fg.text(fg.u32(0x1AB00)) == "train-car-a-pos-1"
    assert fg.u32(0xA560) == fg.u32(0x1AB20) == 0x191C0
    assert fg.text(fg.u32(0x191E0)) == "train-wreck-car-a-1"
    # Decode the argument MOVs, including the nested locator call.
    # Avoid testing just the presence of a particular constant.
    regular = {}
    for header, body, clip, locator, expected in (
        (0x1A228, 0x39E88, "hurt-dyno-jump", "ap-ref-train-car-1",
         [7, "frame", 9, 2, 2, 0x3E4CCCCD, 4, 0x3E99999A, 1, 0x3F800000]),
        (0x19AE8, 0x38714, "drake-bench-window", "ap-ref-train-car-1",
         [7, "frame", 2, 0x3E99999A, 4, 0x3E99999A, 9, 2]),
        (0x146D8, 0x22E74, "drake-pre-slide-stumble", "train-car-a-pos-1",
         [7, "frame", 2, 0x3E99999A, 4, 0x3E99999A]),
        (0x13C68, 0x1F9CC, "shift-01-drake", "origin-position-1",
         [1, 0x3F800000, 7, "frame", 9, 2, 2, 0x3E99999A, 4, 0x3E99999A]),
    ):
        code, syms = word(header), word(header + 4)
        assert code == body
        regs = {}
        calls = []
        for pc in range(40):
            op, dst, x, y = command(pc)
            if op == 0:
                break
            if op in (0x15, 0x3F, 0x40):
                regs[dst] = sym(pc)
            elif op == 0x0C:
                regs[dst] = x | (y << 8)
            elif op == 0x16:
                regs[dst] = regs[x]
            else:
                assert op == 0x1C
                calls.append([regs[x], *(regs[24 + j] for j in range(y))])
                regs[dst] = "frame"
        wait = header != 0x13C68
        assert calls == [
            [sid("get-spawner-locator"), sid(locator), 0xFFFF],
            [sid("wait-animate" if wait else "animate"), sid("player"), sid(clip), *expected],
        ], (header, calls)
        regular[clip] = {"code": hex(body), "wait": wait, "locator": locator, "args": expected}
    return {
        "mode0": {"drake-pre-slide-stumble": regular.pop("drake-pre-slide-stumble")},
        "mode2": regular,
        "region": fg.text(fg.u32(0x12140)),
        "anim": tags[sid("anim")],
        "ap": tags[sid("ap-ref")],
        "native": "14BBC4",
        "arity": 1,
    }


def check(g, u, execute, contact):
    def put(i, v):
        g.ok(f"P{i:x}={v:016x}")

    def make(at, v):
        g.write(raw, pack(">8f", *v))
        execute(0x29CCC, at, raw, 0)

    raw, ap, actor, args = 0x2140000, 0x2150000, 0x2170000, 0x2190000
    assert g.read(u(u(0xE0FF74) - 25968), 7) == b"player\0"
    stop = 0x14BDDC
    g.ok(f"Z0,{stop:x},4")

    def case(p, q, a, argc, axis, expect=None):
        make(actor + 0x90, [*a, 1, 0, 0, 0, 1])
        make(ap, [*p, 1, *q])
        g.word(args + 8, axis)
        for i, v in ((31, ap), (26, actor), (27, argc), (25, args)):
            put(i, v)
        execute(0x14BD3C, stop_at=stop)
        execute(0x29B6C, raw, ap)
        out = unpack(">8f", g.read(raw, 32))
        x, y, z, w = q
        right = [1 - 2 * (y * y + z * z), 2 * (x * y + w * z), 2 * (x * z - w * y)]
        up = [2 * (x * y - w * z), 1 - 2 * (x * x + z * z), 2 * (y * z + w * x)]
        forward = [2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y)]
        v = {1: up, 2: forward}.get(axis if argc >= 3 else 0, right)
        d = sum((a[i] - p[i]) * v[i] for i in range(3))
        computed = [p[i] + d * v[i] for i in range(3)]
        assert math.dist(q, out[4:]) < 1e-5 and math.dist(computed, out[:3]) < 1e-5, (out, computed)
        if expect:
            assert math.dist(out[:3], expect) < 1e-5
        return {
            "argc": argc,
            "selector": axis,
            "local_axis": v,
            "offset_m": d,
            "result": out[:3],
            "error_m": math.dist(out[:3], computed),
        }

    cases = []
    for q, order in (
        ([0, 0, 0, 1], [0, 1, 2]),
        ([0.0, math.sqrt(0.5), 0.0, math.sqrt(0.5)], [2, 1, 0]),
    ):
        for argc, axis in ((1, 2), (2, 1), (3, 0), (3, 1), (3, 2), (3, 3)):
            expect = [1, 2, 3]
            k = order[axis if argc >= 3 and axis in (1, 2) else 0]
            expect[k] = [4, 6, 8][k]
            cases.append(case([1, 2, 3], q, [4, 6, 8], argc, axis, expect))
    result = {"synthetic_checks": len(cases), "max_error_m": max(c["error_m"] for c in cases)}
    if contact:
        obj = json.loads(contact.read_text())
        loc = obj["locator"]
        assert loc["name"] == "ap-ref-train-car-1" and loc["owner"] == sid("train-wreck-car-b-1")
        result["supplied"] = dict(
            locator=loc["position"], rotation=loc["rotation"], actor=obj["root"][:3]
        )
        result["projected"] = case(loc["position"], loc["rotation"], obj["root"][:3], 1, 0)
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf", type=Path)
    p.add_argument("script", type=Path)
    p.add_argument("foreground", type=Path)
    p.add_argument("--contact", type=Path)
    p.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    args = p.parse_args()
    if not args.qemu:
        p.error("qemu-system-ppc64 is required")
    script = checked(
        args.script, "8cc46d4f264862218930028b848135c52e8976c0f4a02ef96169f9c6deaa7c67"
    )
    checked(args.foreground, "fbe104e1c59aa169ab98c05369a0f82466bfd3cd13a1e72fd9f71033ccfb80bc")
    result = decode(script, PAK(args.foreground))
    result.update(
        run(args.elf, args.qemu, lambda g, u, execute: check(g, u, execute, args.contact))
    )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
