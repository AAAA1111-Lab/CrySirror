#!/usr/bin/env python3
"""Replay two BCAS20097 retail action-registry static initializers in private PPC RAM.
No game or art is bundled. Replays registrations and real rear-entry predicates on controlled actor inputs, not a full in-game handler choice.
Supply the user's own matching decrypted ELF. No guest networking or game save.
"""
import argparse, hashlib, json, shutil, struct, subprocess, tempfile, time
from pathlib import Path
from audit_nd_render_graph import EXPECTED
from audit_nd_particle_post import PAK
from replay_nd_particle_blend import Monitor

def run(elf, qemu, guard_pak=None, courtyard_choice=False):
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
                # Real SecurityGuard vtable slots: animation selector +7C and native class
                # init +10 share D67568. Stop the intact constructor after its faction write,
                # before running unrelated setup that needs a fully booted live game.
                assert u(u(0xd67568+0x7c))==0x1fce74
                initialization=u(u(0xd67568+0x10)); assert initialization==0x1fe340
                receiver=0x2190000;classes={}
                for name,vt,stop,expected in (("SecurityGuard",0xd67568,0x1fe38c,2),("SlaBeast",0xd677d8,0x1fef54,3),("Soldier",0xd67a48,0x2024d8,2)):
                    init=u(u(vt+0x10));g.word(receiver+256,0xabcdef01);g.ok(f"Z0,{stop:x},4")
                    execute(init,0x2198000,receiver,0,stop_at=stop);g.ok(f"z0,{stop:x},4")
                    val=u(receiver+256);assert val==expected
                    classes[name]={"init":hex(init),"stop_after_initial_write":hex(stop),"faction":val}
                guard_faction=classes["SecurityGuard"]["faction"]
                # Run the retail default 12x12 table initializer before querying it. This
                # excludes subsequent relationship changes made by other scripts/tasks.
                execute(0x86020)
                matrix=[list(struct.unpack(">12I",g.read(0xe1f6fc+i*48,48))) for i in range(12)]
                execute(0x85a58,guard_faction,1); guard_player=int(g.cmd("p3"),16)&0xffffffff
                assert matrix[guard_faction][1]==guard_player==2
                faction_fixture={"type_defaults":classes,
                                 "guard_faction":guard_faction,"default_vs_player_faction_1":guard_player,
                                 "matrix_default":matrix}
                manager=0xf42610; captures=[]
                for pc in (0x5d02e0,0x5fc04c):
                    execute(pc,1,65535); counts=list(struct.unpack(">13Q",g.read(manager+0x3400,13*8)))
                    if any(n>256 for n in counts):raise RuntimeError(f"invalid registry: {counts}")
                    captures.append({"initializer":hex(pc),"category_counts":counts})
                n=captures[-1]["category_counts"][1]
                if not n:raise RuntimeError("category 1 was not registered")
                rows=[]
                for i in range(n):
                    row=u(manager+(256+i)*4);vt=u(row);op=lambda offset:u(u(vt+offset))
                    def label(at):
                        # These descriptors carry original symbol strings, not pointers in the archive.
                        if not 0x10000 <= at < 0xd5b560:return None
                        name=data[at-0x10000:at-0x10000+128].split(b"\0",1)[0]
                        return name.decode("ascii") if name and name.isascii() and all(32<=x<127 for x in name) else None
                    execute(op(0xb8),row)
                    actual_score=int(g.cmd("p3"),16);actual_score=(actual_score+2**31)%2**32-2**31
                    rows.append({"effective_priority_in_fixture":actual_score,"row":hex(row),"vtable":hex(vt),"predicate":hex(op(0x28)),"score_method":hex(op(0xb8)),
                                 "registered_priority":u(row+404) if op(0xb8)==0x5f5638 else None,
                                 "player_enter":label(u(row+188)),"player_follow":label(u(row+192)),
                                 "query_exclusion_method":hex(op(0xe4)),"data_188":hex(u(row+188)),"data_196":hex(u(row+196)),
                                 "data_200":hex(u(row+200)),"flag_366":g.read(row+366,1)[0]})
                assert {0xf4e790,0xf4e940,0xf4eaf0}.issubset(int(r["row"],16) for r in rows)
                fixture = None; combined = None
                if guard_pak:
                    # Call the original *asset* predicate, using actual PAK ANIM headers/ICE
                    # hierarchy words in a controlled lookup registry, not a simulated live level.
                    pak=PAK(guard_pak); have={}
                    def sid(text):
                        crc=0
                        for byte in text.encode():
                            crc ^= byte<<24
                            for _ in range(8):crc=((crc<<1)^(0x04c11db7 if crc>>31 else 0))&0xffffffff
                        return crc
                    for i in range(pak.u32(16)):
                        st=pak.u32(44+12*i)
                        for j in range(pak.u32(st+12)):
                            item=st+pak.u32(st+24+16*j)
                            if pak.text(st+pak.u32(item+12))!="ANIM":continue
                            name=pak.text(st+pak.u32(item+4)); body=item+32
                            have[name]=(sid(name),pak.u32(body+20),pak.u32(pak.u32(body+8)+4))
                    # Known C++ interfaces F3704 (actor +292), 575744 (live player handle),
                    # 2EAC18 (+172 lookup; optional mapping skipped), and 2E95C8 (bank + hierarchy).
                    hero,other,hmodel,nmodel,hcell=0x2120000,0x2130000,0x2140000,0x2150000,0x2160000
                    g.word(0xf40424,hcell);g.word(0xf40428,7);g.word(hcell,hero);g.word(hero+56,7)
                    g.word(hero+292,hmodel);g.word(other+292,nmodel)
                    g.write(other+40,struct.pack(">Q",1<<13))
                    fixture=[];combined=[];choice=None
                    # The original SecurityGuard ctor registers state slot 3
                    # (1FD48C/2061FC -> 234618), not a stubbed getter.
                    ai,know=0x2250000,0x2251000
                    kv=u(u(0xe100dc)-32724);assert kv==0xd68f38 and u(u(kv+0x60))==0x233990
                    g.word(other+5352,ai);g.word(ai+12,know);g.word(know,kv)
                    # Vectors are supplied at their public PPU ABI boundary.
                    # Synthetic controller inputs only: this stub does not replace any predicate.
                    def veccall(code,*args,vect,stop=0x2000100):
                        stub=0x2290000
                        for i,vs in enumerate(vect):
                            at=0x2292000+16*i;r=9+i;v=2+i
                            g.write(at,struct.pack(">4f",*vs));g.ok(f"P{r:x}={at:016x}")
                            g.word(stub+i*4,0x7c0000ce|(v<<21)|(r<<11))
                        jump=stub+4*len(vect);g.word(jump,0x48000000|((code-jump)&0x03fffffc))
                        execute(stub,*args,stop_at=stop)
                        return int(g.cmd("p3"),16)&0xffffffff

                    for stem in ("sleeper","backhand"):
                        row=0xf4e790 if stem=="sleeper" else 0xf4e940
                        original=[]
                        for index,(role,model) in enumerate([("hero",hmodel),("npc",nmodel)]):
                            symbol,bank,hierarchy=have[f"{role}-open-bk-rnk-ko-{stem}-enter"]
                            table,cell,entry,clip=(0x2170000+index*0x4000+k for k in (0,0x100,0x200,0x300))
                            g.word(model+172+84,bank);g.word(model+172+88,hierarchy)
                            g.word(0xecef50+12*index,bank);g.word(0xecef50+12*index+4,table)
                            # 1CC00: single-bucket table, then handle -> resource (1CD48).
                            g.word(table+16,1);g.word(table+20,symbol);g.word(table+24,cell);g.word(cell,entry)
                            g.word(entry+0x34,bank);g.word(entry+0x28,clip);g.word(clip+4,hierarchy)
                            original.append((model,table,symbol,bank,hierarchy))
                        g.word(0xed0750,2)
                        for mode in ("both-original","no-hero-enter","no-npc-enter","different-hero-bank","different-npc-bank"):
                            for model,table,symbol,bank,hierarchy in original:
                                hide=(mode=="no-hero-enter" and model==hmodel) or (mode=="no-npc-enter" and model==nmodel)
                                mismatch=(mode=="different-hero-bank" and model==hmodel) or (mode=="different-npc-bank" and model==nmodel)
                                g.word(table+20,0 if hide else symbol);g.word(model+172+84,0 if mismatch else bank)
                            execute(0x5d7960,row,hero,other)
                            passed=int(g.cmd("p3"),16)!=0
                            if passed!=(mode=="both-original"):raise ValueError(f"role/lookup operand mismatch: {stem}/{mode}={passed}")
                            fixture.append({"handler":hex(row),"controlled_case":mode,"original_ppu_asset_compatible":passed})
                        # Same real resource lookup tables; restore both assets.
                        for model,table,symbol,bank,hierarchy in original:
                            g.word(table+20,symbol);g.word(model+172+84,bank)
                        # The shared AI slot at +C returns its real +64/+68 knowledge record
                        # through vtable D68F38+60 (233990). Actor F39A8 reads the
                        # composed parent/local position and quaternion. The global player
                        # uses 57C400 (D72488+10), the identical handle checked by 575744.
                        # Only rear approaches in this fixture: do not stand in for the
                        # front/head-joint exception path or the live broadphase.
                        import math
                        g.word(hero,0xd72488);g.word(other,0xd67568)
                        pp=(-98.664,9.5,65.244,1.);op=(-98.94626,9.563905,63.57471,1.)
                        forward=(.2,0.,-.98,0.);qy=-2.8797932;ph=math.atan2(forward[0],forward[2])
                        for actor,point,yaw in ((hero,pp,ph),(other,op,qy)):
                            g.write(actor+0xa0,struct.pack(">8f",0.,0.,0.,1.,0.,0.,0.,1.));g.write(actor+0xc0,struct.pack(">8f",*point,0.,math.sin(yaw/2),0.,math.cos(yaw/2)))
                        if courtyard_choice and stem=='sleeper':
                            from replay_nd_courtyard_choice import run_choice
                            choice=run_choice(g,u,execute,veccall,sid,guard_pak,hero,other,hmodel,nmodel,know,op,forward)
                        for state,dy in [(x,.064)for x in range(7)]+[(0,.5),(0,.50001),(0,-.5),(0,-.50001)]:
                            g.word(know+64,state)
                            r=veccall(0x5d7134,row,hero,other,vect=((0.,dy,0.,1.),(0.,0.,0.,1.),(0.,0.,1.,0.)))
                            assert r==int(state not in (4,5) and abs(dy)<=.5),(state,dy,r)
                            combined.append({"handler":hex(row),"state":state,"dy":dy,"common_predicate":r})
                            w=(pp,(op[0],pp[1]+dy,op[2],1.),forward)
                            for gate in [0x600eb8,0x601458,0x601b78 if stem=="sleeper" else 0x601d00]:
                                t=veccall(gate,row,hero,other,vect=w)
                                assert t==int(state not in (4,5,6) and abs(dy)<=.5),(hex(gate),state,dy,t)
                                combined[-1][hex(gate)]=t
                return {"scope":"two retail initializer families only; not a live choice or an exhaustive engine count","initialization":captures,"category_1":rows,
                        "courtyard_choice":choice if guard_pak else None,"rear_predicate_controls":combined,"fixture_game_type":0,"original_asset_predicate_fixture":fixture,"retail_guard_faction":faction_fixture}
            finally:g.sock.close()
        finally:
            vm.terminate()
            try:vm.wait(timeout=4)
            except subprocess.TimeoutExpired:vm.kill();vm.wait()
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("elf",type=Path);p.add_argument("--guard-pak",type=Path,help="optional uncompressed anim-security-guard.pak for original asset predicate controls");p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"));p.add_argument("--courtyard-choice",action="store_true",help="include single-guard native selector controls; needs two other adjacent uncompressed fight PAKs");a=p.parse_args()
    if not a.qemu:p.error("qemu-system-ppc64 required")
    if a.courtyard_choice and not a.guard_pak:p.error("--courtyard-choice requires --guard-pak")
    print(json.dumps(run(a.elf,a.qemu,a.guard_pak,a.courtyard_choice),indent=2))
