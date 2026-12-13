#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: two independent original probes for the pipe -> script handoff.

Usage: python3 tools/replay_nd_pipe_entry.py /path/to/owner/EBOOT.elf

Original player request slice: 7C0FB8, 67000C..67005C. The caller supplies
the decoded SS options, full-body AP state and zero start phase. String
bookkeeping and the external layer lookup are isolated.

Original timeline + mixer: 2E2A5C, 2E5010, 2D6408. Seed the two live nodes
with the flags of stiff-vine-climb and s_script-full-body-ap. Feed a pair
of moving synthetic APs at the decoded-delta boundary, not real geometry.
This proves request timing, retirement and the two-live-target blend. It
does NOT establish a whole-game frame, clip phase, anchor placement or IK.
No game files or executable fragments are distributed.
"""
import argparse
import json
import math
from hashlib import sha256
import shutil
from pathlib import Path
from struct import pack, unpack

from replay_nd_message_button import run


def request(g, u, execute):
    req, layer, old, code = 0x2342000, 0x2340000, 0x2341000, 0x2008000
    head = layer + 808
    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.write(head, pack(">II", old, old))
    g.write(old, pack(">II", head, head))
    g.word(layer + 772, 0)
    g.word(0x84A540, 0x4E800020)
    g.write(0x2EAD08, pack(">II", 0x3C600234, 0x4E800020))  # return test layer
    # Load f30 = 0 from our scratch memory and branch to the request.
    g.word(code, 0xC3C30000)
    g.word(code + 4, 0x48000000 | ((0x67000C - code - 4) & 0x3FFFFFC))
    g.word(code + 16, 0)
    g.ok("Z0,67005c,4")
    rows = []
    for duration in (0.3, 0.0):  # first / second rail in ss-train-wreck
        execute(0x7C0FB8, req)
        assert u(req + 16) == 0x7F7FFFFF
        g.write(req + 12, pack(">f", duration))
        g.write(req + 20, pack(">f", 0.3))
        for reg, x in [(22, req), (24, req), (27, layer), (28, 0xC16536EE)]:
            g.ok(f"P{reg:x}={x:016x}")
        execute(code, code + 16, stop_at=0x67005C)
        phase, pose, motion, kind = unpack(">3fI", g.read(layer + 384 + 28, 16))
        assert u(head) == old and u(layer + 772) == 1
        assert u(layer + 384 + 24) == 0xC16536EE and kind == 1 and phase == 0
        assert abs(pose - duration) < 1e-6 and abs(motion - duration) < 1e-6
        rows.append(dict(blend_in=duration, pose=pose, motion=motion, kind=kind))
    return rows


def mixer(g, u, execute):
    layer, old, new = 0x2340000, 0x2341000, 0x2342000
    head, free = layer + 808, layer + 800
    code, tmp = 0x2008000, 0x2292000

    def update(dt, node):
        g.write(tmp, pack(">f", dt))
        g.ok(f"P9={tmp:016x}")
        g.word(code, 0xC0290000)
        g.word(code + 4, 0x48000000 | ((0x2E2A5C - code - 4) & 0x3FFFFFC))
        execute(code, node, 0)

    def tr(x=0.0, y=0.0, z=0.0):
        return pack(">8f", x, y, z, 0.0, 0.0, 0.0, 0.0, 1.0)

    g.write(u(u(0xE10258) - 32764) + 27, bytes(1))
    g.write(free, pack(">IIII", free, free, new, old))
    g.write(new, pack(">II", old, head))
    g.write(old, pack(">II", head, new))
    for node, flags in [(old, 0x44), (new, 0x1074)]:
        g.word(node + 120, flags)
        g.word(node + 204, 1)
        rem = 0.0 if node == old else 0.30
        g.write(node + 208, pack(">6f", *([rem, 0.3, float(node == old)] * 2)))
        g.write(node + 32, tr())
        g.write(node + 384, tr())
    # Return each synthetic AP delta from its scratch slot. Both move.
    branch = 0x48000000 | ((0xABEA88 - 0x2D5C8C) & 0x3FFFFFC)
    g.write(0x2D5C80, pack(">4I", 0x7CA32B78, 0x38840180, 0x38A00020, branch))
    g.word(layer + 4, layer + 0x800)
    g.write(layer + 0x800 + 72, pack(">f", 1.0))
    g.write(layer + 160, tr())
    g.write(tmp + 512, tr())
    rows = []
    for i in range(20):
        dt = 0.016 if i else 0.0
        update(dt, new)
        update(dt, old)
        execute(0x2E5010, layer)
        pose, = unpack(">f", g.read(new + 216, 4))
        motion, = unpack(">f", g.read(new + 228, 4))
        g.write(old + 64, tr(0.04 * i, 1.0, 0.0))
        g.write(new + 64, tr(0.15, 0.0, 0.03 * i))
        execute(0x2D6408, layer, layer, tmp + 512, tmp + 544, 0)
        actual = unpack(">3f", g.read(tmp + 544, 12))
        w = min(1.0, 0.016 * i / 0.3)
        expected = ((1 - w) * 0.04 * i + w * 0.15, 1 - w, w * 0.03 * i)
        assert abs(pose - w) < 1e-5 and abs(motion - w) < 1e-5
        assert max(abs(a - b) for a, b in zip(actual, expected)) < 1e-5
        old_live = u(head + 4) == old
        assert old_live == (i < 19)
        rows.append(dict(tick=i, motion=motion, pose=pose, position=actual, old_live=old_live))
    return rows


def clip_check(g, execute, path, hurt):
    """Optional real data checks, separate from the synthetic blend probes."""
    from audit_nd_particle_post import PAK
    from replay_nd_bar_hand_landing import original_channels

    expected = ("8ca7f0e6cfde96509551b74eb204c120cffa699278f8f776f45968967baeca2d" if hurt
                else "15f30fe86d797c167af2a010e4b0f564f866b760f88879782131241e75552e79")
    if sha256(path.read_bytes()).hexdigest() != expected:
        raise ValueError(f"unexpected actor27 package revision: {path.name}")
    names = (["hurt-wall-pipe-climb"] if hurt else ["bottom-rail-break-1-drake", "bottom-rail-break-2-drake"])
    periods, sample, _ = original_channels(g, execute, PAK(path), names)
    if hurt:
        x, y = [sample(names[0], 0xEB87513F, phase)[8:11] for phase in (0.0, 0.4)]
        assert abs(x[1] - 1.6247) < 2e-4 and abs(y[1] - 1.3592) < 2e-4
        return dict(periods=periods, ap_0=x, ap_40_percent=y)
    # Control on the separate, zero-entry action. T14435 is the host's
    # first presented sample, not a measured start time on a console.
    name = names[1]
    x, y = [sample(name, 0x76655CC5, (tick - 14435) * .016 / periods[name])[8:11]
            for tick in (14692, 14693)]
    step = math.dist(x, y)
    assert abs(step - .284239) < 1e-5
    return dict(periods=periods, aligned_step_m_at_host_times=step)



def corner_owner(g, execute, data):
    """Original 5A524C gate, with a named state installed as the primary
    node. 2DF6F8 tests membership only. Run the full 2E7F08 rejection
    for the script, NOT the later predicate on any ledge control.
    """
    from replay_nd_npc_ground_adjust import sid

    if sha256(data).hexdigest() != "24514d37563501a028f3e2d74d31a8d2317b8e101934231646b7ee00e771bb1d":
        raise ValueError("unexpected anim-player.bin revision")

    def word(offset):
        return int.from_bytes(data[offset:offset + 4], "big")

    def relocate(pointer, table):
        if not table:
            return
        address = 0x2650000 + table
        count, first = word(table), word(table + 4)
        g.word(pointer, address)
        g.word(address, count)
        g.word(address + 4, 0x2800000 + first)
        for off in range(first, first + 36 * count, 36):
            row = 0x2800000 + off
            g.write(row, data[off:off + 36])
            if word(off + 4) & 0x400:
                relocate(row + 20, word(off + 20))

    ctrl, node, request = 0x2640000, 0x2641000, 0x879F07C8
    g.word(ctrl + 808, node)
    results = {}
    for state, name in [(0xBC90, "s_script-full-body-ap"), (0x99B0, "ledge-shimmy-left"),
                        (0x9968, "ledge-shimmy-right"), (0x9890, "ledge-grab"),
                        (0x9F50, "ledge-corner-end")]:
        assert word(state + 4) == sid(name)
        script = state == 0xBC90
        assert word(state + 12) == (0x1074 if script else 0x44)
        g.write(node + 108, data[state:state + 72])
        for off in (44, 48):
            relocate(node + 108 + off, word(state + off))
        execute(0x2DF6F8, node + 108, request)
        available = int(g.cmd("p3"), 16)
        assert available == int(not script)
        row = dict(flags=hex(word(state + 12)), has_request=available)
        if script:
            execute(0x2E7F08, ctrl, request)
            row["full_gate"] = int(g.cmd("p3"), 16)
            assert row["full_gate"] == 0
        results[name] = row
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument("--hurt", type=Path, help="Optional actor27.psarc anim-proto-hurt.pak")
    parser.add_argument("--rail", type=Path, help="Optional actor27.psarc anim-train-wreck-climb.pak")
    parser.add_argument("--player", type=Path, help="Optional dc1.psarc anim-player.bin: P183 request gate")
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 not found; provide --qemu")
    result = {f.__name__: run(args.elf, args.qemu, f) for f in (request, mixer)}
    if args.player:
        result["corner_owner"] = run(args.elf, args.qemu,
                                     lambda g, u, e: corner_owner(g, e, args.player.read_bytes()))
    if args.hurt:
        result["hurt"] = run(args.elf, args.qemu, lambda g, u, e: clip_check(g, e, args.hurt, True))
    if args.rail:
        result["rail"] = run(args.elf, args.qemu, lambda g, u, e: clip_check(g, e, args.rail, False))
    print(json.dumps(result, indent=2))
