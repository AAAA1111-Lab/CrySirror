#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""BCAS20097 state 10: authored button, save worker return and menu receipt. No PS3 I/O."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import struct

from audit_nd_campaign_tasks import sid
from replay_nd_menu_text import MENU_HASH, CATALOGS
from replay_nd_message_button import run

DIFFICULTIES = [
    ("BUTTON_NEWGAME_ULTRAEASY", 0x2DB4, 0),
    ("BUTTON_NEWGAME_EASY", 0x2DFC, 1),
    ("BUTTON_NEWGAME_NORMAL", 0x2E44, 2),
    ("BUTTON_NEWGAME_HARD", 0x2E8C, 3),
    ("BUTTON_NEWGAME_ULTRAHARD", 0x2ED4, 4),
]
YES_NO_BONUS = (0x0260A263, 0x8E2858B6, 0x075BC82D, 0xF34D3C5C)
YES_NO_WITHOUT_NEW = (0x0260A263, 0x8E4C50DE, 0x075BC82D, 0x27A8CE71)
YES_NO_WITHOUT_CHAPTER = (0x0260A263, 0xEBAF3F3C, 0x075BC82D, 0x27A8CE71)
PROMPT_NEW, PROMPT_CHAPTER = 0x66BCB9CE, 0x66DAC6C4


def fixture(menu, catalog_dir):
    def w(at):
        return struct.unpack_from(">I", menu, at)[0]
    assert sha256(menu).hexdigest() == MENU_HASH
    for button, at, _ in [("BUTTON_NEWGAME", 0x2770, 0), ("BUTTON_NEWGAME", 0x2C44, 0),
                          *DIFFICULTIES, ("BUTTON_CHAPTER_START", 0x3044, 0)]:
        assert menu[w(at):].split(b"\0", 1)[0] == button.encode()
        assert w(at+4) == sid(button)
    assert tuple(w(at) for at in range(0x2F40, 0x2F50, 4)) == YES_NO_BONUS
    assert w(0x2F38) == 0x75050F66
    result = {}
    for locale, identity in CATALOGS.items():
        catalog = (catalog_dir / f"{locale}.common").read_bytes()
        assert sha256(catalog).hexdigest() == identity
        pool = 4 + 8*struct.unpack_from(">I", catalog, 0)[0]
        ids = dict(struct.iter_unpack(">II", catalog[4:pool]))
        result[locale] = {}
        for key in (0x75050F66, 0x0260A263, 0x075BC82D, PROMPT_NEW, PROMPT_CHAPTER):
            entry = catalog[pool+ids[key]:].split(b"\0", 1)[0]
            assert entry and entry.decode()
            result[locale][f"{key:08x}"] = sha256(entry).hexdigest()
    return result


