# SPDX-License-Identifier: MPL-2.0
"""Replay BCAS20097's joint blend, not an SPU scheduler or live play session.

PPU 2D1B50 -> 92F618 issues the 0622 command. This replays the original
program for one 111-joint group given *decoded* clip keys; it does not
check key decoding, mirroring, clock selection or later procedural IK.
The scalar emulator approximates reciprocal-square-root estimates. Compare
geometric values within tolerance, not bit identity with real SPU floats.
"""
import argparse
from contextlib import contextmanager
from pathlib import Path
import math
import shutil
import struct
import subprocess

from nd_original_post_fixture import fixture

RANGES = [(0xa60,0xe84), (0xed8,0xf84), (0x1200,0x1500), (0x1550,0x18e8),
          (0x3540,0x3838), (0x3cc0,0x3dc4)]
IDENTITY = (1.,1.,1.,1., 0.,0.,0.,1., 0.,0.,0.,1.)


def encode(joints):
    block = bytearray(0x1510)
    mask = [0]*4
    for i, row in joints.items():
        if not 0 <= i < 111:
            raise ValueError("out of joint range")
        mask[i//32] |= 1 << (31-i%32)
        struct.pack_into("=12f", block, 48*i, *row)
    struct.pack_into("=4I", block, 0x1500, *mask)
    return block


def decode(block):
    if len(block) != 0x1510:
        raise RuntimeError("missing SPU blend output")
    mask = struct.unpack_from("=4I", block, 0x1500)
    return {i: struct.unpack_from("=12f", block, 48*i) for i in range(111)
            if mask[i//32] & (1 << (31-i%32))}


@contextmanager
def oracle(elf, objdump, cxx):
    with fixture(elf,"IceAnimation",RANGES,"nd_spu_joint_fixture.cpp",objdump,cxx) as (_,exe,job):
        assert struct.unpack_from(">I", job.read_bytes(), 0xa850+4*0x22)[0] == 0x7540
        with subprocess.Popen([str(exe),str(job)],stdin=subprocess.PIPE,stdout=subprocess.PIPE) as child:
            def blend(a, b, mode, weight, dest=0):
                if mode not in (0,1,2) or dest not in (0,1):
                    raise ValueError("unsupported blend")
                child.stdin.write(struct.pack("=If",0x6f00 | mode*4 | dest,weight)+encode(a)+encode(b))
                child.stdin.flush()
                return decode(child.stdout.read(0x1510))
            yield blend
            child.stdin.close()
            if child.wait():
                raise RuntimeError("SPU blend failed")


def check(blend):
    # Mixed mask, both destinations, and the last joint in the partial group.
    # Left: scale 3, Z quaternion (.6, .8) and translation (10,0,0).
    a = {i:(3.,3.,3.,1., 0.,0.,.6,.8, 10.,0.,0.,1.) for i in (0,1,29,31,35,60,70,110)}
    b = {i:(2.,2.,2.,1., 0.,0.,0.,1., 4.,0.,0.,1.) for i in (0,2,31,36,60,89,110)}
    for dest in (0,1):
        for mode in (0,1,2):
            val = blend(a,b,mode,.25,dest)
            assert set(val) == (set(a) if mode == 2 else set(a)|set(b))
            assert all(math.dist(val[i],a[i]) < 1e-5 for i in a.keys()-b.keys())
            if mode != 2:
                assert all(math.dist(val[i],b[i]) < 1e-5 for i in b.keys()-a.keys())
            for i in a.keys() & b.keys():
                if mode == 2:
                    assert math.dist(val[i][8:11],(10.84,2.88,0)) < 2e-5
                    assert abs(val[i][0]-3.75) < 2e-5
                else:
                    assert math.dist(val[i][8:11],(8.5,0.,0.)) < 2e-5
                    assert abs(val[i][0]-2.75) < 2e-5
        full = blend(a,b,2,1.,dest)
        assert math.dist(full[0][8:11],(13.36,11.52,0)) < 2e-5
        # Injured pipe keys decoded from proto + anim-proto-hurt, with
        # idle-base-noarms sampled at 0.0992 s. Not the world-space grip.
        base = {0:(1.,1.,1.,1., .70710678,0.,0.,-.70710678, -1.1712109e-7,1.0672684,.04854772,1.)}
        for t,expected in [
            ((.064697266,.12695313,-.5917969),(.0646971,.4754715,-.0784054)),
            ((.007422612,.50927106,-.7584893),(.0074225,.3087792,-.4607234)),
        ]:
            row = blend(base, {0:IDENTITY[:8]+t+(1.,)}, 2, 1., dest)[0]
            assert math.dist(row[8:11],expected) < 2e-5
        # Entry's last tick and first loop tick: local joint zero.
        end = {0:base[0][:10]+(.049298823,1.)}
        k0 = (.001408875,.46722555,-.41733396)
        k1 = (.006534219,.44744873,-.40864432)
        t = tuple(x+.96*(y-x) for x,y in zip(k0,k1))
        row = blend(end, {0:IDENTITY[:8]+t+(1.,)}, 2, 1., dest)[0]
        assert math.dist(row[8:11],(.0063291,.6582764,-.398941)) < 2e-5
        k0 = (.012204647,.6576818,-.40115547)
        k1 = (.008123398,.62992,-.42371178)
        first = tuple(x+.12*(y-x) for x,y in zip(k0,k1))
        assert abs(math.dist(row[8:11],first)-.00828487) < 2e-5
    print("IceAnimation 7540: sparse control, pre-blend local delta, both destinations and pipe roots passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf",type=Path)
    parser.add_argument("--objdump",default=shutil.which("spu-objdump") or "gobjdump")
    parser.add_argument("--cxx",default="/usr/bin/c++")
    args = parser.parse_args()
    with oracle(args.elf,args.objdump,args.cxx) as replay:
        check(replay)
