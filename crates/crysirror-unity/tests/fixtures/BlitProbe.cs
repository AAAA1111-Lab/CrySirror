// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

public static class BlitProbe {
    static Texture2D Source(bool blue) {
        var t = new Texture2D(2, 1, TextureFormat.RGBA32, false, true);
        t.SetPixel(0, 0, blue ? Color.blue : Color.red);
        t.SetPixel(1, 0, Color.blue);
        t.Apply(false, false);
        t.wrapMode = TextureWrapMode.Clamp;
        return t;
    }

    static void CheckDescriptor() {
        var desc = new RenderTextureDescriptor(4, 2, RenderTextureFormat.ARGB32, 0);
        desc.useMipMap = true;
        desc.autoGenerateMips = false;
        desc.sRGB = true;
        var lease = RenderTexture.GetTemporary(desc);
        if (lease.width != 4 || lease.height != 2 || !lease.useMipMap || lease.autoGenerateMips)
            throw new System.Exception("temporary descriptor");
        var second = RenderTexture.GetTemporary(desc);
        if (lease == second) throw new System.Exception("overlapping temporary targets");
        RenderTexture.ReleaseTemporary(lease);
        RenderTexture.ReleaseTemporary(second);
        var target = new RenderTexture(desc);
        if (!target.useMipMap || target.autoGenerateMips || !target.sRGB ||
            target.width != 4 || target.height != 2)
            throw new System.Exception("descriptor flags");
        target.autoGenerateMips = true;
        var copy = target.descriptor;
        if (!copy.autoGenerateMips || !copy.sRGB || !copy.useMipMap)
            throw new System.Exception("descriptor readback");
        target.SetGlobalShaderProperty("_ProbeTarget");
        if (Shader.GetGlobalTexture("_ProbeTarget") != target)
            throw new System.Exception("shader binding");
        Shader.SetGlobalTexture("_ProbeTarget",null);
    }

    static void CheckCoordinates() {
        var levels = new Texture2D(4,4,TextureFormat.RGBA32,true,true);
        levels.SetPixels(new Color[]{Color.red, Color.green, Color.blue, Color.white}, 1);
        levels.Apply(false,false);
        var dst = new Texture2D(2,2,TextureFormat.RGBA32,false,true);
        Graphics.CopyTexture(levels,0,1,dst,0,0);
        var p = dst.GetPixels32(0);
        if (p[0].r != 255 || p[1].g != 255 || p[2].b != 255 || p[3].r != 255)
            throw new System.Exception("nonzero source mip");
        Graphics.CopyTexture(levels,0,1,0,1,1,1,dst,0,0,1,0);
        p = dst.GetPixels32(0);
        if (p[0].r != 255 || p[1].b != 255 || p[1].g != 0 ||
            p[2].b != 255 || p[3].g != 255)
            throw new System.Exception("bottom-left region coordinates");
    }

    public static RenderTexture Run(int test) {
        if (test == 0) { CheckCoordinates(); CheckDescriptor(); }
        if (test >= 10 && test <= 12) {
            var gray = new Texture2D(1,1,TextureFormat.RGBA32,false,test == 12);
            gray.SetPixel(0,0,new Color(0.5f,0.5f,0.5f,0.5f));
            gray.Apply(false,false);
            var output = new RenderTexture(1,1,0,RenderTextureFormat.ARGB32,
                test == 10 ? RenderTextureReadWrite.Linear : RenderTextureReadWrite.sRGB);
            if (output.sRGB != (test != 10)) throw new System.Exception("RT transfer");
            Graphics.Blit(gray,output);
            return output;
        }
        if (test >= 13) {
            var chain = new Texture2D(4,1,TextureFormat.RGBA32,true,true);
            chain.SetPixels(new Color[]{Color.red,Color.red,Color.red,Color.red},0);
            chain.SetPixels(new Color[]{Color.blue,Color.blue},1);
            chain.SetPixels(new Color[]{Color.green},2);
            chain.Apply(false,false);
            chain.filterMode = test == 14 ? FilterMode.Trilinear : FilterMode.Bilinear;
            chain.mipMapBias = test == 14 ? 0.5f : 0;
            var output = new RenderTexture(test == 15 ? 1 : 2,1,0);
            Graphics.Blit(chain,output);
            return output;
        }
        var src = Source(false);
        src.filterMode = test == 0 ? FilterMode.Point : FilterMode.Bilinear;
        var rt = new RenderTexture(4, 1, 0);
        if (test >= 3) {
            rt.useMipMap = true;
            rt.autoGenerateMips = test == 4;
            if (!rt.useMipMap || rt.autoGenerateMips != (test == 4))
                throw new System.Exception("mip flags");
        }
        if (!rt.Create()) throw new System.Exception("create");
        if (test == 2) Graphics.Blit(src, rt, new Vector2(-1,1), new Vector2(1,0));
        else Graphics.Blit(src, rt);
        if (test < 3) return rt;
        if (test != 4) rt.GenerateMips();
        Graphics.Blit(Source(true), rt);
        if (test == 5) rt.GenerateMips();
        if (test == 6) Graphics.CopyTexture(src,0,0,rt,0,1);
        if (test == 7) Graphics.CopyTexture(src,0,0,0,0,1,1,rt,0,1,1,0);
        if (test >= 8) {
            var target = new RenderTexture(4,1,0);
            target.useMipMap = true;
            target.autoGenerateMips = false;
            target.Create();
            if (test == 8) Graphics.CopyTexture(rt, target);
            else Graphics.CopyTexture(rt,0,target,0);
            if (RenderTexture.active != rt) throw new System.Exception("changed binding");
            return target;
        }
        return rt;
    }
}
