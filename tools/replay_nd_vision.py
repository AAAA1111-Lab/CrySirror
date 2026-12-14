#!/usr/bin/env python3
"""Replay the BCAS20097 SecurityGuard vision-job builder and original CPU fallback.
The class data is read from the owner's extracted ai.bin; a synthetic sensor
pose replaces only a live actor callback. No original code or assets bundled.
The two returned masks are volume candidates, not raycast or alertness results.
"""
import argparse, hashlib, json, shutil, struct, subprocess, tempfile, time
from pathlib import Path
from audit_nd_render_graph import EXPECTED
from replay_nd_particle_blend import Monitor

def run(elf, ai, qemu):
    data=elf.read_bytes()
    if hashlib.sha256(data).hexdigest()!=EXPECTED: raise ValueError("unsupported revision")
    off,=struct.unpack_from(">Q",data,32); stride,count=struct.unpack_from(">HH",data,54)
    segments=[struct.unpack_from(">IIQQQQQQ",data,off+i*stride) for i in range(count)]
    with tempfile.TemporaryDirectory(prefix="uc2-vision-") as temp:
        root=Path(temp); endpoint=root/"g"
        args=[qemu,"-M","pseries","-cpu","power8","-smp","1","-m","256","-S","-display","none","-nodefaults",
              "-nic","none","-serial","none","-monitor","none","-gdb",f"unix:{endpoint},server=on,wait=off"]
        for i,(kind,_flags,fileoff,va,_pa,sz,_memsz,_align) in enumerate(segments):
            if kind!=1 or not sz:continue
            # Extra ELF sections on disk must not overlay zero-initialized BSS.
            f=root/f"seg{i}";f.write_bytes(data[fileoff:fileoff+sz])
            args.extend(["-device",f"loader,file={f},addr={va:#x},force-raw=on"])
        vm=subprocess.Popen(args,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
        try:
            for _ in range(200):
                if endpoint.exists():break
                if vm.poll() is not None:raise RuntimeError(vm.stderr.read().decode())
                time.sleep(.025)
            g=Monitor(endpoint)
            try:
                def u(addr):return struct.unpack(">I",g.read(addr,4))[0]
                def execute(pc, *arguments, stop_at=0x2000100):
                    for reg,value in [(1,0x2020000),(2,0xe17d38),*enumerate(arguments,3),(64,pc),(65,1<<63|1<<25|1<<13),(67,0x2000100)]:
                        g.ok(f"P{reg:x}={value:016x}")
                    g.sock.settimeout(8); g.cmd("c")
                    pc1=int(g.cmd("p40"),16)
                    if pc1!=stop_at:
                        g.write(0x2600000,bytes.fromhex("7c7a02a6"));g.ok("P40=0000000002600000");g.cmd("s")
                        raise RuntimeError(f"routine {pc:x}: exception at {pc1:x}, SRR0="+g.cmd("p3"))
                g.word(0x2000100,0x60000000);g.ok("Z0,2000100,4")
                # Detect processor exceptions early instead of continuing through an empty vector.
                for addr in (0x300,0x400,0x700,0x800,0xf20):g.ok(f"Z0,{addr:x},4")
                # Run the ordinary SecurityGuard sensor getter on a live-vtable
                # actor. Only its actor pose, cached targEye and focus point
                # are inputs; no aiming, scripted pose or weapon override.
                npc=0x2180000;g.word(npc,0xd67568);g.word(npc+56,1);dest=0x2200000
                def w4(at,value):g.write(at,struct.pack(">4f",*value))
                sensors=[]
                import math
                for a in (-1.2,0.,.7):
                    for b in (-.5,0.,.8):
                        sa,ca=math.sin(a/2),math.cos(a/2); sb,cb=math.sin(b/2),math.cos(b/2)
                        q=(cb*sa,ca*sb,sb*sa,cb*ca)
                        w4(npc+0xa0,(0.,0.,0.,1.));w4(npc+0xb0,(0.,0.,0.,1.))
                        w4(npc+0x1510,(.13,1.75,.15,1.));w4(npc+0x1520,q);w4(npc+0x16e0,(0.,0.,100.,1.))
                        execute(0x1a6b84,dest,npc)
                        sensors.append({"in_q":q,"out":struct.unpack(">8f",g.read(dest,32))})
                # Native 251490 reads the guard's class/default profile and its
                # knowledge state. Inject only profile pointers and a synthetic
                # sensor pose/contact list, not results of either cone test.
                npc=0x2180000; handle=0x2190000; knowledge=0x21a0000; vision=npc+8480
                profile=0x21b0000; bank=0x21c0000; job=0x21d0000
                g.word(npc,0xd67568);g.word(npc+56,1);g.word(npc+0x2664,knowledge)
                g.word(handle,npc);g.word(vision+1280,handle);g.word(vision+1284,1)
                g.word(vision+1320,bank);g.word(bank,profile);g.word(bank+4,profile+32);g.word(bank+8,profile+64)
                assert int.from_bytes(g.read(0x1b11d0,4),"big")==0x386022dc and u(0x1b11d4)==0x6463f19e
                raw=ai.read_bytes();read=lambda off:struct.unpack_from(">I",raw,off)[0]
                root=read(16);symbols={read(root+8+i*8):read(root+12+i*8)for i in range(read(root+4))}
                table=read(symbols[0x5bfca00e]+12);start=read(table+4)
                lookup={read(start+8*i):read(start+8*i+4)for i in range(read(table))}
                bankrow=lookup[0xf19e22dc]
                for tier in range(3):
                    addr=read(bankrow+4*tier);assert read(addr-4)==0xc0813049
                    g.write(profile+32*tier,raw[addr:addr+32])
                g.write(job,bytes([1])+bytes(15));results={}
                import itertools
                # First set probes near/far, before/after/side and radius boundaries.
                # Remaining contacts vary all three local coordinates, including both
                # sides of the authored planes; native contact padding is always .4.
                order=(0.,.399,.401,1.,2.,4.,10.,34.99,35.01,49.99,50.01,74.99,75.01)
                pts=[tuple(sgn*d if j==axis else 0. for j in range(3)) for axis,sgn,d in itertools.product(range(3),(-1,1),order)]
                seed=0x1e1e08
                def sample():
                    nonlocal seed
                    seed=(1664525*seed+1013904223)&0xffffffff
                    return ((seed>>16)-32768)/32768
                pts += [tuple(sample()*s for _ in range(3)) for s in (1.,3.,12.,48.,85.) for _ in range(40)]
                g.ok("Z0,252c8c,4")
                for state in (0,1,2,3,4):
                    tier={1:1,3:2,4:2}.get(state,0)
                    row=struct.unpack(">8f",g.read(profile+32*tier,32))
                    cases=[]
                    for base in range(0,len(pts),32):
                        batch=pts[base:base+32]
                        for i in range(32):
                            xyz=batch[i] if i<len(batch) else (0.,0.,10000.)
                            g.write(vision+256+i*32,struct.pack(">4f",*xyz,1.))
                        g.word(knowledge+5200,state)
                        execute(0x252b80,vision,job+16,stop_at=0x252c8c)
                        dest=int(g.cmd("p3"),16)
                        g.write(dest,struct.pack(">8f",0.,0.,0.,1.,0.,0.,0.,1.))
                        g.ok("P40=0000000000252c90");g.cmd("c")
                        assert int(g.cmd("p40"),16)==0x2000100 and int(g.cmd("p3"),16)==608
                        execute(0x1e1e08,job,640,0)
                        inner,outer=struct.unpack(">QQ",g.read(job+16+80,16))
                        for i,pos in enumerate(batch):
                            cases.append([pos,bool(inner & (1<<i)),bool(outer & (1<<i))])
                    results[state]={"retail_profile":row,"cases":cases}
                return {"sensor_cases":sensors,"volume_cases":results}
            finally:g.sock.close()
        finally:
            vm.terminate()
            try:vm.wait(timeout=4)
            except subprocess.TimeoutExpired:vm.kill();vm.wait()

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf",type=Path)
    parser.add_argument("ai",type=Path)
    parser.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    args=parser.parse_args()
    if not args.qemu:parser.error("qemu-system-ppc64 unavailable")
    print(json.dumps(run(args.elf,args.ai,args.qemu),separators=(",",":")))
