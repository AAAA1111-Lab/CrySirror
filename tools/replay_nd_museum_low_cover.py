#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run BCAS20097's stationary cover-action roster against an original courtyard.
Inputs are the owner's extracted ELF/PAKs. Uses an isolated PPC address space,
neutral manager, no dynamic actors/splines, and sphere casts on the original
two collision sources via traversal_region. This is not a PS3 scene capture.
"""
from pathlib import Path
import struct,math,sys,shutil,json,os,argparse
from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_cover_feature_roster import fixture as roster
from struct import pack,unpack
ap=argparse.ArgumentParser(description=__doc__)
ap.add_argument('elf',type=Path);ap.add_argument('feature_pak',type=Path);ap.add_argument('world_pak',type=Path)
ap.add_argument('--probe',type=Path,default=Path('target/debug/examples/traversal_region'))
ap.add_argument('--animation-pak',type=Path,help='original proto.pak; run the native starting-phase search on its real AP channel')
ap.add_argument('--movement-settings',type=Path,help='also run the front low-edge post-entry action with original player-settings.bin')
ap.add_argument('--corner-witness',action='store_true',help='run the museum forward-Circle script inhibit and physical clearance controls (requires movement settings and front side)')
ap.add_argument('--corner-handoff',action='store_true',help='also execute the fixed-placement second action, emit a dedicated handoff receipt, not a second full roster sweep')
ap.add_argument('--side',choices=['front','back','west','east'],default='front')
ap.add_argument('--pair-query-frame',type=Path,help='original right-side probe with a measured edge-1141 moving contact JSON (back side only)')
a=ap.parse_args()
if a.pair_query_frame and a.side!='back':ap.error('--pair-query-frame requires --side back')
if a.corner_handoff:a.corner_witness=True
if a.corner_witness and not (a.movement_settings and a.animation_pak and a.side=='front'):ap.error('--corner-witness requires --movement-settings, --animation-pak and --side front')
p=PAK(a.feature_pak)
def fixture(g,u,execute):
 def f(a):return unpack('>f',g.read(a,4))[0]
 def reg(i):return int(g.cmd('p%x'%i),16)
 def floats(a,n=4):return unpack('>'+str(n)+'f',g.read(a,4*n))
 ray_log=[]
 def measure(pos,delta,radius):
  import subprocess,re
  v=','.join(map(str,[*pos,*delta,radius]));env=dict(os.environ,ND_QUERY_SWEEP=v)
  paths=[str(a.world_pak),str(a.feature_pak)]
  s=subprocess.check_output([str(a.probe),'-107','-106','48','49','4','5',*paths],env=env,text=True)
  hits=[]
  for ln in s.splitlines():
   if ln.startswith('sweep'):
    match=re.search(r'triangle=(\d+) t=([\d.-]+) pat=([0-9a-f]+) normal=Vec3\(([^)]+)\)',ln)
    if not match: raise ValueError(ln)
    i,t,pat,nn=match.groups();hits.append((float(t),int(i),pat,nn,ln.split()[1]))
  hits.sort();return hits[0] if hits else None
 def physical():
  pc=reg(64);lr=reg(67)
  if pc==0x6c5a10:
   arr,count=reg(3),reg(5);mask=g.read(reg(4),8).hex()
   assert (lr,count,mask) in [(0x556c70,2,'000000c000000000'), (0x500a04,2,'0000011a00000000'), (0x567f30,3,'0000011a00000000'), (0x560c40,10,'0000051a00000000')], (hex(lr),count,mask)
   for j in range(count):
    pos=floats(arr+144*j,3);delta=floats(arr+144*j+16,3);r=f(arr+144*j+32)
    # 0xc0 selects NPC/allied-NPC; the deliberately empty dynamic fixture has none.
    hit=measure(pos,delta,r) if mask!='000000c000000000' else None
    ray_log.append(dict(pc=hex(lr),pos=pos,delta=delta,radius=r,mask=mask,hit=hit))
    print('batch',ray_log[-1],file=sys.stderr,flush=True)
    g.write(arr+144*j+132,pack('>f',hit[0] if hit else -1.))
   g.ok(f'P40={lr:016x}')
  elif pc==0x6c5258:
   pos=floats(reg(3),3);delta=floats(reg(4),3);res=reg(6);mask=g.read(reg(7),8).hex()
   # Preserve candidate code, inspect FPR through a save and restore the scratch GPR.
   gpr12=reg(12);g.ok('Pc=0000000002293000');g.ok('P40=0000000002000104');g.cmd('s');r=callretfloat();g.ok(f'Pc={gpr12:016x}')
   hit=None if mask=='000000c000000000' else measure(pos,delta,r); t=hit[0] if hit else -1.
   ray_log.append(dict(pc=hex(lr),pos=pos,delta=delta,radius=r,mask=mask,hit=hit));print('single',ray_log[-1],file=sys.stderr,flush=True)
   if res!=0:
    # Geometry-only witness. Record hit material flags so native rejects
    # non-solid/transparent faces where applicable (6C4E70 +32).
    print("record",hex(res),"mask",mask,"call",hex(lr),"hit",hit,file=sys.stderr)
    if hit:
     assert mask=='0000011a00000000' or (a.corner_witness and mask=='0000011e00000000' and lr in (0x55f0d4,0x55f15c,0x55f1d4)),(mask,hex(lr))
     nn=tuple(float(z) for z in hit[3].split(','))
     g.write(res,pack('>4f',*nn,t));g.word(res+32,int(hit[2],16))
   else: assert mask=='0000011a00000000' or (a.corner_witness and mask=='0000011e00000000' and lr in (0x55f0d4,0x55f15c,0x55f1d4)), (mask,hex(lr))
   g.write(0x2600010,pack('>f',t));g.write(0x2600020,bytes.fromhex('c02300004e800020'))
   g.ok('P3=0000000002600010');g.ok('P40=0000000002600020')
  else:return False
  g.cmd('c')
  return True
 def stub(call,*args,vecs=(),fs=(),stop=0x2000100):
  addr=0x2290000;inp=0x2292000
  code=[]
  for i,v in enumerate(vecs):
   g.write(inp+16*i,pack('>4f',*v));g.ok(f'P{9+i:x}={inp+16*i:016x}');code.append(0x7c0000ce|((2+i)<<21)|((9+i)<<11))
  for i,v in enumerate(fs):
   g.write(inp+256+8*i,pack('>d',v));g.ok(f'Pb={inp+256:016x}');code.append(0xc8000000|((i+1)<<21)|(11<<16)|(8*i))
  if len(vecs)>2 and len(fs): # use r12 rather than stomping v4's vector source r11
   g.ok(f'Pb={inp+32:016x}');g.ok(f'Pc={inp+256:016x}');
   for j in range(len(fs)):code[len(vecs)+j]=(code[len(vecs)+j]&~0x1f0000)|(12<<16)
  if call==0x5572d0:code.append(0x39200000) # native player +193D, zero optional mode
  code.append(0x48000000|((call-(addr+4*len(code)))&0x3fffffc));g.write(addr,pack('>%dI'%len(code),*code))
  try: execute(addr,*args,stop_at=stop)
  except RuntimeError:
   while physical():pass
   if reg(64)==stop:return
   at=reg(64);lr=reg(67);rg=[hex(reg(i)&0xffffffff)for i in range(3,11)];g.word(0x2600000,0x7c7a02a6);g.ok('P40=0000000002600000');g.cmd('s');raise RuntimeError(f'at {at:x} fault {reg(3):x},lr {lr:x},args={rg}')
 def callretfloat():return unpack('>d',g.read(0x2293000,8))[0]
 g.word(0x2000104,0xd82c0000) # stfd f1,0(r12) for subsequent inspection
 regs=roster(g,u,execute)
 base=0x3000000; own=0x2930000; q=0x2800000
 pk=bytearray(p.b)
 for slot,to in p.pointers.items():struct.pack_into('>I',pk,slot,base+to)
 g.write(base,pk)
 dbs=p.items['FEATURE_DB_2'];assert len(dbs)==1,len(dbs)
 db=base+dbs[0];tc=u(0xe10530)
 # Single original source package in an isolated static-level broadphase.
 # Ignore dynamic bodies here. The long-term criterion requires the real solids too.
 g.write(u(tc-32332)+1,b'\x01');g.word(tc-32264,db)
 g.write(u(tc-32252)+56,pack('>q',-1))
 g.word(u(tc-32500),own);g.write(own,pack('>8f',0,0,0,1,0,0,0,1));g.word(own+72,0x1639);g.write(own+76,pack('>H',0x4c1));g.word(u(u(0xe10394)-32768)+4*0x4c1,own)
 sc=u(0xe0fdc8); g.word(u(u(0xe1059c)-32388)+8,0x2a00000) # no runtime spline activation assumed yet
 # Pool-only guest allocator with 64K per request (largest native temporary <64K).
 g.word(0x23e0000,0x3400000);g.write(0x910548,pack('>5I',0x3d60023e,0x806b0000,0x3d830001,0x918b0000,0x4e800020))
 al=u(0xe10b0c);g.word(u(al-8179*4)+12,0x2e00000)
 sp=0x2020000;g.write(sp+0x78,pack('>3Q',0xffffffffffffffff,0,0))
 here,expected={'front':((-103.95,6.,53.33),(1143,'EdgeEnterLeft')),'back':((-103.95,6.,50.17),(1141,'EdgeEnterRight')),'west':((-105.55,6.,51.75),(1142,'EdgeEnterRight')),'east':((-97.45,6.,51.75),(1144,'EdgeEnterLeft'))}[a.side];yaw=2.14;forward=(math.sin(yaw),0,math.cos(yaw))
 # Register a real player handle in the test actor pool. The selector may
 # query its actual current heading instead of its desired direction.
 hero=0x2330000;cell=0x22b0000
 g.word(0xf40424,cell);g.word(0xf40428,7);g.word(cell,hero);g.word(hero+56,7)
 g.write(hero+0xa0,pack('>8f',0,0,0,1,0,0,0,1));g.write(hero+0xc0,pack('>8f',*here,1,0,math.sin(yaw/2),0,math.cos(yaw/2)))
 stub(0x5572d0,q,vecs=((*forward,0),(*here,1),(0,0,0,0)),fs=(f(u(0xe10648)-32296),f(u(0xe10648)-32692)))
 count,edges,corners=u(q+64),u(q+12356),u(q+26704);print('RESULT query',count,edges,corners,'process',floats(q+26720),floats(q+26752),f(q+26768),f(q+26772),hex(u(q+26776)),file=sys.stderr)
 edgebase=u(db);cornerbase=u(db+8)
 es=[]
 for i in range(edges):
  rec=q+68+24*i;raw=u(rec);es.append(dict(index=(raw-edgebase)//64,contact=floats(rec+12,3),flags=hex(int.from_bytes(g.read(raw+60,2),'big'))))
 cs=[]
 for i in range(corners):
  rec=q+12368+112*i;raw=u(rec+104);cs.append(dict(index=(raw-cornerbase)//52,p0=floats(rec,3),flags=hex(u(rec+80))))
 print('ES',es,'CS',cs,file=sys.stderr)
 for pc in (0x6c5a10,0x6c5258):g.ok(f'Z0,{pc:x},4')
 manager=0x23d0000
 score_rows=[]
 for i in range(len(regs['rows'])):
  cand=u(manager+184+4*i); print('score runtime original',regs['rows'][i]['name'],file=sys.stderr,flush=True)
  # save return float at public boundary, via separate GDB single step.
  stub(u(u(u(cand)+28)),cand,q);g.ok('Pc=0000000002293000');g.ok('P40=0000000002000104');g.cmd('s')
  score=callretfloat();where=u(cand+68); ix=(where-edgebase)//64 if edgebase<=where<edgebase+64*u(db+4) else None
  posed=None
  if i in (32,33) and score<1e30:
   ret=0x2390000;stub(0x56b9d8,ret,cand+176,u(cand+144))
   posed=dict(phase_ids=[hex(u(cand+off)) for off in (128,132,136,140)],target=floats(ret+48,3),quat=floats(ret+64))
   if a.pair_query_frame:
    trace=json.loads(a.pair_query_frame.read_text())
    assert a.side=='back' and ix==trace['edge']==1141 and trace['state'][0]=='edge-move-right'
    model,layer,active=0x2490000,0x29b0000,0x29c0000
    g.word(manager+172,hero);g.word(hero+292,model);g.word(model+152,1);g.word(model+8,layer);g.word(layer+12,1933168780);g.write(layer+48,b'\1');g.word(layer+808,active)
    pp=trace['hero'];ph=trace['yaw']
    for tx in (hero+144,active+16,manager+448):
     g.write(tx+16,pack('>8f',0,0,0,1,0,0,0,1));g.write(tx+48,pack('>8f',*pp,1,0,math.sin(ph/2),0,math.cos(ph/2)))
    move=u(manager+184+4*35);g.word(move+8,hero);g.word(manager+440,move)
    g.write(manager+560,g.read(cand+176,200));g.write(manager+560+16,pack('>f',pp[0]))
    def dumpvec(j):
     save11=reg(11);pc=reg(64);g.word(0x2f00100,0x7c0001ce|(j<<21)|(11<<11));g.ok('Pb=0000000002f00000');g.ok('P40=0000000002f00100');g.cmd('s');v=floats(0x2f00000);g.ok(f'P40={pc:016x}');g.ok(f'Pb={save11:016x}');return v
    def dumpf1():
     r12=reg(12);pc=reg(64);g.ok('Pc=0000000002293000');g.ok('P40=0000000002000104');g.cmd('s');val=callretfloat();g.ok(f'P40={pc:016x}');g.ok(f'Pc={r12:016x}');return val
    # Isolate the original producer and its vtable queries from asynchronous
    # scene scheduler, not from the real edge feature or static collider.
    for addr in (0x3a74f0,0x3aa938,0x3ab7d8):g.word(addr,0x4e800020)
    g.write(0x3a6f98,pack('>2I',0x38600000,0x4e800020))
    for addr in (0x3a8d5c,0x3a7e18,0x3aad98):g.ok(f'Z0,{addr:x},4')
    stub(0x55bc40,manager,stop=0x3a8d5c)
    rays=[]
    for _ in range(5):
     pc=reg(64);lr=reg(67)
     if pc==0x3a8d5c:
      j=reg(4);assert j==len(rays);sta=dumpvec(2);end=dumpvec(3);rays.append(dict(j=j,start=sta[:3],end=end[:3],radius=0.))
     elif pc==0x3a7e18:
      assert reg(4)==1;rays[1]['radius']=dumpf1()
     elif pc==0x3aad98:break
     else:raise ValueError((hex(pc),hex(lr)))
     g.ok(f'P40={lr:016x}');g.cmd('c')
    assert len(rays)==2 and rays[1]['radius']>0.,rays
    for item in rays:
     start,end=item['start'],item['end'];delta=tuple(b-a for a,b in zip(start,end));item['hit']=measure(start,delta,item['radius'])
    # Feed previous batch into the retail vector getter, sentinel handling and
    # manager cache, rather than deducing polarity from the native branch.
    qptr=manager+1204; vt=0x2f04100;opd=0x2f04200;code=0x2f04300
    g.word(qptr,vt);g.word(vt+48,opd);g.word(opd,code);g.word(opd+4,0xe17d38)
    g.write(code,pack('>2I',0x38600001,0x4e800020))
    g.write(0x3a6f98,pack('>2I',0x38600001,0x4e800020))
    g.word(0x3acb28,0x4e800020)
    g.word(qptr+28,2);g.word(qptr+64,0x2f05000)
    g.ok('Z0,55bcd0,4')
    def consume(h,cache):
     for j,hit in enumerate(h):
      ray=0x2f05000+j*64; rec=0x2f06000+j*128
      g.word(ray+52,rec);g.word(ray+60,0 if hit is None else 1)
      if hit is not None:g.write(rec+28,pack('>f',hit));g.word(rec+40,0)
     g.word(manager+1280,cache)
     stub(0x55bc40,manager,stop=0x55bcd0)
     flags=g.read(manager+1276,2).hex()
     stub(0x552d28,manager)
     return {'bytes_1276_1277':flags,'remembered_side':u(manager+1284),'side_eligible':reg(3)&0xffffffff}
    hs=[item['hit'][0] if item['hit'] else None for item in rays]
    actual=consume(hs,2);wrong=consume(hs,3);blocked=consume([hs[0],.5],2)
    assert actual['bytes_1276_1277']=='0101' and actual['side_eligible']==1
    assert wrong['side_eligible']==0 and blocked['side_eligible']==0
    return dict(measured=actual,wrong_side=wrong,blocked_side=blocked,source='retail 55BC40 geometry, supplied host animation placement, original planter edge, original static courtyard triangles. No dynamic PS3 scene capture.',edge=ix,feature_direction=floats(manager+560+176),rays=rays)
   # Observe the SID actually passed to the animation-command constructor.
   # These peripheral/model/manager updates do not choose the animation.
   # No global player-effects, velocity service or task registry in the fixture.
   g.word(manager+172,hero);g.word(cand+8,hero);g.word(hero+292,0x2490000);g.word(0x2490000+168,0x24a0000)
   for service in (0x12e518,0x5668fc,0xd78b0):g.word(service,0x4e800020)
   if a.animation_pak is None:
    # State-only mode: do not claim the initial timing was tested.
    g.write(0x2ec850,pack('>3I',0x3d600260,0xc02b0010,0x4e800020))
    g.write(0x2600010,pack('>f',0.5))
   else:
    from audit_nd_campaign_tasks import sid
    pkg=PAK(a.animation_pak)
    pr=bytearray(pkg.b);pb=0x6000000
    for at,to in pkg.pointers.items():struct.pack_into('>I',pr,at,pb+to)
    # Choose a real animation from the given native reference SID, which
    # is computed by the original start method and checked at the boundary.
    stid=u(cand+128);stub(0x552500,stid);ref=reg(3)&0xffffffff
    ents=[]
    for vpg in range(pkg.u32(16)):
     page=pkg.u32(44+12*vpg)
     for j in range(pkg.u32(page+12)):
      aptr=page+pkg.u32(page+24+16*j)
      if pkg.text(page+pkg.u32(aptr+12))!="ANIM":continue
      nm=pkg.text(page+pkg.u32(aptr+4))
      if sid(nm)==ref:ents.append((nm,aptr))
    assert len(ents)==1,(hex(ref),ents)
    nm,aptr=ents[0];print("true phase ref",nm,hex(pb+aptr),file=sys.stderr)
    g.write(pb,pr);g.word(0x2601010,ref);g.word(0x2601014,pb+aptr)
    # Only replace lookup of the right original PAK animation, assert that
    # the guest requested its actual hash. Everything downstream reads PAK data.
    g.write(0x2eac18,pack('>7I',0x3d600260,0x818b1010,0x7c046000,0x41820008,0x7fe00008,0x806b1014,0x4e800020))
   g.ok('Z0,4fd72c,4');stub(0x56d288,cand,stop=0x4fd72c)
   queued=reg(4);assert queued==u(cand+128),hex(queued)
   posed['queued_state']=hex(queued)
   if a.animation_pak is not None:
    posed.update(reference=nm,phase=f(cand+384))
    expected_phase=0.5192309617996216 if a.side in ('front','east') else 0.5625
    assert abs(posed['phase']-expected_phase)<1e-6,posed
   if a.movement_settings is not None:
    assert a.side=='front' and a.animation_pak, 'movement witness needs front and original proto.pak'
    # Rest at the selected native planar target (not a whole-level original play).
    g.ok('z0,4fd72c,4');ctx=0x2900000
    g.word(ctx+736,hero)
    g.word(hero+0x1914,manager);g.word(hero+0x1908,0x29a0000);g.word(hero+0x19c8,0x29a0000)
    g.word(0x29a0000,0x29a2000);g.word(0x29a5000,0x29a5100);g.write(0x29a5100,bytes.fromhex('386000004e800020'))
    # No firearm/attack/aim and no context-exclusive buttons in this input fixture.
    for ofs in (0x30,0x12c,0xd4,0xfc,0xf4,0x9c,0x3c,0xe4):g.word(0x29a2000+ofs,0x29a5000)
    g.word(0x2490000+152,1);g.word(0x2490000+8,0x29b0000);g.word(0x29b0000+12,1933168780);g.write(0x29b0000+48,b"\x01");g.word(0x29b0000+808,0x29c0000)
    pos,quat=posed['target'],posed['quat']
    for tx in (hero+0x90,0x29c0010,manager+448):
     g.write(tx+16,pack('>8f',0,0,0,1,0,0,0,1));g.write(tx+48,pack('>8f',*pos,1,*quat))
    g.word(hero+80,0x2990000);g.word(0x2990000+12,0);g.word(ctx+740,0)
    g.word(hero+496,0x29d0000);g.word(0x29d0000+80,0x29d1000);g.write(0x29d1000,pack(">II",0x29d1000,0x29d1000))
    rest=u(manager+184+4*30);g.word(rest+8,hero)
    print('manager feature',hex(u(manager+560)),hex(u(manager+564)),g.read(manager+560+196,3).hex(),file=sys.stderr)
    # Original player-settings.bin symbol 0x76d51f47 resolves to payload +0x590.
    bb=a.movement_settings.read_bytes(); rt=struct.unpack_from('>I',bb,0x10)[0]; sy=dict(struct.iter_unpack('>II',bb[rt+8:rt+8+8*struct.unpack_from('>I',bb,rt+4)[0]]))
    key=0x76d51f47; value=bb[sy[key]:sy[key]+4];g.write(0x28f0020,value);g.word(0x28f0000,key)
    g.write(0x1581bc,pack('>7I',0x3d60028f,0x818b0000,0x7c036000,0x41820008,0x7fe00008,0x386b0020,0x4e800020))
    outs=[]
    for x,z in ((1,0),(-1,0),(0,0),(0,-1)):
     g.write(ctx+676,pack('>3f',x,0,z));g.write(ctx+648,pack('>f',abs(x)+abs(z)))
     print('begin rest',x,z,file=sys.stderr,flush=True);stub(0x55f844,rest,ctx)
     active=reg(3)&0xffffffff
     print('real direction return',x,z,hex(active),file=sys.stderr,flush=True)
     outs.append([x,z,hex(active)])
    assert outs==[[1,0,'0xec72786'],[-1,0,'0x233689c2'],[0,0,'0x17759bc8'],[0,-1,'0x17759bc8']],outs
    posed['rest_actions']=outs
    collect=[]
    for x,z in ((1,0),(-1,0)):
     g.word(manager+440,rest);g.word(manager+176,0x12345)
     g.write(ctx+676,pack('>3f',x,0,z));g.write(ctx+648,pack('>f',1))
     g.ok('Z0,4fed6c,4')
     stub(0x554da8,manager,ctx,stop=0x4fed6c)
     action=u(manager+440);observed=reg(4)&0xffffffff
     print('dispatch',x,hex(action),hex(u(action+12)),hex(observed),u(manager+176),file=sys.stderr,flush=True)
     collect.append([x,hex(u(action+12)),hex(observed),u(manager+176)])
     g.ok('z0,4fed6c,4')
    assert collect==[[1,'0xec72786','0x7bc6011',3],[-1,'0x233689c2','0x7ab8eecd',3]],collect
    posed['dispatches']=collect
    if a.corner_witness:
     # The courtyard tutorial disables normal exit and exit-over. Toggle only
     # the separate exit-around flag; never synthesize the winning action.
     g.write(0xf50503,b'\x01');g.write(0xf5047e,b'\x01')
     rows=[]
     for px,want_near in ((-103.92,False),(-99.2,False),(-98.73,True),(-98.3956757,True)):
      xx=(px,pos[1],pos[2])
      g.write(manager+560+16,pack('>3f',px,7.000008,pos[2]))
      for tx in (hero+0x90,0x29c0010,manager+448):g.write(tx+48,pack('>4f',*xx,1))
      g.word(rest+8,hero);g.word(manager+440,rest)
      for button,disabled in ((False,False),(True,False),(True,True)):
       g.write(ctx+676,pack('>3f',0,0,-1));g.write(ctx+648,pack('>f',1));g.word(ctx+204,128*button);g.write(0xf50528,bytes([disabled]))
       before=len(ray_log);stub(0x55f844,rest,ctx);observed=reg(3)&0xffffffff
       expected_action=0x551dc460 if want_near and button and not disabled else 0x17759bc8
       assert observed==expected_action,(px,button,disabled,hex(observed))
       casts=[r for r in ray_log[before:] if r['pc'] in ('0x55f0d4','0x55f15c','0x55f1d4')]
       if observed==0x551dc460:
        assert [r['pc'] for r in casts]==['0x55f0d4','0x55f15c','0x55f1d4'] and [bool(r['hit']) for r in casts]==[False,True,False],casts
       rows.append(dict(world=xx,forward=(0,0,-1),input_bit_in_ctx204=button,inhibit_around=disabled,action=hex(observed),clearance=casts))
     # Real manager dispatch; break where the selected action posts its anim.
     g.write(0xf50528,b'\0');g.word(manager+440,rest);g.word(ctx+204,128)
     g.ok('Z0,4fd72c,4');stub(0x554da8,manager,ctx,stop=0x4fd72c)
     action=u(u(manager+440)+12);state=reg(4)&0xffffffff
     assert (action,state)==(0x551dc460,0x6e8988b8),(hex(action),hex(state))
     g.ok('z0,4fd72c,4')
     if a.corner_handoff:
      # At an ordinary (no external placement stack) transition, 2E67C0
      # copies the state's base from 2E2780 of the previous list head.
      # We feed exactly this front-edge placement, not skinned Drake's yaw.
      # We do NOT emulate a whole original running game or its render.
      state_base=xx;chosen=u(manager+440);g.word(chosen+8,hero)
      assert u(u(0xe105a0)-32744)+0x107==0xf50503
      g.write(0x2e77b0,pack('>3I',0x3c608b0e,0x60632b8f,0x4e800020)) # actual second state, not a mocked action answer
      controls=[]
      for auto,held,rising in ((False,False,False),(False,True,True),(False,True,False),(True,False,False)):
       g.write(chosen+40,bytes([1,0]));g.word(ctx+204,int(rising)*128);g.word(ctx+212,int(held)*128);g.write(0xf50503,bytes([auto]))
       n=len(ray_log);stub(0x56b894,chosen,ctx);chosen_action=reg(3)&0xffffffff
       active=chosen_action==0x4d40b209
       assert active==(auto or (held and not rising)),(auto,held,rising,hex(chosen_action))
       if not active:assert chosen_action==0xe5fee850
       casts=[v for v in ray_log[n:] if v['pc']=='0x56b67c']
       assert len(casts)==int(active)
       edge_cand=u(manager+184+4*32);raw=u(edge_cand+68);next_edge=(raw-edgebase)//64 if active else None
       if active:assert next_edge==1144 and casts[0]['hit'] and abs(casts[0]['hit'][0]-.5)<.001
       controls.append(dict(auto_override=auto,held=held,rising=rising,action=hex(chosen_action),edge=next_edge,probe=casts))
      # Original selected EdgeEnterLeft computes its *own* target, entry
      # choice, request SID and phase. It need not be the same as first entry.
      g.word(edge_cand+8,hero);g.word(manager+440,edge_cand)
      ret=0x2390000;stub(0x56b9d8,ret,edge_cand+176,u(edge_cand+144))
      dest=floats(ret+48,3);orient=floats(ret+64)
      g.ok('Z0,4fd72c,4');stub(0x56d288,edge_cand,stop=0x4fd72c)
      posted=reg(4)&0xffffffff;entry_phase=f(edge_cand+384);g.ok('z0,4fd72c,4')
      assert posted==0x143ce67c and abs(entry_phase-.5)<1e-5
      assert abs(dest[0]+98.00233)<.001 and abs(dest[2]-52.24863)<.001
      return dict(scope='original BCAS20097 fixed feature + static courtyard collision, injected known second animation SID, no dynamic actors or whole-game PS3 frame',from_edge=1143,front_state_placement=dict(position=state_base,orientation=quat),first_action=hex(action),first_state=hex(state),forward_gate=rows,reacquire=controls,to_edge=1144,position=dest,orientation=orient,next_state=hex(posted),next_phase=entry_phase)
     posed['forward_corner']=dict(selector_controls=rows,direct_post=dict(action=hex(action),state=hex(state)),scope='fixed real front edge, original left rest action; later action and handoff not covered')

  score_rows.append(dict(pose=posed,name=regs['rows'][i]['name'],score=score,selected_edge=ix if posed else None,contact=floats(cand+80,3) if posed else None))
  print('row',score_rows[-1],file=sys.stderr)
 valid=[r for r in score_rows if r['score']<1e30];assert [(r['selected_edge'],r['name']) for r in valid]==[expected],valid
 assert abs(valid[0]['pose']['target'][1]-6.)<.001
 return dict(scores=score_rows,scope='retail query against one loaded PAK, isolated registry, no dynamic colliders or active splines',physics=ray_log,query_position=floats(q+26720),edges=es,corners=cs)
print(json.dumps(run(a.elf,shutil.which('qemu-system-ppc64'),fixture),indent=2))