def probe(g, u, go):
    toc = u(0xE10444)
    global_config = u(toc - 32756)
    save = u(toc - 32472)
    assert save == 0x1024CA0
    menu, page, dialog, provider, vt, worker, scratch = (0x2400000, 0x2410000, 0x2420000, 0x2430000,
                                                          0x2440000, 0x2450000, 0x2460000)
    lane = save+200
    ext = u(0xE10A44)
    assert u(ext-32708) == save
    def p(a,v):
        g.word(a, v&0xFFFFFFFF)
    def patch_return(pc,value):
        p(pc, 0x3C600000 | ((value>>16)&0xFFFF))
        p(pc+4, 0x60630000 | (value&0xFFFF))
        p(pc+8, 0x4E800020)
    def r(n):
        return int(g.cmd(f"p{n:x}"),16)&0xFFFFFFFF
    def branch(pc,*args,stop=None):
        for k in ([stop] if stop else []):
            g.ok(f"Z0,{k:x},4")
        try:
            go(pc,*args,**({"stop_at":stop} if stop else {}))
        finally:
            for k in ([stop] if stop else []):
                g.ok(f"z0,{k:x},4")
    def clear():
        g.write(menu, bytes(0xC00))
        g.write(dialog, bytes(0x4C))
        p(menu+1096,page)
        p(menu+2532,dialog)
        p(menu+2540,provider)
        p(menu+1512,-1)
        p(menu+1460,10)
    new_button = sid("BUTTON_NEWGAME")
    menus = []
    # Only bonus availability is controlled; the original button interprets it.
    for bonus_available in (False,True):
        clear()
        patch_return(0x1785B8,int(bonus_available))
        patch_return(0xC80D8,0)
        p(menu+1512,7)
        g.write(menu+1516,b"\x01")
        branch(0x435B84,menu,new_button,0,stop=0x4387D0)
        target = 0x80B87D15 if bonus_available else 0x85BFFFF6
        assert (r(4),u(menu+1512),g.read(menu+1516,1)[0]) == (target,0xFFFFFFFF,0)
        menus.append([bonus_available,hex(target)])
    for optional_keep, callback in ((True,YES_NO_BONUS[1]), (False,YES_NO_BONUS[3])):
        branch(0x435B84,menu,callback,0,stop=0x4387D0)
        assert r(4)==0x85BFFFF6 and bool(g.read(menu+1516,1)[0])==optional_keep
    decisions = []
    for button, at, difficulty in DIFFICULTIES:
        for keep in (False,True):
            clear()
            g.write(menu+1516,bytes([keep]))
            p(global_config+7652,0x11223344)
            branch(0x435B84,menu,sid(button),0,stop=0x438680)
            assert (r(4),u(global_config+7652))==(10,difficulty)
            branch(0x436E28,menu,0,stop=0x8C9EDC)
            assert [r(i) for i in range(3,9)]==[save,1,12,0,2 if keep else 1,0xFFFFFFFF]
            decisions.append([hex(at),button,difficulty,2 if keep else 1])
    # Actual authored Chapter Start uses a chapter menu index, not a
    # preselected platform save slot. Mock only the provider's index/min/max.
    clear()
    p(provider,vt)
    for i,(offset,value) in enumerate([(0,7),(0x14,0),(0x18,10)]):
        desc=scratch+i*0x20
        p(vt+offset,desc);p(desc,desc+8);p(desc+4,0xE17D38)
        patch_return(desc+8,value)
    p(global_config+7648,3)
    branch(0x435B84,menu,sid("BUTTON_CHAPTER_START"),0,stop=0x438680)
    assert (r(4),u(global_config+7652),u(menu+1512)) == (10,3,7)
    branch(0x436E28,menu,0,stop=0x8C9EDC)
    assert [r(i) for i in range(3,9)] == [save,1,12,0,3,7]

    # Queue admission is distinct from a worker reporting failure. Keep
    # the real original queue, only suppress its logger and stop before
    # the serializer. The native mode setting is not a host requirement.
    p(0x9239A0,0x4E800020);p(0x923FBC,0x4E800020)
    for option,seed in [(1,-1),(2,-1),(3,7)]:
        g.write(save,bytes(0x194)); p(global_config+7584,0)
        branch(0x8C9EDC,save,1,12,0,option,seed&0xFFFFFFFF)
        assert r(3)==1
        assert tuple(u(lane+i) for i in (52,76,80,84,88,92)) == (1,0,1,12,option,seed&0xFFFFFFFF)
        branch(0x8CA414,lane,stop=0x3F8808)
        assert tuple(u(lane+i) for i in (60,64)) == (1,12)
    clear()
    p(global_config+7584,0x2FA9F156)
    branch(0x436E28,menu,0,stop=0x438680)
    assert r(4)==12
    p(global_config+7584,0)

    # Original worker goes to its list-save OS import for selector 12.
    # Isolate the import's returned result and selected index (the OS
    # and file callbacks are not executed). All native worker result shaping,
    # lane retirement, slot publication, and menu receipt routing are real.
    p(0xAE329C,0xF8410028);p(0xAE32A0,0x4E800020) # worker thread exit only
    p(0x8CB32C,0x4E800020);p(0x8CB3D0,0x4E800020);p(0xAC6504,0x4E800020) # diagnostics
    p(0x9239A0,0x4E800020);p(0x923FBC,0x4E800020)
    g.write(worker,bytes(0x1400))
    p(worker,1);p(worker+4,1);p(worker+12,12)
    branch(0x8CC660,worker,0,0,0,stop=0xAE0E3C)
    assert r(10)==worker
    assert tuple(u(r(i)) for i in (6,7,8)) == (0x8CDD90,0x8CD648,0x8CE500)
    # The real list callback presents a new-game candidate when the list
    # is empty. It does not publish destination 0 simply on enumeration.
    # Metadata structures below are synthetic platform arguments only.
    response, empty_list, view = scratch+0x200, scratch+0x400, scratch+0x800
    g.write(response,bytes(0x20)); g.write(empty_list,bytes(0x20)); g.write(view,bytes(0x20))
    p(response+16,worker);p(save+384,-1)
    p(0xAC6504,0x4E800020) # supplied display-name formatting crosses PS3 libc
    branch(0x8CDD90,response,empty_list,view)
    assert u(view+16)==worker+4460 and u(response)==0 and u(save+384)==0xFFFFFFFF
    # EBOOT's import label is passed to the native status translator.
    worker_toc=u(0xE10A48)
    assert g.read(u(worker_toc-32464),20).startswith(b"cellSaveDataListSave")
    def os_return(result,slot):
        # r10 carries this particular list-save callback userdata. Leave
        # buffer/writer/IDs alone except the OS branch inputs under test.
        # stw slot,+12(r10); return OS result (PPC32).
        p(0xAE0E3C,0xF8410028)
        p(0xAE0E40,0x39600000|(slot&0xFFFF))
        p(0xAE0E44,0x916A000C)
        patch_return(0xAE0E48,result)
    polls = []
    for chapter in (-1,7):
        clear()
        p(menu+1512,chapter)
        for status,published,reg4 in ((1,2,1),(2,2,1)):
            p(lane+52,status);p(lane+68,published)
            branch(0x436E28,menu,1,stop=0x436EA4)
            assert r(3)==reg4 and u(menu+1460)==10
        for os_result,slot,expected in [(0,4,2),(1,-1,3),(0,-1,4),(0x8002B401,-1,4)]:
            g.write(worker,bytes(0x1400))
            p(worker,1);p(worker+4,1);p(worker+12,12)
            os_return(os_result,slot)
            branch(0x8CC660,worker,0,0,0)
            assert u(worker+4)==expected, (os_result,slot,u(worker+4))
            branch(0x8CBF70,worker)
            assert r(3)==(slot if expected==2 else 0xFFFFFFFF)
            # Real 8CA92C reads owned worker state and publishes slot only on
            # success. Stop at the unrelated data buffer copy AFTER publication.
            p(lane+52,2);p(lane+12,worker);p(lane+16,scratch)
            p(lane+60,1);p(lane+8,2);p(lane+56,0);p(lane+96,0)
            p(save+384,-1)
            branch(0x8CA92C,lane,save,stop=0x8CBF8C if expected==2 else None)
            assert (u(lane+52),u(lane+68),u(save+384))==(0,expected,slot if expected==2 else 0xFFFFFFFF)
            if expected==2:
                branch(0x436E28,menu,1,stop=0x8C89A8)
                assert r(3)==save+376
                # No profile payload restore or story start. Observe the next
                # actual state transition even if this controlled call returns 0.
                patch_return(0x8C89A8,0)
                branch(0x436E28,menu,1,stop=0x438680)
                assert r(4)==6
            else:
                branch(0x436E28,menu,1,stop=0x4387D0)
                assert (r(4),u(dialog+4))==(0x960D2B9D,PROMPT_NEW if chapter<0 else PROMPT_CHAPTER)
                answers=tuple(u(dialog+i) for i in (48,52,56,60))
                assert answers==(YES_NO_WITHOUT_NEW if chapter<0 else YES_NO_WITHOUT_CHAPTER)
            polls.append([chapter,hex(os_result),expected,u(save+384)])
    for chapter,affirmative,option in [(-1,YES_NO_WITHOUT_NEW[1],1),(7,YES_NO_WITHOUT_CHAPTER[1],3)]:
        clear()
        p(menu+1512,chapter); p(save+384,4)
        branch(0x435B84,menu,affirmative,0,stop=0x8C6F68)
        assert (r(4),r(5),u(save+384))==(option,chapter&0xFFFFFFFF,0xFFFFFFFF)
        patch_return(0x8C6F68,1)
        branch(0x435B84,menu,affirmative,0,stop=0x438680)
        assert r(4)==6 and u(save+384)==0xFFFFFFFF
        branch(0x435B84,menu,YES_NO_WITHOUT_NEW[3],0,stop=0x4311A0)
        assert u(menu+1460)==10
    return {"new_game_entry":menus,"difficulty_before_selector":decisions,
            "chapter_seed_not_destination":[7,3,12],"worker_results":polls,
            "busy_remains_state10":True,"empty_list_offers_creation_without_publishing":True,"yes_only_starts_without_destination":True}


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("elf",type=Path)
    p.add_argument("menu",type=Path)
    p.add_argument("catalogs",type=Path)
    p.add_argument("--qemu",default=shutil.which("qemu-system-ppc64"))
    args=p.parse_args()
    catalogs=fixture(args.menu.read_bytes(),args.catalogs)
    print(json.dumps({"installed_catalog_keys":catalogs,**run(args.elf,args.qemu,probe)},indent=2))
