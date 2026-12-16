#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated original BCAS20097 saved-profile → Continue inline provider."""
from pathlib import Path
import argparse
import hashlib
import json
import shutil
import struct
import zlib

from audit_nd_campaign_tasks import sid
from replay_nd_menu_text import CATALOGS, MENU_HASH, u32
from replay_nd_message_button import run

TASK_SHA = "ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3"
PROFILE_KEY = 0xE498E69A
ROW = 0x2A4C
SOURCE = (
    ("opening", 0x7168, 0x7168),
    ("opening-train", 0x7038, 0x7168),
    ("museum", 0x6A48, 0x65D4),
    ("duplicate-train-later", 0x3F3C, 0x3F3C),
    ("previous-chapter", 0x37D0, 0xA984),
    ("no-predecessor-raw-miss", 0x3FD4, 0x3FD4),
)


def words(g, at, *xs):
    g.write(at, struct.pack(">" + "I" * len(xs), *xs))


def ptr_return(g, at, ptr):
    words(g, at, 0x3C600000 | (ptr >> 16), 0x60630000 | (ptr & 0xFFFF), 0x4E800020)


def entries(raw, at):
    n, p = u32(raw, at), u32(raw, at + 4)
    assert n < 4096 and p + 8 * n <= len(raw)
    return list(struct.iter_unpack(">II", raw[p:p + 8*n]))


