#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097: isolate the anonymous camera dispatch, clock and gain.

No assets distributed. Optional owner's dummy-camera-object.pak supplies
the actual raw camera channel. One synthetic package registry entry, a
16 ms simulation clock and an identity input camera stand in for the
scene. This is not a console frame or an assertion about player inputs.
"""
import argparse
import hashlib
import json
import shutil
from pathlib import Path
from struct import pack, unpack
from replay_nd_message_button import run
from replay_nd_bar_hand_landing import original_channels
from audit_nd_particle_post import PAK

ID = 0x7F36E1FE


def probe(g, u, go, pkg=None):
    buf, rec, shim, store = 0x2221000, 0x2222000, 0x2223000, 0x2224000

    def floats(addr, *v):
        g.write(addr, pack(f">{len(v)}f", *v))

    def read(addr, n=1):
        return unpack(f">{n}f", g.read(addr, 4 * n))

    def with_f1(fn, value, *args, stop=0x2000100):
        # Only host-side call convention shims are in scratch guest RAM.
        stub = shim + (fn & 0xFFF) * 16
        floats(buf, value)
        g.ok(f"Pb={buf:016x}")
        g.write(
            stub, pack(">2I", 0xC02B0000, 0x48000000 | ((fn - stub - 4) & 0x3FFFFFC))
        )
        go(stub, *args, stop_at=stop)

    toc = u(0xE10328)
    assert u(toc - 32492) == 0x41A00000
    assert g.read(u(toc - 32456), 20) == b"dummy-camera-object\0"
    g.word(rec, ID)
    floats(rec + 4, 0.05, 30.0, 1.0, 8.0)
    g.write(store, pack(">4I", 0xD0230000, 0xD0430004, 0xD0630008, 0x4E800020))
    req = []
    g.ok("Z0,366730,4")
    for pc, param in [(0x366880, d) for d in (0.0, 8.0, 19.0, 30.0, 50.0)] + [
        (0x3669C8, 3.0)
    ]:
        with_f1(pc, param, rec, stop=0x366730)
        name, clip, blend, hold = [
            int(g.cmd("p%x" % i), 16) & 0xFFFFFFFF for i in (3, 4, 6, 7)
        ]
        assert (name, clip, u(blend), u(hold)) == (0, ID, 0, 3000)
        go(store, buf)
        gain, floor, speed = read(buf, 3)
        assert floor == 0.0 and speed == 1.0
        req.append((hex(pc), param, gain))
    g.ok("z0,366730,4")
    assert all(
        abs(row[-1] - expected) < 1e-6
        for row, expected in zip(req, (1.0, 1.0, 0.525, 0.05, 0.05, 3.0))
    )
    result = dict(anonymous=req)
    if not pkg:
        return result

    base = 0x2500000
    name = "camera-grenade-large"
    periods, sample, _ = original_channels(g, go, pkg, (name,), base=base)
    table, actor, clip = 0x2260000, 0x2270000, base + 0x16DE8 - 32
    bank, rig = u(clip + 52), u(u(clip + 40) + 4)
    assert (bank, rig) == (0xA03DC507, 0x1076963A)
    anim_toc = u(0xE10260)
    g.word(u(anim_toc - 32768), 1)
    g.write(u(anim_toc - 32764), pack(">3I", bank, table, 0))
    g.write(table + 16, pack(">4I", 1, ID, table + 28, clip))
    go(0x2E95C8, bank, rig, ID)
    assert int(g.cmd("p3"), 16) == clip
    world, clock, eye, out = (0x2272000, 0x2273000, 0x2274000, 0x2275000)
    g.word(u(u(0xE106F4) - 32768), world)
    g.word(world + 80, clock)
    floats(clock + 20, 0.016)
    # 366A28 inserts at +0x14 through D6C0B8. Model its initialized
    # record, not asset fetching or the caller-owned live scene stack.
    g.write(actor, pack(">5I", 0xD6C0B8, 0, ID, bank, rig))
    floats(actor + 20, 0.0, 1.0)
    g.word(actor + 32, 3000000)
    floats(actor + 52, 3.0, 0.0)
    g.word(actor + 60, 0x1000000)
    floats(eye, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)
    first = sample(name, 0x306C3455, 0.0)
    assert first[4:10] == (0.0, 0.0, 0.0, 1.0, 0.0, 0.0)
    output = []
    for i in range(1, 94):
        g.word(u(toc - 32728) + 124, round(i * 0.016 * 300))
        go(0x36491C, actor)
        phase = read(actor + 20)[0]
        go(0x366C64, actor)
        done = int(g.cmd("p3"), 16) & 255
        if done:
            assert i == 92 and phase == 1.0
            break
        if i in (1, 2, 5, 10, 30, 91):
            go(0x364B2C, out, actor)
            local = read(out, 8)
        with_f1(0x3657D0, 1.0, out, actor, eye)
        floats(buf, 65.0)
        go(0x365ACC, actor, buf)
        go(store, buf)
        fov = read(buf)[0]
        if i in (1, 2, 5, 10, 30, 91):
            gain = read(actor + 48)[0]
            posed = read(out, 8)
            assert abs(posed[1] - gain * local[1]) < 1e-5
            output.append(dict(i=i, phase=phase, gain=gain, posed=posed, fov=fov))
    expected = [77.87757, 92.73215, 95.05129, 48.44439, 65.0, 65.0]
    assert i == 92 and len(expected) == len(output)
    assert all(abs(row["fov"] - fov) < 1e-4 for row, fov in zip(output, expected))
    result.update(samples=output, end=i, duration=periods[name])
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    parser.add_argument(
        "--package",
        type=Path,
        help="Unpacked dummy-camera-object.pak from local actor27.psarc",
    )
    args = parser.parse_args()
    if not args.qemu:
        parser.error("qemu-system-ppc64 is required")
    pkg = None
    if args.package:
        expected = "ef2528fcb252851e2ef6fd4d8540a9bf2583ce9cc052591e25893c0fa05df77d"
        if (
            args.package.stat().st_size != 101072
            or hashlib.sha256(args.package.read_bytes()).hexdigest() != expected
        ):
            parser.error("Unexpected common camera package revision")
        pkg = PAK(args.package)
    print(
        json.dumps(
            run(args.elf, args.qemu, lambda g, u, go: probe(g, u, go, pkg)), indent=2
        )
    )
