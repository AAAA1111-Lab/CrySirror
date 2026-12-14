// SPDX-License-Identifier: MPL-2.0
// Isolated IceAnimation CmdBlendJoints (the user supplies the SPU job).
// Input: pairs of 111 local S/Q/T vectors padded to 112, followed by a
// 128-bit active joint mask. Each lane is a native-endian 32-bit word;
// the caller packs each logical SPU lane separately.
#define ND_START 0xa60
#define ND_END 0x3dc8
#define ND_TILE_MAIN
#include "nd_spu_brightpass_fixture.cpp"

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    init();
    FILE *job = fopen(argv[1], "rb");
    if (!job) return 2;
    unsigned char tmp[4];
    for (U pos=0x4000; pos<0xea70; pos+=4) {
        if (fread(tmp,1,4,job)!=4) return 2;
        mem(pos).w[(pos&15)>>2]=U(tmp[0])<<24|U(tmp[1])<<16|U(tmp[2])<<8|tmp[3];
    }
    fclose(job);
    const U base=0x12000, left=base+16, right=base+8192;
    for (;;) {
        U params, weight;
        if (fread(&params,4,1,stdin)!=1) return feof(stdin)?0:3;
        if ((params & ~13u) != 0x6f00 || (params & 12u) == 12u) return 3;
        if (fread(&weight,4,1,stdin)!=1) return 3;
        for (U a: {left,right}) if (fread(&mem(a),1,0x1510,stdin)!=0x1510) return 4;
        // SPU 0xD46C..D4E8 consumed the 0x0622 header before indexing
        // the E850 table. Slot 4000 is temporary workspace, not a pose.
        r[0]=spl(0x4000+ND_STOP);
        r[1]=spl(0x3f000);
        r[3]={{(params<<16)|16,0x20000000|(weight>>16),(weight<<16)|0x4000,0}};
        r[4]=spl(base);
        run(0x3540);
        if (fwrite(&mem((params&1)?right:left),1,0x1510,stdout)!=0x1510) return 5;
        fflush(stdout);
    }
}
