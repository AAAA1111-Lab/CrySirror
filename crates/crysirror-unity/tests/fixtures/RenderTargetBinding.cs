// SPDX-License-Identifier: MPL-2.0
using UnityEngine;
public static class RenderTargetBinding
{
    public static int Run()
    {
        var source=new Texture2D(2,2,TextureFormat.RGBA32,false);
        source.SetPixels32(new[]{new Color32(16,0,0,255),new Color32(0,72,0,255),
                                 new Color32(0,0,128,255),new Color32(220,1,2,255)});
        source.Apply(false,false);
        var target=new RenderTexture(2,2,0);
        if(target.width!=2 || target.height!=2 || target.IsCreated()) return 1;
        RenderTexture.active=target;
        if(RenderTexture.active!=target || !target.IsCreated())return 2;
        RenderTexture.active=null;
        target.Release();
        if(target.IsCreated())return 3;
        Graphics.Blit(source,target);
        if(!target.IsCreated() || RenderTexture.active!=target)return 4;
        var copy=new Texture2D(2,2,TextureFormat.RGBA32,false);
        copy.ReadPixels(new Rect(0,0,2,2),0,0,false);
        copy.Apply(false,false);
        var colors=copy.GetPixels32(0);
        if(colors[0].r!=16 || colors[1].g!=72 || colors[2].b!=128 || colors[3].r!=220)return 5;
        RenderTexture.active=null;
        target.Release();
        target.width=3; target.height=5;
        if(target.IsCreated() || target.width!=3 || target.height!=5) return 6;
        if(!target.Create() || !target.IsCreated())return 7;
        RenderTexture.active=target;
        var resized = new Texture2D(3,5,TextureFormat.RGBA32,false);
        // Check the original exact corner with explicit point sampling.
        source.filterMode=FilterMode.Point;
        Graphics.Blit(source,target);
        resized.ReadPixels(new Rect(0,0,3,5),0,0,false);
        resized.Apply(false,false);
        var pixels=resized.GetPixels32(0);
        if(pixels.Length!=15 || pixels[14].r!=220)return 8;
        // At (5/6,9/10) bilinear repeat mixes the other three corners.
        // Red = 220*(5/6)*0.7 + 16*(1/6)*0.3, rounded to UNorm8.
        source.filterMode=FilterMode.Bilinear;
        source.wrapMode=TextureWrapMode.Repeat;
        Graphics.Blit(source,target);
        resized.ReadPixels(new Rect(0,0,3,5),0,0,false);
        resized.Apply(false,false);
        pixels=resized.GetPixels32(0);
        RenderTexture.active=null;
        target.Release();
        return pixels.Length==15 && pixels[14].r==129 ? 0 : 9;
    }
}
