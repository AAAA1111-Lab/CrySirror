#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Inventory all authored nodes/edges; node order is not the displayed chapter number.
Read an extracted BCAS20097 dc1/tasks.bin (read-only). No ROM data emitted."""
import argparse, collections, hashlib, json, pathlib, re, struct

def sid(s):
    v=0
    for c in s.encode():
        v ^= c<<24
        for _ in range(8): v=((v<<1)^(0x04c11db7 if v&0x80000000 else 0))&0xffffffff
    return v

def inventory(path):
    b=path.read_bytes(); u=lambda p:struct.unpack_from('>I',b,p)[0]
    def txt(at):
        p=u(at)
        return b[p:b.index(0,p)].decode() if p else ''
    def entries(obj):
        n,p=u(obj),u(obj+4)
        if n>4096: raise ValueError(f'invalid map length at {obj:x}')
        return [(u(p+i*8),u(p+i*8+4))for i in range(n)]
    root=u(0x10); sym={u(root+8+8*i):u(root+12+8*i)for i in range(u(root+4))}
    g=sym[sid('*task-graph*')];assert u(g-4)==sid('game-task-graph')
    def ordered(edges,names):
        names={**names,sid('%start'):'%start',sid('%end'):'%end'}
        e=[(names.get(a, f'#{a:08x}'),names.get(c, f'#{c:08x}'))for a,c in edges]; pending=collections.deque(['%start']);q=[];seen={'%start'}
        while pending:
            a=pending.popleft()
            for l,r in e:
                if l==a and r not in seen:
                    seen.add(r);pending.append(r)
                    if r!='%end':q.append(r)
        return q,e
    nn=entries(u(g)); ont,ee=ordered(entries(u(g+4)),{i:txt(p)for i,p in nn});nodes={}
    for k,n in nn:
        ns=entries(u(n+0x18));order,edges=ordered(entries(u(n+0x1c)),{i:txt(p)for i,p in ns});tasks={}
        for sk,s in ns:
            loc=u(s+0x28);mgr=u(s+0x40);kind=u(mgr+4)if mgr else 0
            label={sid('TaskManagerPlayMovie'):'movie',sid('TaskManagerMessageDialog'):'dialog',sid('TaskManagerMainMenu'):'menu',sid('none'):'none',0:'none'}.get(kind,f'{kind:08x}')
            tasks[txt(s)]={'id':f'{sk:08x}','title_key':txt(s+8),'level':txt(s+0x10),'continue':txt(loc)if loc else '', 'camera':txt(loc+0x50)if loc else '', 'start_lambda': f'{u(s+0x38):08x}' if u(s+0x38) else '', 'end_lambda': f'{u(s+0x3c):08x}' if u(s+0x3c) else '', 'script':f'{u(s+0x30):08x}' if u(s+0x30) else '', 'manager':label, 'manager_name':txt(mgr+0x10)if mgr and label in ('movie','dialog')else ''}
        nodes[txt(n)]={'id':f'{k:08x}','world':txt(n+8),'ss_module':txt(n+0x10),'entry':[r for l,r in edges if l=='%start'],'exit':[l for l,r in edges if r=='%end'],'bfs':order,'edges':edges,'tasks':tasks}
    return {'sha256':hashlib.sha256(b).hexdigest(),'node_order_bfs':ont,'node_edges':ee,'nodes':nodes}

def chapter_titles(graph, path):
    b=path.read_bytes(); n=struct.unpack_from('>I',b)[0]; pool=4+8*n
    rows=dict(struct.iter_unpack('>II',b[4:pool]))
    numbers=sorted({int(m[1]) for nd in graph['nodes'].values() for t in nd['tasks'].values()
                    if (m:=re.fullmatch('U2_TASK_TITLE_([0-9]+)',t['title_key']))})
    titles={}
    for i in numbers:
        k=f'U2_TASK_TITLE_{i}'; p=pool+rows[sid(k)]
        titles[k]=b[p:b.index(0,p)].decode()
    return titles

if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('tasks',type=pathlib.Path);ap.add_argument('out',type=pathlib.Path)
    ap.add_argument('--common',type=pathlib.Path,help='optional extracted text1 localization, English = 2.common')
    a=ap.parse_args(); graph=inventory(a.tasks)
    if a.common: graph['localized_chapters']=chapter_titles(graph,a.common)
    a.out.write_text(json.dumps(graph,indent=2)+'\n')
