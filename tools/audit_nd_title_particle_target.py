#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Offline BCAS20097 title-shaft target contract, not an executable draw list.

Inputs are the installed EBOOT and unpacked local title/particle/render files.
The original target selector and material state writer run in private PPC
RAM. This tool neither runs the host renderer nor grants a frame draw receipt.
"""
from argparse import ArgumentParser
from contextlib import redirect_stdout
from hashlib import sha256
from io import StringIO
from pathlib import Path
import json
import re
import shutil
import struct

from audit_nd_particle_post import PAK, decode, sid
from replay_nd_message_button import run as ppu_fixture
from replay_nd_particle_blend import replay as material_state
from replay_nd_particle_resolution import run as target_gate
from replay_nd_particle_resolve import sample as edge_result


ASSETS = {
    "menu-temple-ingame10.pak": "6daac4b5e0f4177097b5f11529a801fca45df521ecb149d569de900058a7c877",
    "part-menu.bin": "0a01a0b49b54ceeff486cfffb5862a6fc0aeb51b6932cfb21bd69e2dc0391361",
    "particle.pak": "218a73e9e8bf657d24b6dfcab50cf2bc74a85804e96b4655641d4f8ae7c0989b",
    "render-settings.bin": "e4cfa1e4704e6fd2b8bd6bd007f75893da99402615b2f217ee2e77201221ae9e",
    "post-56.pak": "a2c179d0e85f9455b99df3ff2b744e6c788623babe9c44a3601b44efb539e820",
}
SHAFT = 0xD9A5E9E2
DUST = 0x535466DF


def data_entries(blob):
    u = lambda p: struct.unpack_from(">I", blob, p)[0]
    root = u(16)
    return u, {u(root+8+8*i): u(root+12+8*i) for i in range(u(root+4))}


def source_bindings(menu, part):
    park = PAK(menu)
    u = park.u32
    group, = park.items["SPAWNER_GROUP"]
    ptrs = [u(u(group+4)+4*i) for i in range(u(group+8))]
    spawners = {park.text(u(p+32)): p for p in ptrs}
    b = part.read_bytes()
    be, entries = data_entries(b)
    rows = {}
    for name in ("fx-menu-godray-1", "fx-menu-godray-2", "fx-menu-godray-skinny-1", "fx-dust-1"):
        p = spawners[name]
        props = {u(x): u(x+4) for i in range(u(p+88)) for x in [u(p+84)+8*i]}
        group_name = park.text(u(u(props[sid("particle-group")]+4)))
        alpha = struct.unpack_from(">f", park.b, u(props[sid("alpha")]+4))[0]
        g = entries[sid(group_name)]
        emitters = [be(be(g+20)+4*i) for i in range(be(g+12))]
        rows[name] = {"group": group_name, "alpha": alpha, "children": [
            {"id": f"{e:08x}", "bucket": b[entries[e]+0x48] & 15, "material": be(entries[e]+0x60)}
            for e in emitters]}
    return rows


def ordinary_shaft(child):
    return (child["bucket"], child["material"]) == (3, SHAFT)


def native_material(elf, particles, qemu):
    p = PAK(particles)
    u, h = p.u32, p.u16
    t, = p.items["MATERIAL_TABLE_1"]
    mx = {u(m+0x18): m for i in range(u(t+12)) for m in [u(u(t+32)+4*i)]}
    states = []
    for mid, indexes in ((SHAFT, (0, 2)), (DUST, (0,))):
        m = mx[mid]
        for i in indexes:
            pa = u(u(m+16)+4*i)
            desc = u(pa+16)
            fp = h(desc)
            state = bytes(p.b[desc+0x20:desc+0x40])
            states.append((f"{mid:08x} technique={h(pa+10)}", fp, state))
            if mid != SHAFT:
                continue
            assert h(pa+10) == i//2 and fp == 30
            slots, globals_ = {}, {}
            for j in range(h(desc+10)):
                r = u(desc+20)+16*j
                cls = h(r+6)
                if cls == 0x202:
                    slots[h(r)] = u(u(u(desc+24)+16*u(r+12)))
                if cls == 0x201:
                    globals_[h(r)] = p.text(u(r+8))
            assert slots == {0: 0x927338BE, 1: 0xB3763D6E}
            assert globals_ == {11: "CurrentDepthBufferSampler"}
            f = u(u(t+28)+16*fp+12)
            pc = f+u(f+16)
            word = lambda off: ((u(pc+off)<<16)&0xffffffff)|(u(pc+off)>>16)
            # FP30 output alpha MOV from immediate literal, followed by RGB clamp.
            assert (word(0x490)>>24 & 63, word(0x490)>>9 & 15) == (1, 8)
            assert tuple(word(off) for off in range(0x4A0, 0x4B0, 4)) == (0, 0, 0, 0)

    def probe(g, _, __):
        out = StringIO()
        with redirect_stdout(out):
            material_state(g, elf.read_bytes(), states)
        return out.getvalue().splitlines()

    lines = ppu_fixture(elf, qemu, probe)
    assert len(lines) == 3
    for line in lines[:2]:
        assert "depth(test/write/func)=1/0/0203" in line
        assert "blend=1 eq=80068006 src=00010001 dst=00010001" in line
    assert "dst=03030303" in lines[2]
    return lines


def plan(width, height, edge, targets):
    return {
        "eligible_reference_target": targets["defaults and neutral outer controls"],
        "default_extent": [(width+1)//2, (height+1)//2],
        "scope": "BCAS20097 configured RT47 only, not a frame capture",
        "required_frame_transaction": {
            "identity": "same camera, presented frame and surface generation",
            "prepare_depth": {"source": "RT5 committed full-depth alias", "reducer": [176, 57], "destination": "RT47 depth (RT53 storage alias)", "filter": "four-tap minimum"},
            "shaft": {"depth_test": "LEQUAL", "depth_write": False, "T11": "same RT47 depth", "blend": ["ONE", "ONE"], "source_alpha": 0},
            "low_colour": "original target prefill and ordered groups 2,1,0, not an isolated clear or replacement fog",
            "resolve": {"category": 37, "fp": 146, "edge": edge, "inputs": ["completed low colour", "same full depth", "same low depth", "point alias of same low colour"]},
        },
        "host_native_draw": False,
        "missing_producer": "ND-owned same-frame reduced particle transaction with exact original depth/low-colour/resolve ownership, independent of generic post fog",
        "existing_ordinary_draw": "unchanged",
        "target_negatives": {k: v for k, v in targets.items() if k != "defaults and neutral outer controls"},
    }


def main():
    ap = ArgumentParser(description=__doc__)
    ap.add_argument("elf", type=Path)
    ap.add_argument("data_dir", type=Path, help="contains four unpacked retail inputs; post-56.pak may be passed separately")
    ap.add_argument("--post", type=Path)
    ap.add_argument("--qemu", default=shutil.which("qemu-system-ppc64"))
    ap.add_argument("--size", type=int, nargs=2, default=(1280, 720), metavar=("WIDTH", "HEIGHT"))
    o = ap.parse_args()
    if not o.qemu or not all(0 < x <= 16384 for x in o.size):
        ap.error("QEMU and positive viewport dimensions up to 16384 are required")
    paths = {n: o.post if n == "post-56.pak" and o.post else o.data_dir/n for n in ASSETS}
    for name, expected in ASSETS.items():
        if sha256(paths[name].read_bytes()).hexdigest() != expected:
            raise ValueError(f"{name} is not the supported retail asset")
    rows = source_bindings(paths["menu-temple-ingame10.pak"], paths["part-menu.bin"])
    for row, count, alpha in zip(rows.values(), (4, 4, 2, 0), (.60, .10, .70, None)):
        assert sum(ordinary_shaft(x) for x in row["children"]) == count
        if alpha is not None:
            assert abs(row["alpha"]-alpha) < 1e-6
        else:
            assert len(row["children"]) == 1 and row["children"][0]["bucket"] == 4
    packets = native_material(o.elf, paths["particle.pak"], o.qemu)
    out = StringIO()
    with redirect_stdout(out):
        target_gate(o.elf, o.qemu)
        decode(o.elf, paths["post-56.pak"], (37, 176, 177))
    trace = out.getvalue()
    targets = {k: int(v) for k, v in re.findall(r"native world particle gate: (.+) => RT (\d+)", trace)}
    assert set(targets.values()) == {5, 47, 65}
    assert targets["defaults and neutral outer controls"] == 47
    assert targets["capture override"] == targets["downsampling disabled"] == 5
    assert targets["1/16 size"] == 65
    assert "FP146" in trace and "downsampledepthbufferbyhalfminfilter" in trace
    assert "[(2, 1), (1, 1), (0, 1)]" in trace
    b = paths["render-settings.bin"].read_bytes()
    _, table = data_entries(b)
    at = table[0xc26c65c1]
    edge, = struct.unpack_from(">f", b, at+0x828)
    assert abs(edge-.1) < 1e-7
    # The existing host WGSL also rounds these comparisons through f16. These
    # exact native controls are unrelated to whether it owns the right inputs.
    p = PAK(paths["post-56.pak"])
    z = (1<<23)-1
    planar = edge_result(p, z, [z]*4, edge)
    depth_edge = edge_result(p, z, [z+30000, z+1500000, z+1500000, z+1500000], edge)
    assert (planar, depth_edge) == ("bilinear", "-X")
    draw = plan(*o.size, edge, targets)
    assert plan(1281, 721, edge, targets)["default_extent"] == [641, 361]
    assert not draw["host_native_draw"]
    print(json.dumps({"assets": rows, "native_material_packets": packets, "FP146_controls": [planar, depth_edge], "reference_plan": draw}, indent=2))


if __name__ == "__main__":
    main()
