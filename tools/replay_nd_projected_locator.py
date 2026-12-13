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
    code, syms = word(0x17448), word(0x1744C)

    def command(i):
        return list(script[code + i * 4 : code + i * 4 + 4])

    def sym(i):
        return word(syms + command(i)[2] * 4)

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
    return {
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
