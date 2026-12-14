#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Execute native 7E40B8 on actual Museum graph edges with controlled runtime
records. This tests the original eligibility callback, not a full PS3 session."""
import argparse,itertools,json,shutil
from pathlib import Path
from audit_nd_campaign_tasks import inventory,sid
from replay_nd_message_button import run

def verify(elf,tasks,qemu):
    node=inventory(tasks)['nodes']['museum']
    def fixture(g,u,execute):
        region,mapping,rows,graph,edges=0x2320000,0x2320100,0x2320200,0x2322000,0x2322100
        def store(p,*words):
            for i,x in enumerate(words):g.word(p+4*i,x)
        store(region+24,mapping,graph)
        results=[]
        for name in ('museum-courtyard-1-lower-balcony-ai','museum-courtyard-2-start'):
            parents=[a for a,b in node['edges'] if b==name]
            assert parents
            names=sorted([name,*parents],key=sid)
            idx=names.index(name)
            for i,n in enumerate(names):
                sub=0x2330000+256*i; rs=0x2340000+128*i
                store(rows+8*i,sid(n),sub);store(sub+4,sid(n));store(sub+28,rs);store(sub+68,region)
            store(mapping,len(names),rows);store(graph,len(parents),edges)
            for i,pr in enumerate(parents):store(edges+8*i,sid(pr),sid(name))
            tests=[]
            for status in (0,1,2,3):
                store(0x2340000+128*idx,status)
                for state in itertools.product((2,3),repeat=len(parents)):
                    for pr,v in zip(parents,state):store(0x2340000+128*names.index(pr),v)
                    execute(0x7e40b8,0x2330000+256*idx)
                    got=int(g.cmd('p3'),16)
                    assert got==int(status not in (2,3) and all(v==3 for v in state)),(name,status,state,got)
                    tests.append(dict(self=status,parents=state,retail=got))
            results.append(dict(actor=name,parents=parents,controls=tests))
        return dict(scope='original native eligibility with real edges and controlled predecessor statuses; no scheduler or PS3 world capture',results=results)
    return run(elf,qemu,fixture)
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);p.add_argument('tasks',type=Path);p.add_argument('--qemu',default=shutil.which('qemu-system-ppc64'));args=p.parse_args()
    if not args.qemu:p.error('qemu-system-ppc64 required')
    print(json.dumps(verify(**vars(args)),indent=2))
