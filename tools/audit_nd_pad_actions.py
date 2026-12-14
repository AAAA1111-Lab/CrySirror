#!/usr/bin/env python3
"""BCAS20097 retail pad-get-info provenance. Requires user's own unencrypted EBOOT.
This verifies the input mask table and instruction callsites, not a live PS3
recording. Defaults only, not remapped shoulders or swapped stick-click options.
"""
import argparse, hashlib, struct
from pathlib import Path

DIGITAL1 = {1:"select",2:"L3",4:"R3",8:"start",16:"up",32:"right",64:"down",128:"left"}
DIGITAL2 = {1:"L2",2:"R2",4:"L1",8:"R1",16:"triangle",32:"circle",64:"cross",128:"square"}
# 137B28 tests the following physical engine masks in priority order,
# returning 1<<i for the first match. Its fall-through covers the L/R dpad pair.
PRIORITY = [0x10,0x80,0x20,0x40,0x100,0x200,0x4000,0x400,0x800,0x8000,0x1000,0x2000,4,8,1,2]

def retail(path):
    b=Path(path).read_bytes()
    if hashlib.sha256(b).hexdigest()!="dc31f822fc68e31f1afc2b99f77b389faacbdb5c7066fa203373cb877d43c8dd":
        raise ValueError("unsupported retail EBOOT build")
    ph=struct.unpack_from(">Q",b,32)[0]; stride,count=struct.unpack_from(">HH",b,54)
    seq=[struct.unpack_from(">IIQQQQQQ",b,ph+i*stride) for i in range(count)]
    def at(va,n):
        for t,_,o,v,_,size,_,_ in seq:
            if t==1 and v<=va and va+n<=v+size:return b[o+va-v:o+va-v+n]
        raise ValueError(hex(va))
    u=lambda va:struct.unpack(">I",at(va,4))[0]
    p=u(u(0xe0fe8c)-32552)
    assert p==0xe12f50
    table=at(p,16)
    # AE318: DIGITAL1 at CellPadData +8 feeds indices 0..3 and 12..15;
    # DIGITAL2 at +10 feeds 4..11. Output bits match the indices.
    by_raw={1<<i:(DIGITAL1 if i<4 or i>=12 else DIGITAL2)[v] for i,v in enumerate(table)}
    def calls(site,end,target):
        out=[]
        for i in range(site,end,4):
            w=u(i)
            if w>>26!=18 or w&3!=1:continue
            rel=w&0x03fffffc; rel-=0x04000000 if rel&0x02000000 else 0
            if i+rel==target:out.append(i)
        return out
    assert len(calls(0x1459e8,0x145b20,0x137b28))==3
    assert calls(0x93448,0x95190,0xae318) and calls(0x93448,0x95190,0xafcd8)
    assert u(u(0xe0ff74)-32084)==u(u(0xe105a8)-32480)==0xe60200
    print("CellPad table:",hex(p),table.hex(" "))
    print("native +0x94 press, +0x98 release, +0x9c held (0xAFCD8 -> 0x1459E8)")
    print("look 577B1C: raw physical 0x1 =",by_raw[1])
    for i,v in enumerate(PRIORITY):
        print(f"script {1<<i:#06x} <- raw {v:#06x} {by_raw[v]}")
    return by_raw

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("elf");retail(p.parse_args().elf)
