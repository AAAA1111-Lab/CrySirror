#!/usr/bin/env python3
"""BCAS20097: probe the original startup dagger quad submission, not an in-game loading timer.
Supply a 1 kHz test clock / normal HD aspect. Stub the earlier black-board RSX draw only.
The original float modulo, frame, fade, rectangle and UV calculations run unmodified.
"""
import argparse,json,shutil,struct
from pathlib import Path
from replay_nd_message_button import run

def sample(g,u,go):
    t=u(0xe0fdac); flags=u(t-0x791c); scale=u(t-0x7b84); texture=u(t-0x7a00)
    g.write(u(t-0x7ec8),struct.pack('>d',.001)); g.write(scale+12,struct.pack('>f',1.0))
    reg=lambda n,x:g.ok(f'P{n:x}={x:016x}')
    def branch(src,dst):return 0x48000000|((dst-src)&0x03fffffc)
    scratch=0x2000220; output=0x2000280; entry=0x2000200
    g.word(0x7301a0,0x4e800020) # first black-board emit returns; second intercepted before call
    g.word(0x27e54,branch(0x27e54,scratch))
    for f in range(1,6):g.word(scratch+4*(f-1),0xd0000000|(f<<21)|(16<<16)|((f-1)*4)) # stfs fN,offset(r16)
    g.word(scratch+20,branch(scratch+20,0x2000100))
    # Reproduce the two initialized FPRs from the function's prologue, then run just after mftb.
    g.word(entry,0xc0000000|(29<<21)|(30<<16)|(-0x78b0&65535));g.word(entry+4,0xc0000000|(28<<21)|(30<<16)|(-0x78a8&65535));g.word(entry+8,branch(entry+8,0x27d34))
    result=[]
    for ms,finished in [(250,None),(575,None),(1000,None),(2720,None),(2720,2100),(4100,2100),(999,None)]:
        # 28170 may mark the thread for exit below .001; the final black submission still occurs.
        g.write(flags,bytes([int(finished is not None)]))
        for n,x in [(16,output),(20,1000+(finished or 0)),(21,scale),(22,0),(23,texture),(24,1000),(25,0),(27,1000+ms),(30,t)]:reg(n,x)
        go(entry)
        rect=[int(g.cmd(f'p{n:x}'),16) for n in range(4,8)]
        uv=list(struct.unpack('>5f',g.read(output,20)))
        fr=round(uv[0]*32);alpha=uv[4];assert rect==[1030,520,128,128] and uv[1:4]==[0.,1/32,1.]
        assert fr==int((ms%1000)*32/1000), (ms,fr)
        assert abs(alpha-(min(ms/2000,1) if finished is None else max(0.,1-(ms-finished)/2000)))<1e-5
        result.append(dict(ms=ms,init_ready_ms=finished,quad=rect,frame=fr,uv_origin_size=uv[:4],rgb_multiplier=alpha))
    return result

if __name__=='__main__':
    a=argparse.ArgumentParser();a.add_argument('elf',type=Path);args=a.parse_args()
    print(json.dumps(run(args.elf,shutil.which('qemu-system-ppc64'),sample),indent=1))
