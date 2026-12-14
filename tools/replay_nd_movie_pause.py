#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 movie-menu and raw playback dispatch. No modal drawing or live console."""
import argparse
import json
import shutil
from pathlib import Path

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run


def samples(g, u, go):
    toc = u(0xe10444)
    movie, profile, pad = u(toc-32464), u(toc-32756), u(toc-32624)
    head = u(u(0xe108e4)-32752)
    lock = u(u(0xe108e0)-32768)
    players = u(u(0xe1045c)-32752)
    menu, link, obj, mgr, params = 0x2200000, 0x2210000, 0x2220000, 0x2230000, 0x2240000
    # A single, controllable active movie task and a synthetic screen owner.
    g.word(head,link)
    g.word(link,head)
    g.word(link+8,obj)
    g.word(obj+64,mgr)
    g.word(mgr+4,sid('TaskManagerPlayMovie'))
    g.word(mgr+12,params)
    g.word(lock,0)
    g.word(players,1)
    g.word(pad+132,0x3f800000)
    g.word(menu+1096,menu+10240)
    g.write(menu+1528,b'\1')
    g.write(movie+28,b'\1')
    # Stop *before* opening the real page or aborting a decoder.
    stops = {0x437c44:'pause',0x4383e8:'skip',0x436ea4:'ignore',
             0xdb370:'triangle-skip',0xdb7b8:'demo-cross-skip',0xdb3c0:'no-skip'}
    for off in stops:
        g.ok(f"Z0,{off:x},4")
    buttons = [0,0x10,0x20,0x40,0x1000]
    admitted, raw = [], []
    # All five installed task option words plus synthetic 2,3 for precedence.
    for flags in (0,0x20,0x40,0xa0,9,2,3):
        for retail in (0,1):
            for key in buttons:
                g.word(params+8,flags)
                g.word(pad+2068,key)
                g.write(profile+7580,bytes([retail]))
                gate = key == 0x1000 or (key == 0x10 and retail)
                expected = 0x436ea4 if flags&1 or not gate else 0x4383e8 if flags&2 else 0x437c44
                go(0x436e28,menu,1,stop_at=expected)
                admitted.append([flags,retail,key,stops[expected]])

    # D9D88 post-decode alternatives, with the *mapped* flags word.
    toc = u(0xe0fed8)
    assert pad == u(toc-32424) and profile == u(toc-32724)
    menu = u(toc-32352)
    for reg,val in ((27,profile),(30,toc),(31,movie)):
        g.ok(f'P{reg:x}={val:016x}')
    for flags in (0,1,5,16):
        for game in (0,0x2fa9f156):
            for active in (0,1):
                for retail in (0,1):
                    for key in buttons:
                        g.word(movie,flags)
                        g.word(pad+2068,key)
                        g.word(menu+1460,active)
                        g.write(profile+7580,bytes([retail]))
                        g.word(profile+7584,game)
                        expected = 0xdb3c0
                        if not flags&1:
                            if key == 0x10 and not retail:
                                expected = 0xdb370
                            if key == 0x20 and game == 0x2fa9f156 and not active:
                                expected = 0xdb7b8
                        go(0xdb33c,stop_at=expected)
                        raw.append([flags,game,active,retail,key,stops[expected]])

    # Resolve the actual type-3 row's option binding and label IDs (no text).
    row = 0x2260000
    go(0x430ac8,sid('subtitles-enabled'),row+56,row+60)
    slot = int(g.cmd("p3"),16)
    assert (slot,u(row+56),u(row+60)) == (0xebc3fc,sid("MENU_OFF"),sid("MENU_ON"))
    g.word(row+44,slot)
    for value in [0,1,0]:
        go(0x41a748,row,value)
        go(0x41a738,row)
        assert u(slot) == int(g.cmd("p3"),16) == value
    return {'menu':admitted,'playback':raw,'subtitle_toggle':hex(slot)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('elf',type=Path)
    parser.add_argument('--qemu',default=shutil.which('qemu-system-ppc64'))
    args = parser.parse_args()
    if not args.qemu:
        parser.error('qemu-system-ppc64 required')
    print(json.dumps(run(args.elf,args.qemu,samples),indent=2))
