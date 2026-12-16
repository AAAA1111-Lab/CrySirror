using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;
public class CryLegacySkyAsset : RenderPipelineAsset {
    protected override IRenderPipeline InternalCreatePipeline(){return new CryLegacySkyPipeline();}
}
public static class CryLegacySkyFixture {
    public static Material SceneMat, CameraMat;
    public static Skybox Override;
    public static float[] Data,Pixels;
    public static ScriptableRenderContext Stale;
    public static readonly int Key=Shader.PropertyToID("_SkyContext2017Float");
    public static float Global(){return Shader.GetGlobalFloat(Key);}
    public static void Set(float v){Shader.SetGlobalFloat(Key,v);}
    public static void Configure(Material sceneMat,Material localMat,Skybox local) {
        SceneMat=sceneMat;CameraMat=localMat;Override=local;
        GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacySkyAsset>();
    }
    public static float[] Run(Camera c) {
        RenderSettings.skybox=SceneMat;c.clearFlags=CameraClearFlags.Skybox;c.Render();return Data;
    }
    public static float[] PixelData(){return Pixels;}
    public static void Expired(Camera c) { Stale.DrawSkybox(c); }
}
public class CryLegacySkyPipeline : RenderPipeline {
    static void Sample(Texture2D read,List<float> colors) {
        read.ReadPixels(new Rect(0,0,32,16),0,0);
        var c=read.GetPixel(16,8);
        colors.Add(c.r);colors.Add(c.g);colors.Add(c.b);colors.Add(c.a);
    }
    public override void Render(ScriptableRenderContext ctx, Camera[] cams) {
        base.Render(ctx,cams);
        Camera c=cams[0];CryLegacySkyFixture.Stale=ctx;
        var data=new List<float>();var colors=new List<float>();
        int key=Shader.PropertyToID("_SkyContext2017Float");
        var pre=new CommandBuffer();pre.SetGlobalFloat(key,13);
        var original=new CommandBuffer();original.SetGlobalFloat(key,19);
        c.AddCommandBuffer(CameraEvent.BeforeSkybox,pre);c.AddCommandBuffer(CameraEvent.AfterSkybox,original);
        data.Add((int)CameraEvent.BeforeSkybox);data.Add((int)CameraEvent.AfterSkybox);
        CryLegacySkyFixture.Set(2);data.Add(CryLegacySkyFixture.Global());
        var rt=new RenderTexture(32,16,0);
        var read=new Texture2D(32,16,TextureFormat.RGBA32,false);
        c.targetTexture=rt;RenderTexture.active=rt;
        Sample(read,colors);
        ctx.SetupCameraProperties(c);ctx.DrawSkybox(c);data.Add(CryLegacySkyFixture.Global());
        Sample(read,colors);
        ctx.Submit();data.Add(CryLegacySkyFixture.Global());Sample(read,colors);
        data.Add(RenderTexture.active==rt?1:0);
        CryLegacySkyFixture.Set(3);c.clearFlags=CameraClearFlags.SolidColor;
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());Sample(read,colors);
        c.clearFlags=CameraClearFlags.Skybox;CryLegacySkyFixture.Set(4);RenderSettings.skybox=null;
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());Sample(read,colors);
        CryLegacySkyFixture.Override.material=CryLegacySkyFixture.CameraMat;ctx.DrawSkybox(c);
        CryLegacySkyFixture.Override.material=null;
        ctx.Submit();data.Add(CryLegacySkyFixture.Global());Sample(read,colors);
        CryLegacySkyFixture.Override.material=CryLegacySkyFixture.CameraMat;
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());Sample(read,colors);
        var hooks=c.GetCommandBuffers(CameraEvent.AfterSkybox);
        data.Add(c.commandBufferCount);data.Add(hooks.Length);
        var post=hooks[0];post.Clear();post.SetGlobalFloat(key,23);
        c.AddCommandBuffer(CameraEvent.AfterSkybox,post);
        data.Add(c.commandBufferCount);data.Add(c.GetCommandBuffers(CameraEvent.AfterSkybox).Length);
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());
        c.RemoveCommandBuffer(CameraEvent.AfterSkybox,post);
        data.Add(c.commandBufferCount);data.Add(c.GetCommandBuffers(CameraEvent.AfterSkybox).Length);
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());
        c.AddCommandBuffer(CameraEvent.AfterSkybox,post);post.Release();
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());
        data.Add(c.commandBufferCount);data.Add(c.GetCommandBuffers(CameraEvent.AfterSkybox).Length);
        c.RemoveCommandBuffers(CameraEvent.AfterSkybox);
        ctx.DrawSkybox(c);ctx.Submit();data.Add(CryLegacySkyFixture.Global());
        c.RemoveAllCommandBuffers();data.Add(c.commandBufferCount);
        CryLegacySkyFixture.Set(5);ctx.DrawSkybox(c);data.Add(CryLegacySkyFixture.Global());
        c.targetTexture=null;RenderTexture.active=null;rt.Release();pre.Release();original.Release();
        CryLegacySkyFixture.Data=data.ToArray();CryLegacySkyFixture.Pixels=colors.ToArray();
    }
}
