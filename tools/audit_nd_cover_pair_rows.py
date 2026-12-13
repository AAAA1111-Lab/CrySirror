#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 Cover Square category 3 registration and both role asset gates.
Original PPC initializers/check; an isolated animation bank index populated
from the supplied original packages. No geometry or final selection implied.
"""
import argparse,json,shutil,struct
from pathlib import Path
from audit_nd_campaign_tasks import sid
from audit_nd_particle_post import PAK
from replay_nd_message_button import run
from replay_nd_cover_feature_roster import fixture as retail_cover_roster
RIGS=((0x27e57f43,0xef94465d),(0x2628a5dc,0x6077142a))
def banks(files):
    bound=[{},{}]
    for path in files:
        p=PAK(path)
        for i in range(p.u32(16)):
            page=p.u32(44+i*12)
            for j in range(p.u32(page+12)):
                at=page+p.u32(page+24+16*j)
                if p.text(page+p.u32(at+12))!='ANIM': continue
                name=p.text(page+p.u32(at+4));entry=at+32
                rig=(p.u32(entry+20),p.u32(p.u32(entry+8)+4))
                if rig in RIGS:bound[RIGS.index(rig)][sid(name)]=(name,path.name)
    return bound
def witness(bound):
    def process(g,u,execute):
        for pc in (0x5d02e0,0x5fc04c):execute(pc,1,65535)
        manager=0xf42610;count=int.from_bytes(g.read(manager+0x3400+3*8,8),'big')
        assert count==8
        player,foe=0x2120000,0x2130000
        cell=0x2160000
        g.word(0xf40424,cell);g.word(0xf40428,7);g.word(cell,player);g.word(player+56,7)
        g.write(foe+40,struct.pack('>Q',1<<13))
        for i,(actor,rig,items) in enumerate(zip((player,foe),RIGS,bound)):
            actor_model=0x2140000+i*0x10000;g.word(actor+292,actor_model)
            bank,signature=rig;g.word(actor_model+172+84,bank);g.word(actor_model+172+88,signature)
            table=0x2320000+i*0x100000
            g.word(0xecef50+12*i,bank);g.word(0xecef50+12*i+4,table);n=2*len(items)+1;g.word(table+16,n);used=set()
            for j,key in enumerate(sorted(items)):
                bucket=key%n
                while bucket in used:bucket=(bucket+1)%n
                used.add(bucket);a=table+0x14000+4*j;b=table+0x20000+0x60*j;c=table+0x80000+0x10*j
                g.word(table+20+8*bucket,key);g.word(table+24+8*bucket,a);g.word(a,b)
                g.word(b+52,bank);g.word(b+40,c);g.word(c+4,signature)
        g.word(0xed0750,2);rows=[]
        for i in range(count):
            r=u(manager+(3*256+i)*4);v=u(r)
            hero=g.read(u(r+188),100).split(b'\0',1)[0].decode('ascii');npc_key=u(r+196)
            # 5D7960 resolves the hero's name and the NPC's *prehashed* role
            # name. Membership alone is not the result; execute the predicate.
            matches=[]
            for mode in ['both','wrong-hero-rig','wrong-target-rig']:
                for name,(bank,signature),j in zip(('hero','target'),RIGS,(0,1)):
                    g.word(0x2140000+j*0x10000+172+88,0 if mode=='wrong-'+name+'-rig' else signature)
                execute(0x5d7960,r,player,foe);matches.append(int(g.cmd('p3'),16)!=0)
            g.word(0x2150000+172+88,RIGS[1][1])
            assert matches==[sid(hero) in bound[0] and npc_key in bound[1],False,False],(hero,npc_key,matches,bound[1].get(npc_key))
            rows.append(dict(row=hex(r),predicate=hex(u(u(v+40))),hero=hero,hero_bank=bound[0].get(sid(hero)),target=bound[1].get(npc_key),target_key=hex(npc_key),asset_gate=matches[0],wrong_hero=matches[1],wrong_target=matches[2]))
        # These native manager queries are independent of the synthetic role
        # bank above. Run after those tests since the cover roster owns heap
        # slots in the same PPC address range. Do not reuse its synthetic
        # collision-result flags as a live retail response.
        mgr=0x23d0000;vt=0xd73348
        registry=retail_cover_roster(g,u,execute)
        def call_slot(slot):
            execute(u(u(vt+slot)),mgr);return int(g.cmd('p3'),16)&0xffffffff
        sides={}
        for i,expected in ((2,0),(3,1),(30,3),(31,2),(32,3),(33,2),(34,3),(35,2)):
            current=u(mgr+184+4*i);g.word(mgr+440,current)
            side=call_slot(0x38);assert side==expected
            match=[]
            for valid,remembered in ((False,side),(True,(side+1)%4),(True,side)):
                g.write(mgr+1277,bytes([valid]));g.word(mgr+1284,remembered)
                match.append(call_slot(0xf8))
            assert match==[0,0,1]
            sides[registry['rows'][i]['name']]={'side':side,'no_result_wrong_side_matching_side':match}
        return dict(branch='57F9D8: actor in Cover → D764D8+48 → 5DC7A8 tries category 3 first',count=count,
                    role_only=rows,original_side=sides,
                    restriction='60807C requires side 0/1; 603A30 requires 2/3. Four of eight rows cannot match a confirmed EdgeLeft. Remaining four still need the geometric and role checks. F8 is a per-side collision result, not proof of success.')
    return process
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);p.add_argument('paks',nargs='+',type=Path);a=p.parse_args()
    print(json.dumps(run(a.elf,shutil.which('qemu-system-ppc64'),witness(banks(a.paks))),indent=2))
