#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Execute BCAS20097's NPC AdjustToGround helper on controlled support contacts.
No PS3 framebuffer/entire scene is claimed. Each algebraic step is checked against
the actual PPC instruction range. Includes the moving-actor state mask from an
installed anim-npc.bin when supplied.
"""
import argparse, json, math, shutil
from pathlib import Path
from struct import pack,unpack,unpack_from
from replay_nd_message_button import run

def sid(s):
    crc=0
    for c in s.encode():
        crc^=c<<24
        for _ in range(8):crc=((crc<<1)^(0x04c11db7 if crc&0x80000000 else 0))&0xffffffff
    return crc

def installed_states(p):
    b=p.read_bytes();out={}
    for name in ('s_ambient-idle','s_combat-gunout-idle','s_combat-gunout-walk','s_combat-gunout-run','s_script-full-body','s_script-full-body-ap'):
        k=pack('>I',sid(name));at=0;found=[]
        while (hit:=b.find(k,at))!=-1:
            at=hit+1
            if hit<4 or hit%4:continue
            ptr=unpack_from('>I',b,hit-4)[0]
            if b[ptr:ptr+len(name)+1]!=name.encode()+b'\0':continue
            found.append(unpack_from('>I',b,hit+8)[0])
        assert len(found)==1,(name,found)
        out[name]=found[0]
    return out


def sensor(g,u,execute):
    # Enter just after the actor-position getter, with its return value
    # loaded into v2. The original 1B1B8 calculates scene-space up.
    code,tmp,ray = 0x2008000,0x2292000,0x2293000
    g.ok("Z0,1b9580,4")
    rows = []
    for quat,up in [((0.,0.,0.,1.), (0.,1.,0.)),
                    ((.5,.5,.5,.5), (0.,0.,1.))]:
        g.write(tmp,pack('>4f',2.,3.,4.,1.))
        g.write(0x2020000+208,pack('>4f',*quat))
        for n,value in [(9,tmp),(26,ray),(31,ray),(30,u(0xe10028))]:
            g.ok(f'P{n:x}={value:016x}')
        g.write(code,pack('>2I',0x7c0000ce|(2<<21)|(9<<11),0x48000000|((0x1b9520-code-4)&0x3fffffc)))
        execute(code,stop_at=0x1b9580)
        p=unpack('>8f',g.read(ray,32))
        assert math.dist(p[:3],[v+.75*d for v,d in zip((2,3,4),up)])<1e-5
        assert math.dist(p[4:7],[v-d for v,d in zip((2,3,4),up)])<1e-5
        rows.append(dict(quat=quat,start=p[:3],end=p[4:7]))
    g.ok("z0,1b9580,4")
    return rows

def falling(g,u,execute):
    # Execute the caller, including integration at 1AFEB8, and stop before
    # blending the returned v2 with base-state suppression at 1AF514.
    actor,ctrl,code,tmp=0x2310000,0x2320000,0x2008000,0x2292000
    game,clock=0x2360000,0x2370000
    g.word(u(u(0xe106f4)-32768),game);g.word(game+80,clock)
    g.word(actor,0xd67a48);g.word(actor+5332,ctrl);g.word(actor+348,0)
    g.ok("Z0,1af514,4")
    def fl(a):return unpack('>f',g.read(a,4))[0]
    def ev(mode=0,enable=1,hit=0,dt=.016,vy=0.,seconds=0.,reset=0):
        g.word(ctrl+240,mode);g.word(actor+464,hit);g.write(actor+440,bytes([enable,reset]))
        g.write(actor+5872,b'\x01');g.write(actor+444,pack('>f',seconds));g.write(actor+5920,pack('>f',vy))
        g.write(clock+20,pack('>f',dt));g.write(0x2020000+320,pack('>4f',2,3,4,1));g.write(tmp,pack('>4f',2.13,3.04,4.19,1));g.write(actor+480,pack('>4f',2.13,2.82,4.19,1))
        for n,val in [(9,tmp),(27,actor),(28,actor),(30,0xda5930)]:g.ok(f'P{n:x}={val:016x}')
        g.write(code,pack('>2I',0x7c0000ce|(28<<21)|(9<<11),0x48000000|((0x1af4ec-code-4)&0x3fffffc)))
        execute(code,stop_at=0x1af514)
        g.word(code,0x7c0001ce|(2<<21)|(11<<11));g.ok(f'Pb={tmp:016x}');g.ok(f'P40={code:016x}');g.cmd('s')
        return dict(mode=mode,enabled=enable,hit=hit,prev_vy=vy,seconds=seconds,dt=dt,v=fl(actor+5920),t=fl(actor+444),active=g.read(actor+5872,1)[0],p=unpack('>4f',g.read(tmp,16))[:3])
    tests=[ev(),ev(vy=2.,seconds=.2),ev(vy=2.,seconds=.2,enable=0),ev(vy=2.,seconds=.2,hit=1),ev(vy=2.,seconds=.2,hit=1,reset=1),ev(vy=2.,seconds=2.75,dt=.25),ev(vy=2.,seconds=2.76,dt=.25)]
    for m in range(1,11):tests.append(ev(mode=m,vy=1.,seconds=.1))
    g.ok("z0,1af514,4")
    for row in tests:
        if row["hit"]:
            assert row["v"] == 0 and row["t"] == 0
            continue
        v = row["prev_vy"] + row["dt"] * 10
        ordinary = not ((616 >> row["mode"]) & 1)
        position = (2.,3.-v*row["dt"],4.) if ordinary and row["enabled"] else (2.13,3.04,4.19)
        seconds = (row["seconds"] + row["enabled"]*row["dt"]) if ordinary else 0.
        assert abs(row["v"]-v) < 1e-5 and abs(row["t"]-seconds) < 1e-5, row
        assert math.dist(row["p"],position)<1e-5, row
        # 1AA9F4 clears +5872 and invokes vslot +124h after >3s. No
        # owner at +348 in the fixture; do not infer a scripted death.
        assert row["active"] == int(seconds<=3.), row
    return tests

def transfer(g,u,execute):
    # Entry to the Soldier +0xCC callback. BCAS20097 dereferences the
    # controller's weak handle; synthesize the two actors' handle slots,
    # not the result of owner resolution.
    actor,rigid,shape,owner,record=0x2410000,0x2420000,0x2430000,0x2440000,0x2450000
    handle=0x2460000
    g.word(u(0xe10394)-32768,handle)
    def make(index,slot):
        frame=0x2470000+index*0x100
        g.write(frame,pack('>8f',float(index),40.,5.,1.,0.,0.,0.,1.))
        g.word(handle+index*4,frame)
        g.write(frame+0x48,pack('>IH',10+index,index))
        g.write(slot,pack('>II',handle+index*4,10+index))
        return frame
    old=make(1,actor+144+8)
    new=make(2,record+556)
    g.word(actor,0xd67a48)
    g.word(rigid+64,shape);g.write(shape+12,b'\x01')
    g.word(rigid+128,handle+12);g.word(rigid+132,36)
    g.word(handle+12,owner);g.word(owner+0x38,36)
    g.ok('Z0,1ac0d8,4')
    rows=[]
    for case,parent,want in [('level',0,0),('unregistered',1,old),('controller',2,new)]:
        g.word(owner+304,record if parent==2 else 0)
        g.word(rigid+128,handle+12 if parent!=0 else 0)
        execute(u(u(0xd67a48+0xcc)),actor,rigid,stop_at=0x2000100 if want==old else 0x1ac0d8)
        target=old if want==old else int(g.cmd('p4'),16)
        assert target==want,(case,target,want)
        rows.append(dict(case=case,registered=hex(target)))
    g.ok('z0,1ac0d8,4')
    return rows

def turn(g,u,execute,states):
    # 1AEEFC through 1AF0EC. Supply the already sampled root delta at
    # sp+304, previous heading +336 and NPC desired heading +208.
    actor,ctrl,code,tmp=0x2310000,0x2320000,0x2008000,0x2292000
    game,clock,layer,entry,cfg=0x2360000,0x2370000,0x2340000,0x2350000,0x2380000
    sp=0x2020000
    g.word(u(u(0xe106f4)-32768),game);g.word(game+80,clock);g.write(clock+20,pack('>f',.016))
    g.word(actor+5332,ctrl);g.word(actor+5340,0);g.write(actor+5984,pack('>f',100.))
    g.word(layer+808,entry);g.word(layer+812,entry);g.word(entry,layer+808);g.word(entry+4,layer+808);g.write(entry+228,pack('>f',1.))
    def q(deg):
        a=math.radians(deg)/2
        return pack('>4f',0,math.sin(a),0,math.cos(a))
    g.ok("Z0,1AF0EC,4")
    def ev(move,mode,flags,delta):
        g.word(cfg+220,move);g.word(ctrl+240,mode);g.word(entry+120,flags)
        g.write(sp+336,q(120));g.write(sp+208,q(161.4))
        for p in [sp+288,sp+416,ctrl+944]:g.write(p,bytes(16))
        for p in [sp+304,sp+432]:g.write(p,q(delta))
        for n,val in [(14,flags),(18,cfg),(19,layer),(27,actor),(28,actor),(30,0xda5930)]:g.ok(f'P{n:x}={val:016x}')
        g.word(code,u(0x1aedc4));g.word(code+4,0x48000000|((0x1aeefc-code-4)&0x3fffffc))
        execute(code,stop_at=0x1AF0EC)
        g.word(code,0x7c0001ce|(30<<21)|(11<<11));g.ok(f'Pb={tmp:016x}');g.ok(f'P40={code:016x}');g.cmd('s')
        v=unpack('>4f',g.read(tmp,16));yaw=math.degrees(2*math.atan2(v[1],v[3]))
        return dict(move=move,ctrl=mode,flags=hex(flags),delta=delta,final_delta=round(yaw,4))
    rows=[ev(m,c,f,d) for m in (0,1,2) for c in (0,2,4) for f in states.values() for d in (0,6)]
    g.ok("z0,1AF0EC,4")
    # 1B0034 tests the 0x200 bit before the 1AFA08 mask-weight test.
    # 1AFA30..1AFA80 clamp speed*dt: 100/sec here to make a mistaken
    # automatic turn obvious. Do not assume that rate in the host.
    for row in rows:
        if row['ctrl']==2 and row['move']!=2 and not int(row['flags'],16)&0x20c:
            expected=41.4
        elif row['move']==0 and row['ctrl']!=4:
            expected=0.
        else:
            expected=row['delta']
        assert abs(row['final_delta']-expected)<1e-3,row
    return rows

# 7C1118 requests blend curve 1, 2E29BC advances translation weight,
# E5A28 mixes align motion in 1AC150, 2EC578 independently folds state
# flags. Supply one known idle delta (zero), a non-zero delta and identity
# rotations, so a missing motion blend is independently detectable.
def motion(g,u,e,states):
    code,tmp,entry=0x2008000,0x2292000,0x2294000
    layer=0x2340000
    g.word(layer+812,entry);g.word(entry+4,layer+808)
    g.word(layer+808,entry);g.word(entry,layer+808)
    g.word(entry+120,states['s_script-full-body'])
    g.write(u(u(0xe10258)-32764)+27,b'\x00')
    def call(f,pc,*a):
        g.write(tmp,pack('>f',f));g.ok(f'P9={tmp:016x}')
        g.word(code,0xc0290000);g.word(code+4,0x48000000|((pc-code-4)&0x3fffffc));e(code,*a)
    data=tmp+0x100
    for k in range(2):g.write(data+k*32,pack('>8f',.05*k,.03*k,.04*k,0.,0.,0.,0.,1.))
    rows=[]
    for seconds in (.2,.5):
        g.word(entry+204,1)
        g.write(entry+220,pack('>2f',seconds,seconds))
        elapsed=0.
        for dt in (0.,.016,.046,.07,.074,.23,.1):
            elapsed+=dt
            call(dt,0x2e29bc,entry)
            weight=unpack('>f',g.read(entry+228,4))[0]
            call(weight,0xe5a28,data+64,data,data+32)
            delta=unpack('>3f',g.read(data+64,12))
            e(0x2ec578,layer,16,2)
            g.word(code,0xd82b0000);g.ok(f'Pb={tmp:016x}');g.ok(f'P40={code:016x}');g.cmd('s')
            mask=unpack('>d',g.read(tmp,8))[0]
            assert abs(weight-min(elapsed/seconds,1.))<1e-6,(dt,weight,seconds)
            assert abs(weight-mask)<1e-6,(weight,mask)
            assert max(abs(a-weight*b) for a,b in zip(delta,(.05,.03,.04)))<1e-6,delta
            rows.append(dict(dt=dt,seconds=seconds,weight=weight,delta=delta,mask=mask))
    return rows

# 2E01E8 clamps the normalized start in the animation state, not seconds.
def player_support(g,u,e):
    # 5420E4: independently verify the single-player support probe inputs
    # after the transform getter, and the +CC parent callback on a supplied
    # contact. Does not emulate the Havok query nor the entire player tick.
    sp,tmp,code=0x2020000,0x2292000,0x2008000
    actor,rigid,owner,handle=0x24a0000,0x24b0000,0x24c0000,0x24d0000
    toc=u(0xe10590);controller=actor+512
    def reg(i,x):g.ok(f'P{i:x}={x:016x}')
    for pc in (0x542248,0x577dfc,0x542290,0x54238c):g.ok(f'Z0,{pc:x},4')
    assert u(u(0xd72488+0xcc))==0x577dfc
    g.word(actor,0xd72488)
    g.write(tmp,pack('>5f',2.,3.,4.,1.,0.))
    g.write(code,pack('>3I',0x7c0000ce|(2<<21)|(9<<11),0xc3e90010,0x48000000|((0x5421a4-code-8)&0x3fffffc)))
    reg(9,tmp);reg(25,0);reg(30,toc);reg(31,u(toc-32492))
    e(code,stop_at=0x542248)
    start=unpack('>3f',g.read(sp+224,12))
    delta=unpack('>3f',g.read(sp+144,12))
    g.word(code,0xd8290018);reg(9,tmp);reg(64,code);g.cmd('s')
    radius=unpack('>d',g.read(tmp+24,8))[0]
    assert start==(2.,3.5,4.) and delta[0]==delta[2]==0. and abs(delta[1]+.85)<1e-6 and abs(radius-.40)<1e-6
    assert u(sp+120)==26
    g.word(u(0xe10394)-32768,handle)
    parent=0x24e0000
    g.word(handle,owner);g.word(owner+56,1)
    g.word(handle+4,parent);g.write(parent+72,pack('>IH',42,1))
    g.write(owner+144+8,pack('>II',handle+4,42))
    rows=[]
    for name,pat,shape,entity,want in [('miss',0,0,0,0),('skip',64,rigid,0,None),
            ('moving',0x18000002,rigid,0,rigid),('nested',0x18000002,rigid,handle,parent)]:
        reg(24,actor);reg(26,controller);reg(27,controller);reg(31,sp+468)
        g.word(sp+448,pat);g.word(sp+460,shape);g.word(sp+468,entity)
        g.write(rigid+144,pack('>Q',1<<12))
        e(0x542280,stop_at=0x577dfc if want is not None else 0x542290)
        actual=int(g.cmd('p4'),16) if want is not None else None
        assert actual==want,(name,actual,want)
        rows.append(dict(case=name,parent=actual))
    return dict(start=start,delta=delta,radius=radius,filter=u(sp+120),results=rows)

def npc_schedule(g,u,e):
    # Retail NpcManager: stop after constructing the dispatch list,
    # before any virtual character update. Every handle has a generation.
    mgr=0x2540000
    actors={n:mgr+0x200*n for n in (5,6,7,8)}
    keys={a:n for n,a in actors.items()}
    for n,a in actors.items():
        g.word(a+48,a+80);g.word(a+56,n+100);g.word(a+80,a)
    for pc in (0x1de47c,0x1df17c,0x1deb5c):
        g.ok(f'Z0,{pc:x},4')
    g.word(mgr+8,8);e(0x1de438,mgr,stop_at=0x1de47c)
    assert u(mgr+8)==0
    expected=[];cursor=0;out=[]
    def add(n):
        e(0x1de91c,mgr,actors[n])
        if n not in expected: expected.append(n)
        assert u(mgr)==len(expected)
    def remove(n):
        e(0x1ddbe8,mgr,actors[n]);i=expected.index(n);expected[i]=expected[-1];expected.pop()
        assert u(mgr)==len(expected)
    def advance():
        nonlocal cursor
        cursor=cursor+1 if cursor+1<len(expected) else 0
        e(0x1df050,mgr,stop_at=0x1df17c)
        actual=u(mgr+8)
        table=int(g.cmd('p1a'),16)
        order=[keys[u(table+4*i)]for i in range(len(expected))]
        assert actual==cursor and order==expected[cursor:]+expected[:cursor],(cursor,actual,expected,order)
        out.append(dict(active=expected.copy(),cursor=actual,dispatch=order))
    add(7);advance();add(6);add(5);add(7)
    for _ in range(3):advance()
    remove(7);advance();add(8);advance();remove(6);advance();remove(5);advance()
    # Invalidate both ends, leaving a stale tail in the vacated slot.
    add(7);add(5);add(6)
    for n in [8,6]: g.word(actors[n]+56,0)
    for expected_slots in [[6,7,5],[5,7]]:
        e(0x1dea90,mgr,stop_at=0x1deb5c)
        slots=[keys[u(mgr+16+i*8)-80] for i in range(u(mgr))]
        assert slots==expected_slots,slots
        out.append(dict(after_invalid_handles=slots))
    return out

def scripted_skill(g,u,e):
    # 1B644C installs a 230F5C controller at component +24. Check the
    # constructor's final vtable, not the transient base class at d68ce8.
    actor=0x23a0000
    vp=u(u(0xE100CC)-32696)
    assert vp==0xd68c48 and u(u(vp+0x1c))==0x230e10 and u(u(vp+0x20))==0x230de0
    for bp in (0x240d30,0x240e24,0x1ce50c,0x1ce594,0x1ce5b0):g.ok(f'Z0,{bp:x},4')
    g.word(actor,0xd67a48);g.write(actor+512,b'\0')
    rows=[]
    for active in (False,True,False):
        if active: e(0x240cfc,actor+512,actor,stop_at=0x240d30)
        else:
            g.ok(f'P1c={actor+512:016x}');e(0x240e18,stop_at=0x240e24)
        e(0x240cf4,actor+512);assert int(g.cmd('p3'),16)==int(active)
        for has_skill in (False,True):
            g.word(actor+9936,actor+0x4000 if has_skill else 0)
            g.ok(f'P1f={actor:016x}');g.ok(f'P1c={actor:016x}')
            bp=0x1ce50c if active else 0x1ce594 if has_skill else 0x1ce5b0
            e(0x1ce564,stop_at=bp)
            rows.append(dict(scripted=active,active_skill=has_skill,branch=hex(bp)))
    return rows

def phase(g,u,e):
    code,tmp,obj=0x2008000,0x2292000,0x2294000
    g.word(obj-4,0xef949d7d)
    g.word(code,0xc0290000) # lfs f1,0(r9)
    g.word(code+4,0x48000000|((0x2e01e8-code-4)&0x3fffffc))
    rows=[]
    for f in [-.125,0.,.25,.8,1.,1.25,13.2]:
        g.write(tmp,pack('>f',f));g.ok(f'P9={tmp:016x}');e(code,obj,0,0)
        x=unpack('>f',g.read(obj+16,4))[0]
        assert abs(x-min(1,max(0,f)))<1e-6
        rows.append(dict(request=f,normalized=x))
    return rows

# 22B8B8 calls actor +1b8 with the max-HP value; test this dispatch
# target (1B12E4) and the subsequent death predicate (3D308) separately
# from any later animation, physics or lifetime handling.
def damage(g,u,e):
    actor,hp,game,clock,settings=0x2310000,0x2320000,0x2360000,0x2370000,0x2390000
    g.word(u(u(0xe106f4)-32768),game);g.word(game+80,clock);g.word(clock+12,100)
    g.word(u(u(0xe1045c)-32752),0);g.word(actor+348,hp)
    rows=[]
    g.word(u(0xe10024)-32760,settings)
    for health,enabled,nokill in [(100,1,0),(57,1,0),(57,0,0),(57,1,1)]:
        e(0xa2374,hp);g.word(hp+44,health);e(0xa2214,hp,enabled)
        g.write(settings+37,bytes([nokill]))
        e(0x1b12e4,actor,u(hp+48))
        left=u(hp+44)
        e(0x3d308,actor)
        dead=int(g.cmd('p3'),16)
        assert left==(health if nokill else 0 if enabled else 1) and dead==int(left==0)
        rows.append(dict(health=health,enabled=enabled,nokill=nokill,left=left,dead=dead))
    return rows


def handoff(g,u,e):
    # Execute the original 1B98F8 tail in isolation, starting after 3E188.
    # Active controller slots return their respective busy bits. Stop before
    # the virtual character switch, recording whether it was dispatched.
    actor,ctrl,state=0x2380000,0x2385000,0x2386000
    stub=0x2008800;end=0x1ba050
    for n in (0,1):
        o=ctrl+0x1000*(n+1)
        g.word(ctrl+8+4*n,o);g.word(o,o+0x100)
        g.word(o+0x118,o+0x200);g.word(o+0x200,stub);g.word(o+0x204,0xe17d38)
    g.word(actor,0xd67a48);g.word(actor+5352,ctrl)
    g.write(stub,pack('>II',0x88630004,0x4e800020))
    g.ok(f'Z0,{end:x},4');g.ok('Z0,1ba018,4')
    rows=[]
    for age in (0,3,4,14):
        for skip,primary,secondary,switched in [(0,0,0,0),(0,0,1,0),(0,1,0,0),(0,0,0,1),(1,1,0,0),(1,0,1,0)]:
            g.word(state+16,age);g.write(state+12,bytes([skip]))
            g.write(ctrl+0x1004,bytes([primary]));g.write(ctrl+0x2004,bytes([secondary]))
            g.ok(f'P1c={state:016x}');g.ok(f'P1f={actor:016x}')
            send=not switched and not secondary and (skip or (age>3 and not primary))
            e(0x1b9f84,switched,stop_at=0x1ba018 if send else end)
            rows.append(dict(ticks=age,skip=skip,active=[primary,secondary],already=switched,switch=bool(send)))
    g.ok('z0,1ba018,4');g.ok(f'z0,{end:x},4')
    return rows


def character_plane(g,u,execute):
    # BCAS's 0x9CBF38 atom 16, X/X (aligned) vs X/Y (perpendicular).
    # Feed the two hkpConeLimitConstraintAtom headers from npc-normal-base.
    # Stop immediately after the scalar store, before history offset or
    # solver response. The original fast atan2 differs from libm.
    a,b,atom,result=0x2310000,0x2320000,0x2330000,0x2340000
    sp=0x2020000;stop=0x9ce3dc
    g.ok(f'Z0,{stop:x},4')
    g.word(sp+2184,result)
    g.write(sp+2048,pack('>f',1.))
    g.write(b,pack('>8f',1.,0.,0.,0.,0.,1.,0.,0.))
    rows=[]
    for mode in (0,1):
        g.write(atom,pack('>H6B3f',16,1,0,mode,mode,0 if mode else 56,0,0.,0.,.8))
        for t in (-1.,-.68,-.31,-.1,.1,.31,.68,1.):
            g.write(a,pack('>4f',math.cos(t),math.sin(t),0.,0.))
            for reg,v in [(15,a),(17,b),(24,atom),(31,atom)]:
                g.ok(f'P{reg:x}={v:016x}')
            execute(0x9cccdc,stop_at=stop)
            v=unpack('>f',g.read(result+48,4))[0]
            expected=t if mode else abs(t)
            assert abs(v-expected)<.006,(mode,t,v)
            rows.append(dict(mode=mode,angle=t,value=v,exact=expected))
    g.ok(f'z0,{stop:x},4')
    return rows


def check(g,u,execute,states):
    actor,ctrl,code,tmp=0x2310000,0x2320000,0x2008000,0x2292000
    g.word(actor+5332,ctrl);g.word(ctrl+240,0);g.word(actor+464,1)
    # Supply v2=previous world position, v3=proposed world position using caller ABI.
    # The callee returns the corrected position in v2.
    def evaluate_grounded(a,b,y,reset):
        g.write(tmp,pack('>8f',*a,1,*b,1));g.write(actor+480,pack('>4f',b[0],y,b[2],1));g.write(actor+441,bytes([reset]))
        g.ok(f'P9={tmp:016x}');g.ok(f'Pa={tmp+16:016x}')
        g.write(code,pack('>3I',0x7c0000ce|(2<<21)|(9<<11),0x7c0000ce|(3<<21)|(10<<11),0x48000000|((0x1aa760-code-8)&0x3fffffc)))
        execute(code,actor)
        g.word(code,0x7c0001ce|(2<<21)|(11<<11));g.ok(f'Pb={tmp:016x}');g.ok(f'P40={code:016x}');g.cmd('s')
        return list(unpack('>4f',g.read(tmp,16))[:3])
    rows=[]
    for name,a,b,y,reset in [('flat',(0,1,0),(.02,1,0),1,0),('downhill',(0,1,0),(.02,1,0),.98,0),
                             ('stationary',(0,1,0),(0,1,0),.8,0),('explicit-ground-reset',(0,1,0),(0,1,0),.8,1)]:
        actual=evaluate_grounded(a,b,y,reset);goal=(b[0],y,b[2]);delta=math.dist(a,b);dist=math.dist(a,goal)
        expected=goal if reset else [a[i]+(goal[i]-a[i])*min(1.,delta/dist)if dist else a[i]for i in range(3)]
        assert math.dist(actual,expected)<1e-5,(name,actual,expected)
        rows.append(dict(case=name,previous=a,requested=b,hit_y=y,return_position=actual))
    # Check the native 0x2ec578 prioritized state flag fold. Source copies
    # the 0x48 state record to entry+0x6c, incl. flags at +0xc -> +0x78.
    layer,entry=0x2340000,0x2350000
    g.word(layer+812,entry);g.word(entry+4,layer+808);g.write(entry+228,pack('>f',1.))
    headings=turn(g,u,execute,{k:v for k,v in states.items() if not k.startswith("s_script-")})
    states=dict(states,positive_control_bit_0x10=0x10);weights={}
    for name,flags in states.items():
        g.word(entry+120,flags);execute(0x2ec578,layer,16,2)
        g.word(code,0xd82b0000);g.ok(f'Pb={tmp:016x}');g.ok(f'P40={code:016x}');g.cmd('s')
        v=unpack('>d',g.read(tmp,8))[0];assert v==float(bool(flags&16)),(name,v)
        weights[name]=dict(flags=hex(flags),suppression=v)
    return dict(scope='original PPU helpers, controlled live actor; not PS3 same-frame proof',
                motion=rows,heading=headings,ground_suppression_weights=weights,sensor_zero=sensor(g,u,execute),
                unsupported=falling(g,u,execute),support_transfer=transfer(g,u,execute),
                script_motion=motion(g,u,execute,states),start_phase=phase(g,u,execute),
                script_damage=damage(g,u,execute),death_handoff=handoff(g,u,execute),
                character_plane=character_plane(g,u,execute),script_skill=scripted_skill(g,u,execute),
                player_support=player_support(g,u,execute),npc_schedule=npc_schedule(g,u,execute))

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);p.add_argument('anim_npc',type=Path);p.add_argument('--qemu',default=shutil.which('qemu-system-ppc64'));args=p.parse_args()
    if not args.qemu:p.error('qemu-system-ppc64 required')
    states=installed_states(args.anim_npc)
    print(json.dumps(run(args.elf,args.qemu,lambda g,u,e:check(g,u,e,states)),indent=2))
