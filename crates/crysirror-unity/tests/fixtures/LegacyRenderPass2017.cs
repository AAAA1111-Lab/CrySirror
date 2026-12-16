using System;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;
public class CryLegacyPassAsset : RenderPipelineAsset {
    protected override IRenderPipeline InternalCreatePipeline() {return new CryLegacyPassPipeline();}
}
public static class CryLegacyPassFixture {
    public static float[] Data;
    public static RenderTexture Target, Previous;
    public static int Mode;
    public static void Configure() {
        GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacyPassAsset>();
    }
    public static float[] Run(Camera c,int mode) {Mode=mode;c.Render();return Data;}
    public static RenderTexture GetTarget() {return Target;}
    public static RenderTexture GetPrevious() {return Previous;}
}
public class CryLegacyPassPipeline : RenderPipeline {
    public override void Render(ScriptableRenderContext ctx,Camera[] cams) {
        base.Render(ctx,cams);
        var t=new RenderTexture(32,16,24,RenderTextureFormat.ARGB32);
        var prior=new RenderTexture(32,16,24,RenderTextureFormat.ARGB32);
        CryLegacyPassFixture.Target=t;
        CryLegacyPassFixture.Previous=prior;
        if(!t.Create()||!prior.Create())throw new Exception("target not created");
        Graphics.SetRenderTarget(prior);
        cams[0].targetTexture=t;
        ctx.SetupCameraProperties(cams[0]);
        var col=new RenderPassAttachment(RenderTextureFormat.ARGB32);
        col.BindSurface(new RenderTargetIdentifier(t.colorBuffer),false,true);
        col.Clear(Color.red);
        var dep=new RenderPassAttachment(RenderTextureFormat.Depth);
        var mode=CryLegacyPassFixture.Mode;
        dep.BindSurface(new RenderTargetIdentifier(mode==3?prior.depthBuffer:t.depthBuffer),false,mode!=1);
        dep.Clear(Color.clear,.625f,0);
        int key=Shader.PropertyToID("_Legacy2017PassMarker");
        Shader.SetGlobalFloat(key,3);
        var pass=new RenderPass(ctx,mode==2?31:32,16,1,new[]{col},dep);
        using(var first=new RenderPass.SubPass(pass,new[]{col},new RenderPassAttachment[0],false)) {
            var cb=new CommandBuffer();
            cb.SetGlobalFloat(key,9);ctx.ExecuteCommandBuffer(cb);cb.Release();
        }
        using(var second=new RenderPass.SubPass(pass,new[]{col},new RenderPassAttachment[0],true)) {
            var cb=new CommandBuffer();
            cb.SetGlobalFloat(key,11);ctx.ExecuteCommandBuffer(cb);cb.Release();
        }
        pass.Dispose();
        float before=Shader.GetGlobalFloat(key);
        bool previous=RenderTexture.active==prior;
        col.Clear(new Color(.3f,.55f,.73f,1f));
        ctx.Submit();
        var readback=new Texture2D(32,16,TextureFormat.RGBA32,false);
        readback.ReadPixels(new Rect(0,0,32,16),0,0,false);readback.Apply();
        var px=readback.GetPixel(16,8);
        CryLegacyPassFixture.Data=new float[]{
            before,previous?1:0,Shader.GetGlobalFloat(key),RenderTexture.active==t?1:0,
            px.r,px.g,px.b,px.a
        };
    }
}
