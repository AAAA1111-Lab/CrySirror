// SPDX-License-Identifier: MPL-2.0
// One frame of the Universal Render Pipeline package. Needs its assemblies
// (UNITY_PROBE_PACKAGES); its shaders are blank.
using System;
using System.Reflection;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Rendering.Universal;

public static class Probe {
    public static int Rendered;

    static void Check(bool ok, string what) {
        if (!ok) throw new Exception(what);
    }

    static void Set(object target, string name, object value) {
        for (var type = target.GetType(); type != null; type = type.BaseType) {
            var field = type.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field == null) continue;
            field.SetValue(target, value);
            return;
        }
        throw new MissingFieldException(target.GetType().Name, name);
    }

    static RenderTexture Kept;

    // A project's own pass: a named temporary, copied into its texture.
    static void Commands(ScriptableRenderContext context) {
        var cmd = new CommandBuffer { name = "probe" };
        int mask = Shader.PropertyToID("_ProbeMask");
        cmd.GetTemporaryRT(mask, 4, 4, 0);
        cmd.SetRenderTarget(mask);
        cmd.ClearRenderTarget(true, true, new Color(1, 0, 0, 1));
        cmd.Blit(mask, Kept);
        cmd.ReleaseTemporaryRT(mask);
        var rows = new[] { new Vector4(1, 2, 3, 4), new Vector4(5, 6, 7, 8) };
        cmd.SetGlobalVectorArray("_ProbeRows", rows);
        rows[1] = Vector4.zero;
        cmd.SetGlobalMatrix("_ProbeMatrix", Matrix4x4.Translate(new Vector3(1, 2, 3)));
        cmd.EnableShaderKeyword("_PROBE_KEYWORD");
        context.ExecuteCommandBuffer(cmd);
        cmd.Release();
    }

    public static int Run() {
        var camera = new GameObject("camera").AddComponent<Camera>();
        camera.gameObject.AddComponent<UniversalAdditionalCameraData>();
        camera.transform.position = new Vector3(0, 0, -5);
        var light = new GameObject("light").AddComponent<Light>();
        light.type = LightType.Directional;
        light.intensity = 2;
        var body = new GameObject("body");
        var mesh = new Mesh { vertices = new[] { Vector3.zero, Vector3.up, Vector3.right }, triangles = new[] { 0, 1, 2 } };
        body.AddComponent<MeshFilter>().sharedMesh = mesh;
        body.AddComponent<MeshRenderer>();
        Kept = new RenderTexture(4, 4, 0);
        RenderPipelineManager.beginCameraRendering += (context, c) => Commands(context);
        RenderPipelineManager.endCameraRendering += (context, c) => Rendered++;
        return 1;
    }

    // The build stores these references; the harness answers `Probe/*` with
    // shaders whose passes have no programs.
    static void Fill(object resources) {
        foreach (var field in resources.GetType().GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)) {
            if (field.FieldType == typeof(Shader)) field.SetValue(resources, Shader.Find("Probe/" + field.Name));
            else if (field.FieldType == typeof(Texture2D)) field.SetValue(resources, Texture2D.whiteTexture);
            else if (field.FieldType.Name.EndsWith("Resources") || field.Name == "stateData") {
                if (field.GetValue(resources) == null) field.SetValue(resources, Activator.CreateInstance(field.FieldType));
                Fill(field.GetValue(resources));
            }
        }
    }

    public static object Pipeline() {
#if R2021_2
        var data = ScriptableObject.CreateInstance<UniversalRendererData>();
#else
        var data = ScriptableObject.CreateInstance<ForwardRendererData>();
#endif
        var post = ScriptableObject.CreateInstance<PostProcessData>();
        Fill(post);
        Fill(data);
        data.postProcessData = post;
#if R2021_2
        data.xrSystemData = ScriptableObject.CreateInstance<XRSystemData>();
        Fill(data.xrSystemData);
#endif
        var asset = ScriptableObject.CreateInstance<UniversalRenderPipelineAsset>();
        Fill(asset);
        Set(asset, "m_RendererDataList", new ScriptableRendererData[] { data });
        GraphicsSettings.renderPipelineAsset = asset;
        return asset;
    }

    public static int Finish() {
        Check(Rendered == 1, "cameras rendered: " + Rendered);
        var color = Shader.GetGlobalVector("_MainLightColor");
        Check(color.x > 0, "main light colour " + color);
        var read = new Texture2D(4, 4);
        RenderTexture.active = Kept;
        read.ReadPixels(new Rect(0, 0, 4, 4), 0, 0);
        RenderTexture.active = null;
        Check(read.GetPixel(2, 2) == Color.red, "copied mask " + read.GetPixel(2, 2));
        var rows = Shader.GetGlobalVectorArray("_ProbeRows");
        Check(rows != null && rows.Length == 2 && rows[1].w == 8, "global rows");
        Check(Shader.GetGlobalMatrix("_ProbeMatrix").m13 == 2, "global matrix");
        Check(Shader.IsKeywordEnabled("_PROBE_KEYWORD"), "keyword");
        return 1;
    }
}
