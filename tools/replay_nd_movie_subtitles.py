#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Isolated BCAS20097 PPU caption controls and frame selection. Not a full movie/PS3 run."""
import argparse, json, shutil, struct
from pathlib import Path

from audit_nd_campaign_tasks import sid
from replay_nd_message_button import run

def samples(g, u, execute):
    toc = u(0xe0fed8)
    slot = u(toc - 32520)
    pad = u(toc - 32424)
    assert (slot, pad) == (0xebc3f0, 0xe60200)
    movie, pointer, cues, player = 0x2200000, 0x2200400, 0x2200800, 0x2201000
    g.word(pointer, movie)
    g.word(movie + 8, cues)
    g.write(0x2020000 + 592, struct.pack('>Q', pointer))
    def jump(src, dst):
        g.word(src, 0x48000000 | ((dst - src) & 0x03fffffc))
    # Keep the movie's input, toggle and selection code. Bypass only the
    # notification and voice work after the new value is stored; stop before
    # unrelated camera and ducking events. The second stop is at the draw
    # gate before 171688 begins building the text formatting object.
    jump(0xdb714, 0xdb028)
    jump(0xdb0ec, 0x2000100)
    g.ok("Z0,1717e8,4")
    renderer = u(0xe0ffa4)
    times = u(renderer - 32768)
    g.word(times + 124, 1000)
    g.word(times + 132, 0x3f800000)
    g.write(u(renderer - 32764) + 125, b'\0')
    g.write(u(renderer - 32760) + 53, b'\0')
    g.word(slot + 12, 1)
    execute(0x171a68)
    assert u(slot + 12) == 0
    a, b = sid('SUB_INTRO_CLIFFHANGER_01'), 0xabc10002
    forced = [0x3b001698, 0x0e27d595, 0x0ae6c822, 0xfa36f9f1]
    rows = [(a,739,810), (b,760,775)] + [(v,20*i,20*i + 10) for i,v in enumerate(forced)]
    g.word(movie + 4, len(rows))
    g.write(cues, b''.join(struct.pack('>Ihh', *r) for r in rows))
    results = []
    for t in (738,739,759,760,774,775,809,810,0,9,10,20,40,60,70):
        for enabled, flags, pressed in ((1,0,0),(0,0,0),(0,2,0),(0,0,64),(1,0,64),(0,4,64),(0,0,32)):
            g.word(slot, 0)
            g.word(slot + 4, 0)
            g.word(slot + 8, 0)
            g.word(slot + 12, enabled)
            g.word(player, flags)
            g.word(pad + 2068, pressed)
            for reg, value in ((25,t+1), (30,toc), (31,player)):
                g.ok(f'P{reg:x}={value:016x}')
            execute(0xdb004)
            on = u(slot + 12)
            assert on == (enabled ^ (pressed == 64 and not flags & 4))
            selected, flag = u(slot), g.read(slot + 8,1)[0]
            expect = 0
            for ident, start, end in rows:
                if start <= t < end and (ident in forced or on or flags & 2):
                    expect = ident
            assert selected == expect and flag == (expect in forced)
            drawn = bool(selected and (on or flag))
            execute(0x171688, slot, stop_at=(0x1717e8 if drawn else 0x2000100))
            results.append(dict(frame=t, enabled=enabled, flags=flags, pressed=pressed,
                                on=on, selected=f'{selected:08x}', forced=flag, draw_gate=drawn))
    return results

if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('elf', type=Path)
    ap.add_argument('--qemu', default=shutil.which('qemu-system-ppc64'))
    args = ap.parse_args()
    print(json.dumps(run(args.elf, args.qemu, samples), indent=2))