def fixtures(g, u, go, raw, menu, catalogs):
    assert hashlib.sha256(raw).hexdigest() == TASK_SHA
    assert hashlib.sha256(menu).hexdigest() == MENU_HASH
    assert tuple(u32(menu,ROW+i) for i in (4,8,12,24,28,32)) == (sid("BUTTON_CONTINUE"),2,0,0,15,0)
    base, table, buckets, items, profile_io, profile_data, cat_buf = (
        0x2300000,0x2400000,0x2410000,0x2430000,0x2450000,0x2460000,0x2600000)
    def r(n):
        return int(g.cmd(f"p{n:x}"), 16) & 0xFFFFFFFF

    def string_bytes(blob, ptr):
        return blob[ptr:blob.index(0,ptr)]

    def c(at):
        return g.read(at, 128).split(b"\0",1)[0].decode()

    end, root = u32(raw,8), u32(raw,16)
    syms = {u32(raw,root+8+8*i):u32(raw,root+12+8*i) for i in range(u32(raw,root+4))}
    graph = syms[sid("*task-graph*")]
    assert u32(raw,graph-4)==sid("game-task-graph")
    blob = bytearray(raw[:end])
    for i in range(u32(raw,end)):
        at = u32(raw,end+4+4*i)
        assert 0 < u32(raw,at) < end
        struct.pack_into(">I",blob,at,base+u32(raw,at))
    owners, by_full = {}, {}
    for _, owner in entries(raw,u32(raw,graph)):
        for _, pos in entries(raw,u32(raw,owner+24)):
            assert pos not in owners
            owners[pos] = owner
            full = u32(raw,pos+24)
            assert full not in by_full
            by_full[full] = pos
            # 7E4518 writes this actual owner field as it registers each row.
            struct.pack_into(">I",blob,pos+68,base+owner)
    def write_blob():
        for i in range(0,len(blob),1024):
            g.write(base+i,blob[i:i+1024])
    write_blob()
    # Mounted task symbol transport only. Let both original traversals,
    # binary search and raw profile hash select their actual records.
    ptr_return(g,0x15AAEC,base+graph)
    tt, mt = u(0xE108E4), u(0xE1042C)
    ht = u(tt - 32500)
    nb = 1024
    words(g,ht,buckets,0,0,nb)
    heads = [0]*(nb+1)
    for j,(full,pos) in enumerate(by_full.items()):
        h=2166136261
        for byte in full.to_bytes(4,"big"):
            h=((h ^ byte)*16777619)&0xffffffff
        k=h%nb
        e=items+16*j
        words(g,e,heads[k],0,full,base+pos)
        heads[k]=e
    for i in range(0,len(heads),128):
        words(g,buckets+4*i,*heads[i:i+128])
    assert u(u(tt-32696))==0x7E414C and u(u(tt-32248))==0x7E3620
    assert g.read(u(mt-32668),6) == b"%s-%s\0"
    profile = u(mt - 32708)
    # Scratch thread-local area for actual PS3 libc vformat only.
    g.ok("Pd=0000000002700000")
    catalog = u(mt - 32740)
    empty = u(mt - 32768)
    provider = table
    vt = u(u(0xE10444)-32400)
    assert u(u(vt+16))==0x41FC38 and u(u(vt+28))==0x41FE48
    words(g,provider,vt,0,0)
    # Original malformed-record diagnostics are not the result under test.
    ptr_return(g,0x9239A0,0)
    ptr_return(g,0x923FBC,0)

    # A memory-backed profile-reader fixture, not a claim to import PS3
    # system saves. 8C6060 checks actual length/version and CRC, 8C6188
    # scans the raw key/value array, 8C66E0 reads the selected task value.
    def set_profile(slot, pairs, *, stored_version=0x42, crc_ok=True):
        reader=profile_io+0x2000*slot
        data=profile_data+0x10000*slot
        length=0x414+8*len(pairs)
        payload=bytearray(length)
        struct.pack_into(">III",payload,4,length,stored_version,len(pairs))
        for i,(key,value) in enumerate(pairs):
            struct.pack_into(">II",payload,0x414+8*i,key,value)
        struct.pack_into(">I",payload,0,zlib.crc32(payload[4:]) ^ (0 if crc_ok else 1))
        for i in range(0,length,1024):g.write(data+i,payload[i:i+1024])
        words(g,reader,0x42,0x2000,data,0,data+0x1f00)
        return reader

    def set_locale(lang, only_remove=None):
        data=catalogs[lang].read_bytes()
        assert hashlib.sha256(data).hexdigest()==CATALOGS[lang]
        n=u32(data,0)
        pool=data[4+8*n:]
        rows=list(struct.iter_unpack(">II",data[4:4+8*n]))
        by={key: string_bytes(pool,off).decode() for key,off in rows}
        if only_remove is not None:
            assert only_remove in by
            rows=[(key,off) for key,off in rows if key!=only_remove]
            del by[only_remove]
        start=4+8*len(rows)
        blob=struct.pack(">I",len(rows))+b"".join(struct.pack(">II",*row) for row in rows)+pool
        for i in range(0,len(blob),1024):g.write(cat_buf+i,blob[i:i+1024])
        for off,v in [(0,len(rows)),(4,cat_buf+4),(8,cat_buf+start),(56,0)]:g.word(catalog+off,v)
        g.write(catalog+36,b"\1")
        return by

    def target(pos):
        assert pos in owners
        return u32(raw,pos+24)
    def label(pos,by):
        key=u32(raw,pos+12)
        if key in by:
            return by[key]
        owner=string_bytes(raw,u32(raw,owners[pos]))
        task=string_bytes(raw,u32(raw,pos))
        return (owner+b"-"+task).decode()

    result=[]
    for lang in catalogs:
        by=set_locale(lang)
        for lab,pick,selected in SOURCE:
            reader=set_profile(0,[(0xACB01234, target(0x3F3C)),(PROFILE_KEY,target(pick))])
            g.word(profile,reader)
            go(0x8C6AF4,profile)
            assert r(3)==base+pick,(lang,lab,hex(r(3)))
            go(0x7E5FE0,base+pick,1)
            assert r(3)==(base+selected if lab!="no-predecessor-raw-miss" else 0), (lang,lab,hex(r(3)))
            go(0x41FC38,provider)
            assert c(r(3))==by[sid("MENU_PLAY" if pick==0x7168 else "MENU_CONTINUE")]
            go(0x41FE48,provider,0,1)
            got=c(r(3))
            exp=label(selected,by)
            assert got==exp,(lang,lab,repr(got),repr(exp),hex(r(3)))
            assert u(reader+16)==profile_data+0x1f00  # cursor remains unchanged
            result.append([lang,lab,hex(pick),hex(selected),hex(u32(raw,selected+12)),
                           "raw" if u32(raw,selected+12) in by else "%s-%s"])

        old=set_profile(0,[(PROFILE_KEY,target(0x6A48))])
        replacements=[
            ("real-profile-switch",set_profile(1,[(PROFILE_KEY,target(0x3F3C))]),0x3F3C),
            ("bad-full-id",set_profile(2,[(PROFILE_KEY,0xFFFFFFFF)]),0x7168),
            ("old-version",set_profile(3,[(PROFILE_KEY,target(0x6A48))],stored_version=0x41),0x7168),
            ("missing-save-key",set_profile(4,[(0xACB01234,target(0x6A48))]),0x7168),
            ("corrupted-save",set_profile(5,[(PROFILE_KEY,target(0x6A48))],crc_ok=False),0x7168),
        ]
        for control,new,pos in replacements:
            g.word(profile,old)
            go(0x8C6AF4,profile)
            assert r(3)==base+0x6A48
            g.word(profile,new)
            go(0x8C6AF4,profile)
            assert r(3)==base+pos,(control,hex(r(3)))
            go(0x41FE48,provider,0,1)
            assert c(r(3))==label(pos,by)
            result.append([lang,control,hex(pos)])

        # Positive stock Museum save with only its heading key removed in
        # this catalog control. Original falls back to the chosen 0x40
        # row's exact owner/name, not the target tower nor pool head.
        by=set_locale(lang,u32(raw,0x65D4+12))
        g.word(profile,old)
        go(0x41FE48,provider,0,1)
        assert c(r(3))==label(0x65D4,by)=="museum-museum-start"
        result.append([lang,"controlled-missing-museum-key","museum-museum-start"])

    # Compare the original selected predecessor for every installed
    # subnode. Only a checksum of ordered input/selected full IDs leaves
    # this probe, not game data or the graph itself.
    graph_hash = 0xCBF29CE484222325
    for full, origin in sorted(by_full.items()):
        go(0x7E5FE0,base+origin,1)
        selected = r(3)
        resolved_full = u(selected+24) if selected else full
        assert resolved_full in by_full
        for byte in struct.pack(">II",full,resolved_full):
            graph_hash = ((graph_hash ^ byte)*0x100000001B3) & 0xFFFFFFFFFFFFFFFF

    # A cycle/abandoned branch is a controlled graph negative, not an
    # edit to installed data. Original uses own observed preexisting row
    # after finding no eligible predecessor in a disconnected cycle.
    by=set_locale(2)
    m=owners[0x6A48]
    saved_arc=u(base+m+28)
    assert m==owners[0x65D4]
    edges=table+0x1000
    words(g,edges,2,edges+8,sid("museum-belltower"),sid("museum-tower"),
          sid("museum-tower"),sid("museum-belltower"))
    old_global=u(base+graph+4)
    words(g,edges+0x100,0,edges+0x108)
    g.word(base+m+28,edges)
    g.word(base+graph+4,edges+0x100)
    go(0x7E5FE0,base+0x6A48,1)
    assert r(3)==0
    go(0x41FE48,provider,0,1)
    assert c(r(3))==label(0x6A48,by)
    g.word(base+m+28,saved_arc)
    g.word(base+graph+4,old_global)
    result.append([2,"controlled-isolated-cycle",hex(0x6A48)])
    return {"scope":"original profile reader/hash, graph resolver and provider, no compositor",
            "actual_task_count":len(by_full),"original_graph_fnv64":f"{graph_hash:016x}",
            "checks":result}


if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path)
    p.add_argument("menu",type=Path)
    p.add_argument("tasks",type=Path)
    p.add_argument("catalog_directory",type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    a=p.parse_args()
    if not a.qemu:p.error("qemu-system-ppc64 required")
    catalogs={n:a.catalog_directory/f"{n}.common" for n in CATALOGS}
    print(json.dumps(run(a.elf,a.qemu,lambda g,u,e:fixtures(
        g,u,e,a.tasks.read_bytes(),a.menu.read_bytes(),catalogs)),indent=2))
