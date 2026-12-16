using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;

public class CryLegacyDrawAsset : RenderPipelineAsset {
    protected override IRenderPipeline InternalCreatePipeline() { return new CryLegacyDrawPipeline(); }
}
public static class CryLegacyDrawFixture {
    public static RenderTexture Target;
    public static float[] Data;
    public static Camera Camera;
    public static bool States;
    public static RenderTexture GetTarget() {return Target;}
    public static float[] Run(Camera camera, Shader shader) {
        Camera=camera;States=false;
        camera.cullingMask=(1<<27)|(1<<28);
        Make("near",shader,2300,28,new Vector3(-1,0,4),Color.red);
        Make("far",shader,2301,28,new Vector3(-1.5f,0,6),Color.green);
        Make("wrongLayer",shader,2301,27,new Vector3(1,0,4),Color.blue);
        Make("outside",shader,2300,28,new Vector3(80,0,5),Color.white);
        GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacyDrawAsset>();
        camera.Render();return Data;
    }
    public static float[] RunStates(Camera camera,Shader shader) {
        Camera=camera;States=true;
        camera.cullingMask=1<<28;
        Make("near",shader,2400,28,new Vector3(-1,0,4),Color.red);
        Make("far",shader,2401,28,new Vector3(-1.5f,0,6),Color.green);
        Make("marker",shader,2402,28,new Vector3(-1,0,4),Color.blue);
        Make("marked",shader,2403,28,new Vector3(1,0,4),Color.red,"Marked");
        Make("defaultProbe",shader,2404,28,new Vector3(1.5f,0,6),Color.green);
        Make("catchAllFirst",shader,2405,28,new Vector3(0,1,4),Color.blue);
        GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacyDrawAsset>();
        camera.Render();return Data;
    }
    static void Make(string name,Shader shader,int queue,int layer,Vector3 p,Color color,string type=null) {
        var go=new GameObject(name);go.layer=layer;go.transform.position=p;
        var mesh=new Mesh();
        mesh.vertices=new[]{new Vector3(-.6f,-.6f,0),new Vector3(.6f,-.6f,0),
                            new Vector3(.6f,.6f,0),new Vector3(-.6f,.6f,0)};
        mesh.triangles=new[]{0,2,1,0,3,2};mesh.RecalculateBounds();
        go.AddComponent<MeshFilter>().sharedMesh=mesh;
        var mat=new Material(shader);mat.renderQueue=queue;mat.color=color;
        if(type!=null)mat.SetOverrideTag("RenderType",type);
        go.AddComponent<MeshRenderer>().sharedMaterial=mat;
    }
}
public class CryLegacyDrawPipeline:RenderPipeline {
    public override void Render(ScriptableRenderContext ctx,Camera[] cameras) {
        base.Render(ctx,cameras);
        var cam=CryLegacyDrawFixture.Camera;
        var t=new RenderTexture(64,32,24,RenderTextureFormat.ARGB32);
        CryLegacyDrawFixture.Target=t;
        if(!t.Create())throw new Exception("target unavailable");
        cam.targetTexture=t;
        Graphics.SetRenderTarget(t);
        ctx.SetupCameraProperties(cam);
        var col=new RenderPassAttachment(RenderTextureFormat.ARGB32);
        col.BindSurface(new RenderTargetIdentifier(t.colorBuffer),false,true);
        col.Clear(Color.black);
        var dep=new RenderPassAttachment(RenderTextureFormat.Depth);
        dep.BindSurface(new RenderTargetIdentifier(t.depthBuffer),false,true);
        dep.Clear(Color.clear,1f,0);
        var pass=new RenderPass(ctx,64,32,1,new[]{col},dep);
        using(var sub=new RenderPass.SubPass(pass,new[]{col},new RenderPassAttachment[0],false)) {}
        pass.Dispose();ctx.Submit();
        ScriptableCullingParameters p;
        if(!CullResults.GetCullingParameters(cam,out p))throw new Exception("camera culling");
        var c=CullResults.Cull(ref p,ctx);
        if(CryLegacyDrawFixture.States) {
            DrawStates(ctx,cam,c);
            return;
        }
        Draw(ctx,cam,c,"Always",2300,1<<28,false);
        var initial=Read(25,16);
        ctx.Submit();
        var wrong=Read(25,16);
        Draw(ctx,cam,c,"NoSuchPass",2300,1<<28,true);
        ctx.Submit();
        var first=Read(25,16);
        Draw(ctx,cam,c,"SRPDefaultUnlit",2301,1<<28,false);
        ctx.Submit();
        var preserved=Read(25,16);
        var masked=Read(39,16);
        Draw(ctx,cam,c,"SRPDefaultUnlit",2301,1<<27,false);
        ctx.Submit();
        var blue=Read(39,16);
        CryLegacyDrawFixture.Data=new[]{initial.r,wrong.r,first.r,first.g,preserved.r,preserved.g,masked.b,blue.b};
    }
    static RenderStateBlock Depth(bool write,CompareFunction function) {
        var state=new RenderStateBlock(RenderStateMask.Depth);
        state.depthState=new DepthState(write,function);return state;
    }
    static void DrawStates(ScriptableRenderContext ctx,Camera cam,CullResults r) {
        var never=Depth(false,CompareFunction.Never);
        var less=Depth(true,CompareFunction.Less);
        var always=Depth(true,CompareFunction.Always);
        var readOnly=Depth(false,CompareFunction.Always);
        StateJob(ctx,cam,r,2400,readOnly,null);
        var red=Read(25,16);
        // Near red drew without writing depth; a farther quad must replace it.
        StateJob(ctx,cam,r,2401,null,new List<RenderStateMapping>{new RenderStateMapping(less),new RenderStateMapping("Opaque",less),new RenderStateMapping("Opaque",never)});
        var green=Read(25,16);
        // Exact authored Opaque selects Never even with a default Always first.
        StateJob(ctx,cam,r,2402,null,new List<RenderStateMapping>{new RenderStateMapping(always),new RenderStateMapping("Opaque",never)});
        var still=Read(25,16);
        // Shader tag ignores Material.SetOverrideTag("RenderType","Marked").
        StateJob(ctx,cam,r,2403,null,new List<RenderStateMapping>{new RenderStateMapping("Marked",never),new RenderStateMapping(always)});
        var marked=Read(39,16);
        // Unmatched map with no fallback must preserve shader's default LEqual.
        StateJob(ctx,cam,r,2404,null,new List<RenderStateMapping>{new RenderStateMapping("NotFound",always)});
        var defaulted=Read(39,16);
        // The first duplicate default wins even if it blocks the draw.
        StateJob(ctx,cam,r,2405,null,new List<RenderStateMapping>{new RenderStateMapping(never),new RenderStateMapping(always)});
        var rejected=Read(32,23);
        CryLegacyDrawFixture.Data=new[]{red.r,red.g,green.r,green.g,still.g,still.b,marked.r,defaulted.r,defaulted.g,rejected.b};
    }
    static void StateJob(ScriptableRenderContext ctx,Camera cam,CullResults r,int queue,
        RenderStateBlock? state,List<RenderStateMapping> map) {
        var d=new DrawRendererSettings(cam,new ShaderPassName("SRPDefaultUnlit"));
        var f=new FilterRenderersSettings(true);f.layerMask=1<<28;
        var range=new RenderQueueRange();range.min=queue;range.max=queue;f.renderQueueRange=range;
        if(state.HasValue)ctx.DrawRenderers(r.visibleRenderers,ref d,f,state.Value);
        else {
            ctx.DrawRenderers(r.visibleRenderers,ref d,f,map);
            // Mutation after call must not affect the recorded native request.
            map.Clear();
        }
        ctx.Submit();
    }
    static void Draw(ScriptableRenderContext ctx,Camera cam,CullResults r,string tag,int queue,int mask,bool fallback) {
        var s=new DrawRendererSettings(cam,new ShaderPassName(tag));
        if(fallback)s.SetShaderPassName(1,new ShaderPassName("SRPDefaultUnlit"));
        var f=new FilterRenderersSettings(true);
        var range=new RenderQueueRange();range.min=queue;range.max=queue;
        f.renderQueueRange=range;f.layerMask=mask;
        ctx.DrawRenderers(r.visibleRenderers,ref s,f);
    }
    static Color Read(int x,int y) {
        var read=new Texture2D(64,32,TextureFormat.RGBA32,false);
        read.ReadPixels(new Rect(0,0,64,32),0,0,false);read.Apply();
        var c=read.GetPixel(x,y);UnityEngine.Object.Destroy(read);return c;
    }
}
