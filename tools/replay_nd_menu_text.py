#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 installed MENU secondary provider and inline layout; no guest UI/rendering."""
from pathlib import Path
import argparse, hashlib, json, shutil, struct
from replay_nd_message_button import run

MENU_HASH = "c6e57e15fd891cc19c68458490dd16a48d74c0e86624b4d04736279cf63b8c88"
CATALOGS = {
    2: "23d7a1c1ea3431d2fe797950ae21da49f09a1af2f6b5351d77dd205d4a35a3ba",
    11: "a7d2828bc0a098f1ad0c68822fd901c2221e9c4b390b374ba7b20e6fb6ec4ac2",
    16: "68fa82f1d49c4d9038f893233c23529bc5e760b992fed5aa68c75934cf753418",
}
u32 = lambda data, offset: struct.unpack_from(">I", data, offset)[0]
key, hint, normal = 0xC07F185F, 0x3862FCB0, 0xED7FC910

def fixtures(g, u, go, menu, language):
    assert hashlib.sha256(menu).hexdigest() == MENU_HASH
    assert tuple(u32(menu,0x2DB4+i) for i in (8,12,24,28,32)) == (2, 0, key, 29, hint)
    assert tuple(u32(menu,0x2E44+i) for i in (8,12,24,28,32)) == (2, 0, normal, 0, 0)
    toc = u(0xE1042C)
    catalog = u(toc - 32740)
    assert catalog == 0x109A940
    fallback_empty = u(toc - 32768)
    assert g.read(fallback_empty,1) == b"\0"
    vt31, vt0 = 0xD6F498, 0xD6FF78
    assert (u(u(vt31+16)),u(u(vt31+28)),u(u(vt0+16)),u(u(vt0+28))) == (0x41B67C,0x41AF5C,0x41B67C,0x41B618)
    assert u(u(u(u(0xE10424)-32404)+12)) == 0x40C5A8
    buf, provider, ctrl, rect = 0x2200000, 0x2220000, 0x2240000, 0x2250000
    g.word(ctrl, 0)
    def r(n): return int(g.cmd(f"p{n:x}"),16) & 0xFFFFFFFF
    def c(at):
        b=g.read(at,96)
        return b.split(b"\0",1)[0].decode()
    result = []
    for locale, file in language.items():
        blob = file.read_bytes()
        assert hashlib.sha256(blob).hexdigest() == CATALOGS[locale]
        count = u32(blob,0)
        pool = 4 + 8*count
        # 929728's installed header, rows and pool; no asset loader or UI.
        for i in range(0,len(blob),1024):g.write(buf+i,blob[i:i+1024])
        for off,value in [(0,count),(4,buf+4),(8,buf+pool),(56,0)]:g.word(catalog+off,value)
        g.write(catalog+36,b"\x01")
        ids = {u32(blob,i):u32(blob,i+4) for i in range(4,pool,8)}
        go(0x9293B0,catalog,0xFFFFFFFF); assert r(3)==0
        go(0x92949C,catalog,0xFFFFFFFF); assert r(3)==buf+pool and c(r(3))=="UNKNOWN STRING!!!"
        for vt,name,primary,secondary,title,aux in [
            (vt31,"Very Easy",key,hint,0x41B67C,0x41AF5C),
            (vt0,"Normal",normal,0,0x41B67C,0x41B618),
        ]:
            for off,value in [(0,vt),(4,primary),(8,0),(44,secondary)]:g.word(provider+off,value)
            go(title,provider)
            assert r(3)==buf+pool+ids[primary]
            label=c(r(3))
            calls=[]
            for sel in [0,1,3]:
                go(aux,provider,0,sel)
                expected=buf+pool+ids[hint] if secondary and sel==1 else fallback_empty
                assert r(3)==expected,(locale,sel,r(3),expected)
                calls.append([sel,c(r(3))])
            result.append([locale,name,label,calls])

    # Native 40082C consumes output of the glyph measure helper. Inject
    # explicit width/height at that boundary, inspect before any UI calls.
    def measure(width,height):
        w, h = (u32(struct.pack(">f",v),0) for v in [width,height])
        for i,v in enumerate((0x3D600000 | (w>>16),0x616B0000 | (w & 0xFFFF),0x91630000,
                              0x3D600000 | (h>>16),0x616B0000 | (h & 0xFFFF),0x91630004,0x4E800020)):
            g.word(0x427838+i*4,v)
    g.ok("Z0,400564,4")
    dims=[]
    for alignment in [0,1,2]:
        for width in [72.,129.5]:
            measure(width,32.)
            g.write(rect,struct.pack(">4f",128.,400.,700.,50.))
            txt=buf+pool+ids[hint]
            g.word(0x2020000+0x74,txt)
            go(0x40082C,ctrl,ctrl,0,txt,rect,alignment,1,0,stop_at=0x400564)
            assert (r(7),r(8),r(9))==(txt,0,1)
            got=struct.unpack(">4f",g.read(r(6),16))
            x=[128.,128.+(700.-width)*.5,828.-width][alignment]+width+25.
            assert got==(x,400.,1000.,32.),(alignment,width,got)
            dims.append([alignment,width,*got])
    return {"record_offsets":["0x2db4","0x2e44"],"provider_and_selector":result,"measured_width_boundary":dims}

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path); p.add_argument("menu",type=Path)
    p.add_argument("catalog_directory",type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    args=p.parse_args()
    if not args.qemu:p.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf,args.qemu,lambda g,u,e:fixtures(g,u,e,args.menu.read_bytes(),
        {n:args.catalog_directory/f"{n}.common" for n in CATALOGS})),indent=2,ensure_ascii=False))
