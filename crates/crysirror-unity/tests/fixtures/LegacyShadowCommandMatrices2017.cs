using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;

public class CryLegacyShadowMatrixAsset : RenderPipelineAsset {
    protected override IRenderPipeline InternalCreatePipeline() { return new CryLegacyShadowMatrixPipeline(); }
}
public static class CryLegacyShadowMatrixFixture {
    public static float[] Data;
    public static bool TargetSwitch;
    public static void Configure() {
        GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacyShadowMatrixAsset>();
    }
    public static float[] Run(Camera c, bool focusedTargetSwitch) {
        TargetSwitch=focusedTargetSwitch;
        c.transform.position=new Vector3(1.5f,4.1f,-3);
        c.transform.rotation=Quaternion.Euler(-15,38,0);
        c.Render();
        return Data;
    }
}
public class CryLegacyShadowMatrixPipeline : RenderPipeline {
    static void Matrix(List<float> rows, Matrix4x4 m) {
        for(int n=0;n<16;n++) rows.Add(m[n]);
    }
    static void Read(List<float> rows) {
        Matrix(rows,GL.modelview);
        foreach(var n in new[]{"unity_MatrixV","unity_MatrixP","unity_MatrixInvV","unity_MatrixVP","unity_CameraProjection"})
            Matrix(rows,Shader.GetGlobalMatrix(n));
    }
    public override void Render(ScriptableRenderContext ctx, Camera[] cams) {
        base.Render(ctx,cams);
        var c=cams[0];
        var rows=new List<float>();
        var v=Matrix4x4.TRS(new Vector3(7,-3,5),Quaternion.Euler(14,27,38),Vector3.one).inverse;
        var p=Matrix4x4.Perspective(69,1.4f,.7f,191);
        var v2=Matrix4x4.TRS(new Vector3(49,23,-41),Quaternion.Euler(15,54,-8),Vector3.one).inverse;
        RenderTexture rt=null;
        if(CryLegacyShadowMatrixFixture.TargetSwitch) {
            ctx.SetupCameraProperties(c);ctx.Submit();Read(rows);
            rt=new RenderTexture(64,64,0,RenderTextureFormat.ARGB32);
            if(!rt.Create())throw new Exception("ARGB32 target unavailable");
            Graphics.SetRenderTarget(rt);
        }
        ctx.SetupCameraProperties(c);ctx.Submit();Read(rows);
        if(rt!=null)Graphics.SetRenderTarget((RenderTexture)null);
        var cb=new CommandBuffer();cb.SetViewProjectionMatrices(v,p);
        ctx.ExecuteCommandBuffer(cb);Read(rows);
        cb.Clear();cb.SetViewProjectionMatrices(v2,p);
        Matrix(rows,v);Matrix(rows,p);Matrix(rows,v2);
        if(rt!=null)Graphics.SetRenderTarget(rt);
        ctx.Submit();Read(rows);
        if(rt!=null) {
            Graphics.SetRenderTarget((RenderTexture)null);
            Read(rows);
        }
        ctx.Submit();Read(rows);
        cb.Clear();cb.SetViewMatrix(v2);ctx.ExecuteCommandBuffer(cb);ctx.Submit();Read(rows);
        cb.Clear();cb.SetProjectionMatrix(Matrix4x4.Ortho(-3,7,-2,6,.4f,81));
        ctx.ExecuteCommandBuffer(cb);cb.Release();ctx.Submit();Read(rows);
        CryLegacyShadowMatrixFixture.Data=rows.ToArray();
    }
}
