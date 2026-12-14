#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Run BCAS20097's original shared bound-frame cover request writer in isolation.
Script callers 22B278/22B538 forward argv[1] as the frame, argv[2] as optional
contact. Does not simulate the NPC choosing or walking into a specific cover."""
import argparse,json,shutil,struct
from pathlib import Path
from replay_nd_message_button import run

def check(g,u,go):
    skill,actor,frame,contacts,controller=0x2300000,0x2310000,0x2320000,0x2330000,0x2340000
    # Skill already active; avoid calling the external wakeup dispatcher.
    g.word(skill+12,1);g.word(actor+5352,contacts);g.word(contacts+4,controller)
    rec=[]
    for xyz,threat in [((-99.38,6.06,52.96),0),((-96.95,9.56,68.75),0),((-99.38,6.06,52.96),0xcb820b4d)]:
        # Opaque 80-byte frame contents; test the actual copy, not a guessed
        # frame layout. Distinct header/translation/witness bytes in each row.
        payload=struct.pack('>4f',*xyz,1)+bytes((37*i+len(rec))%256 for i in range(64))
        g.write(frame,payload);g.write(skill+48,bytes(80));g.word(controller+296,0)
        go(0x299b24,skill,actor,frame,threat)
        assert g.read(skill+48,80)==payload
        mode,cmd,request,got=u(skill+140),u(skill+20),u(skill+32),u(controller+296)
        assert (mode,cmd,request,got)==((2 if threat else 5),4,5,threat)
        rec.append(dict(input=xyz,frame_bytes_copied=80,skill_mode=mode,command=cmd,request=request,contact=hex(got)))
    return dict(result=rec,scope='original request writer only; actual museum input, movement and cover selection require independent verification')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('elf',type=Path);args=p.parse_args()
    print(json.dumps(run(args.elf,shutil.which('qemu-system-ppc64'),check),indent=2))
