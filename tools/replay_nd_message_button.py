#!/usr/bin/env python3
"""Controlled input tests for the BCAS20097 message dismissal predicate D0E08.
Uses the owner's own, hash-checked retail executable, in offline PPC RAM.
This reproduces the gate's return value, not an execution of the entire scene.
"""
import argparse, hashlib, json, shutil, struct, subprocess, tempfile, time
from pathlib import Path
from audit_nd_render_graph import EXPECTED
from replay_nd_particle_blend import Monitor

def run(elf, qemu, fixture=None):
    data=elf.read_bytes()
    if hashlib.sha256(data).hexdigest()!=EXPECTED: raise ValueError("unsupported revision")
    off,=struct.unpack_from(">Q",data,32); stride,count=struct.unpack_from(">HH",data,54)
    segments=[struct.unpack_from(">IIQQQQQQ",data,off+i*stride) for i in range(count)]
    with tempfile.TemporaryDirectory(prefix="uc2-pair-") as temp:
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
                    if pc1!=stop_at:raise RuntimeError(f"routine {pc:x}: unexpected stop at {pc1:x}, expected {stop_at:x}")
                g.word(0x2000100,0x60000000);g.ok("Z0,2000100,4")
                # Detect processor exceptions early instead of continuing through an empty vector.
                for addr in (0x300,0x400,0x700,0x800,0xf20):g.ok(f"Z0,{addr:x},4")
                if fixture is not None:return fixture(g,u,execute)
                globals_toc=u(0xe0fec4); g_pad=u(globals_toc-32736)
                # No current player, no menu-active flag, and no scripts are booted.
                # Write only the sampled controller 0 raw state. +0x780 pad base,
                # +0x94 rising, +0x98 falling +0x9c held (AFCD8).
                results=[]
                for key,pressed,held,expected in (("none",0,0,0),("cross-press",0x20,0x20,0),
                            ("triangle-press",0x10,0x10,0),("square-held",0,0x40,0),
                            ("square-rise",0x40,0x40,1),("square-and-cross",0x60,0x60,1)):
                    g.word(g_pad+0x814,pressed);g.word(g_pad+0x818,0);g.word(g_pad+0x81c,held)
                    execute(0xd0e08,0x2190000,0x00800201)
                    result=int(g.cmd("p3"),16);assert result==expected,(key,result)
                    results.append({"sample":key,"rising":pressed,"held":held,"native_return":result})
                return {"producer":"AE318, AFCD8","entry":"D0E08","flags":"0x00800201",
                  "legit_scope":"input gate only, not a full PS3 in-game session","result":results}
            finally:g.sock.close()
        finally:
            vm.terminate()
            try:vm.wait(timeout=4)
            except subprocess.TimeoutExpired:vm.kill();vm.wait()

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path);p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    args=p.parse_args()
    if not args.qemu: p.error("qemu-system-ppc64 is required")
    print(json.dumps(run(args.elf,args.qemu),indent=2))
