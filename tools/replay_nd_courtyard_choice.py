"""Controlled collision-interface fixture for the first Museum paired-selector.
Runs guest code via replay_nd_paired_registry; no retail code or assets shipped.
The stage, knowledge and three controlled primary outcomes must not be confused
with a live PS3 save or a recorded in-game Havok query.
"""
import struct
from audit_nd_particle_post import PAK

def run_choice(g, u, execute, veccall, sid, guard_pak, hero, other, hmodel,
               nmodel, know, actor_position, forward):
    def word(at, value): g.word(at, value)
    controller,cell,focus=0x22a0000,0x22b0000,0x22c0000
    group=u(u(0xe105e0)-0x7ec8)
    word(hero+6552,controller); word(controller,0xd764d8); word(controller+172,hero)
    word(group,1); word(group+16,cell); word(group+20,17)
    word(cell,other); word(other+56,17); word(other+256,2)
    # Fixture focus, not a captured target joint. Only the miss case uses the roster.
    word(other+316,focus); g.write(focus+56,b"\x04")
    g.write(focus,struct.pack(">4f",actor_position[0],10.61,actor_position[2],1.))
    word(other+48,cell); word(other+264,0x22d0000)
    for actor,offset,addr,ctor in ((other,9824,0x22d2000,0x1b0c30),
                                   (other,348,0x22d4000,0xa2374),
                                   (hero,348,0x22d5000,0xa2374),
                                   (other,9828,0x22d8000,0x1b826c)):
        word(actor+offset,addr);execute(ctor,addr)
        if offset==348: word(addr+44,100)

    # Register actual ANIM name/bank/rig keys from the three encounter packages.
    signatures=((0x27e57f43,0xef94465d),(0x2628a5dc,0x6077142a))
    by_role=[{},{}]
    for name in ('anim-fight-museum','anim-fight-soldier','anim-security-guard'):
        p=PAK(guard_pak.with_name(name+'.pak'))
        for i in range(p.u32(16)):
            st=p.u32(44+12*i)
            for index in range(p.u32(st+12)):
                item=st+p.u32(st+24+16*index); body=item+32
                if p.text(st+p.u32(item+12))!='ANIM': continue
                key=sid(p.text(st+p.u32(item+4)))
                signature=p.u32(body+20),p.u32(p.u32(body+8)+4)
                if signature in signatures: by_role[signatures.index(signature)][key]=signature
    restore=g.read(0xecef50,24)
    for role,(model,(bank,rig)) in enumerate(zip((hmodel,nmodel),signatures)):
        keys=by_role[role];cap=2*len(keys)+1;table=0x2320000+0x100000*role
        word(model+256,bank);word(model+260,rig)
        word(0xecef50+12*role,bank);word(0xecef54+12*role,table);word(table+16,cap)
        used=set()
        for i,key in enumerate(sorted(keys)):
            slot=key%cap
            while slot in used: slot=(slot+1)%cap
            used.add(slot)
            h,e,c=table+0x14000+4*i,table+0x20000+0x60*i,table+0x80000+16*i
            word(table+20+8*slot,key);word(table+24+8*slot,h);word(h,e)
            word(e+52,bank);word(e+40,c);word(c+4,rig)
    layers=u(u(0xe10354)-32756)
    for i,name in ((1,'background'),(6,'npc'),(7,'allied-npc')):
        assert (u(layers+i*8),u(layers+i*8+4))==(sid(name),i)
    assert u(u(0xd6d468+0x80))==0x3a7e18 # writes the sweep radius; not the reach
    rows=[]
    for state in (0,4):
        for primary in ('miss','guard-hit','invalid-null-owner-hit'):
            word(know+64,state); g.write(controller+216,b'\0'*16)
            g.ok('Z0,6c5258,4'); veccall(0x5dc3b0,controller,vect=(forward,),stop=0x6c5258)
            assert g.read(int(g.cmd('p7'),16),8).hex()=='000000c000000200'
            g.ok('z0,6c5258,4');g.ok('Z0,6c5a10,4')
            scratch=0x2600000
            g.write(scratch,struct.pack('>f',-1. if primary=='miss' else .2))
            word(int(g.cmd('p6'),16)+0x34,cell if primary=='guard-hit' else 0)
            g.write(scratch+16,bytes.fromhex('c02300004e800020')) # return float from physics boundary via f1
            g.ok(f'P3={scratch:016x}');g.ok(f'P40={scratch+16:016x}')
            ledge_queries=0
            while True:
                g.cmd('c');pc=int(g.cmd('p40'),16)
                if pc==0x2000100:break
                assert pc==0x6c5a10 and int(g.cmd('p43'),16)==0x5fe31c
                ptr=int(g.cmd('p3'),16);assert int(g.cmd('p5'),16)==2 and ledge_queries==0
                segments=[struct.unpack('>3f',g.read(ptr+144*j,12))+struct.unpack('>3f',g.read(ptr+144*j+16,12))+struct.unpack('>f',g.read(ptr+144*j+32,4)) for j in range(2)]
                expected=[(-98.94626,10.563905,63.57471,-.458484,0.,-2.711511,.25),
                          (-99.40474,10.563905,60.86320,-.176808,-2.060500,-1.045657,.25)]
                assert all(abs(x-y)<.0001 for actual,wanted in zip(segments,expected) for x,y in zip(actual,wanted))
                # Recorded on the same ordinary Continue input at 231.536 s:
                # first cast clear; second hit the level floor (PAT 1).
                # The predicate reads only sign (valid hit vs no hit), not distance/normal.
                for j,val in enumerate((-1.,.39500347)):g.write(ptr+144*j+132,struct.pack('>f',val))
                ledge_queries+=2;g.ok('P40='+g.cmd('p43'))
            selected=u(controller+216);expected=0xf4e940 if state==0 and primary!='invalid-null-owner-hit' else 0
            assert selected==expected and bool(int(g.cmd('p3'),16))==bool(expected)
            assert u(controller+228)==1
            if expected:assert u(controller+220)==cell and u(controller+224)==17
            anchor=orientation=None
            if expected:
                anchor=struct.unpack('>3f',g.read(selected+224+48,12))
                orientation=struct.unpack('>4f',g.read(selected+224+64,16))
                assert all(abs(x-y)<.0001 for x,y in zip(anchor,actor_position))
                assert abs(abs(sum(x*y for x,y in zip(orientation,(0.,.9964949,0.,-.08365387))))-1.)<.00001
            rows.append(dict(action_anchor=anchor,action_rotation=orientation,knowledge=state,controlled_primary=primary,selected_row=hex(selected),
                             target_handle_generation=u(controller+224),ledge_query_count=ledge_queries))
            g.ok('z0,6c5a10,4')
    health=0x22d4000
    before=(g.read(health+44,4),g.read(health+60,1))
    damage=[]
    for can_die in (0,1):
        word(health+44,100); g.write(health+60,bytes([can_die]))
        execute(0x1a4940,other,10001)
        remaining=u(health+44)
        assert remaining==(0 if can_die else 1)
        damage.append(dict(before=100,can_die=can_die,damage=10001,after=remaining))
    g.write(health+44,before[0]);g.write(health+60,before[1])
    frames=[struct.unpack('>f',g.read(row+400,4))[0] for row in (0xf4e790,0xf4e940)]
    scale=struct.unpack('>f',g.read(u(0xe105f4)-32752,4))[0]
    assert frames==[150.,55.] and abs(scale-1/30)<1e-8
    g.write(0xecef50,restore)
    return dict(scope="Controlled single-guard roster, not a retail frame recording. Other chapters and arbitrary states untested.",
                impact_frames=frames,seconds_per_frame=scale,damage_controls=damage,
                bank_clip_counts=[len(x) for x in by_role],primary_layer_mask=0xc0,
                primary_radius=2.,primary_displacement_m=1.,secondary_floor_pat=1,rows=rows)
