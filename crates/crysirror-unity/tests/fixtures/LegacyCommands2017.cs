using UnityEngine;
using System;
using System.Collections.Generic;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;

public class CryLegacyCommandAsset : RenderPipelineAsset {
    protected override IRenderPipeline InternalCreatePipeline() {return new CryLegacyCommandPipeline();}
}
public static class CryLegacyCommandFixture {
    public static float[] Data;
    public static ScriptableRenderContext LastContext;
    public static Camera LastCamera;
    public static void Configure() {GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacyCommandAsset>();}
    public static float[] Run(Camera c) {c.transform.position=new Vector3(1,2,3);c.Render();return Data;}
    public static void Expired(Camera c) {LastContext.SetupCameraProperties(c);}
    public static float Global() {return Shader.GetGlobalFloat("_Context2017Float");}
}
public class CryLegacyCommandPipeline : RenderPipeline {
    static readonly string[] Vectors = {
       "_WorldSpaceCameraPos","_ProjectionParams","_ScreenParams","_ZBufferParams","unity_OrthoParams","unity_CameraWorldClipPlanes"
    };
    static readonly string[] Matrices = {
       "unity_MatrixV","unity_MatrixInvV","unity_MatrixVP","unity_MatrixP","unity_CameraProjection","unity_CameraInvProjection","unity_WorldToCamera","unity_CameraToWorld"
    };
    static readonly int Key=Shader.PropertyToID("_Context2017Float");
    static void Capture(List<float> data) {
        var planes = Shader.GetGlobalVectorArray("unity_CameraWorldClipPlanes");
        data.Add(planes==null?-1:planes.Length);
        foreach(var k in Vectors){var v=Shader.GetGlobalVector(k);data.Add(v.x);data.Add(v.y);data.Add(v.z);data.Add(v.w);}
        foreach(var k in Matrices){var v=Shader.GetGlobalMatrix(k);for (int n=0;n<16;n++)data.Add(v[n]);}
    }
    public override void Render(ScriptableRenderContext ctx,Camera[] cams) {
        base.Render(ctx,cams);
        Camera c=cams[0];
        CryLegacyCommandFixture.LastContext=ctx;
        var data=new List<float>();
        var cb=new CommandBuffer();Shader.SetGlobalFloat(Key,2);data.Add(CryLegacyCommandFixture.Global());
        Capture(data);ctx.SetupCameraProperties(c);Capture(data);ctx.Submit();Capture(data);
        c.transform.position=new Vector3(4,8,16);
        ctx.SetupCameraProperties(c);c.transform.position=new Vector3(5,10,20);
        ctx.Submit();Capture(data);
        c.nearClipPlane=.5f;c.farClipPlane=100;c.orthographic=true;c.orthographicSize=5;c.aspect=2;c.rect=new Rect(.05f,.1f,.6f,.8f);
        c.transform.rotation=Quaternion.Euler(20,35,0);
        ctx.SetupCameraProperties(c);ctx.Submit();Capture(data);
        var rt=new RenderTexture(320,200,24);c.targetTexture=rt;
        ctx.SetupCameraProperties(c);ctx.Submit();Capture(data);c.targetTexture=null;rt.Release();
        try {ctx.SetupCameraProperties(null);data.Add(0);}catch(NullReferenceException){data.Add(1);}
        try {ctx.ExecuteCommandBuffer(null);data.Add(0);}catch(ArgumentNullException){data.Add(2);}
        try {ctx.ExecuteCommandBufferAsync(null,ComputeQueueType.Default);data.Add(0);}catch(ArgumentNullException){data.Add(2);}
        cb.SetGlobalFloat(Key,17.25f);ctx.ExecuteCommandBuffer(cb);data.Add(CryLegacyCommandFixture.Global());
        cb.Clear();cb.SetGlobalFloat(Key,61.5f);
        ctx.Submit();data.Add(CryLegacyCommandFixture.Global());
        ctx.ExecuteCommandBuffer(cb);cb.Release();data.Add(CryLegacyCommandFixture.Global());
        ctx.Submit();data.Add(CryLegacyCommandFixture.Global());
        try {ctx.ExecuteCommandBuffer(cb);data.Add(0);}catch(NullReferenceException){data.Add(1);}
        try {ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Default);data.Add(0);}catch(NullReferenceException){data.Add(1);}
        cb=new CommandBuffer();
        cb.SetGlobalFloat(Key,21.5f);ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Default);
        cb.Clear();cb.SetGlobalFloat(Key,23.5f);ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Background);
        cb.Clear();cb.SetGlobalFloat(Key,27.5f);ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Urgent);data.Add(CryLegacyCommandFixture.Global());
        cb.Clear();cb.SetGlobalFloat(Key,89.25f);ctx.Submit();data.Add(CryLegacyCommandFixture.Global());
        Shader.SetGlobalFloat(Key,31);ctx.Submit();data.Add(CryLegacyCommandFixture.Global());
        cb.Clear();cb.SetGlobalFloat(Key,91.75f);
        ctx.ExecuteCommandBuffer(cb);cb.Release();data.Add(CryLegacyCommandFixture.Global());
        CryLegacyCommandFixture.Data=data.ToArray();
    }
}
