using System;
using System.IO;
using System.Globalization;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;
class FixturePipeline : RenderPipeline {
 static readonly int Key=Shader.PropertyToID("_Context2017Float");
 static readonly int vec=Shader.PropertyToID("_WorldSpaceCameraPos");
 static void Val(string name){PoseOracle.Log(name+" "+Shader.GetGlobalFloat(Key).ToString("R",CultureInfo.InvariantCulture));}
 static void CameraPos(string name) {
  PoseOracle.Log(name);
  var planes = Shader.GetGlobalVectorArray("unity_CameraWorldClipPlanes");
  PoseOracle.Log("planes "+(planes==null?-1:planes.Length));
  if(planes!=null)foreach(var a in planes)PoseOracle.Log("plane "+a.x.ToString("R")+" "+a.y.ToString("R")+" "+a.z.ToString("R")+" "+a.w.ToString("R"));
  foreach(string k in new[]{"_WorldSpaceCameraPos","_ProjectionParams","_ScreenParams","_ZBufferParams","unity_OrthoParams","unity_CameraWorldClipPlanes"}) {var v=Shader.GetGlobalVector(k);PoseOracle.Log(k+" "+v.x.ToString("R")+" "+v.y.ToString("R")+" "+v.z.ToString("R")+" "+v.w.ToString("R"));}
  foreach(string k in new[]{"unity_MatrixV","unity_MatrixInvV","unity_MatrixVP","unity_MatrixP","unity_CameraProjection","unity_CameraInvProjection","unity_WorldToCamera","unity_CameraToWorld"}) {
    var m=Shader.GetGlobalMatrix(k);var a=new string[16];for(int t=0;t<16;t++)a[t]=m[t].ToString("R");PoseOracle.Log(k+" "+String.Join(" ",a));
  }
 }
 static void Fault(string name,Action action) {try {action();PoseOracle.Log(name+" ok");}catch(Exception e){PoseOracle.Log(name+" "+e.GetType().Name);}}
 public override void Render(ScriptableRenderContext ctx,Camera[] cams) {
  base.Render(ctx,cams);
  foreach (var c in cams) {
   if(c.name!="ScopeCamera")continue;
   var cb=new CommandBuffer();Shader.SetGlobalFloat(Key,2);Val("initial");
   CameraPos("camInitial");ctx.SetupCameraProperties(c);CameraPos("camQueued");ctx.Submit();CameraPos("camSubmitted");
   c.transform.position=new Vector3(4,8,16);
   ctx.SetupCameraProperties(c);c.transform.position=new Vector3(5,10,20);
   ctx.Submit();CameraPos("camMutatedThenSubmit");
   c.nearClipPlane=.5f;c.farClipPlane=100;c.orthographic=true;c.orthographicSize=5;c.aspect=2;c.rect=new Rect(.05f,.1f,.6f,.8f);
   c.transform.rotation=Quaternion.Euler(20,35,0);
   ctx.SetupCameraProperties(c);ctx.Submit();CameraPos("camOrtho");
   var rt=new RenderTexture(320,200,24);c.targetTexture=rt;
   ctx.SetupCameraProperties(c);ctx.Submit();CameraPos("camRT");c.targetTexture=null;rt.Release();
   Fault("nullCamera",()=>ctx.SetupCameraProperties(null));
   Fault("nullSky",()=>ctx.DrawSkybox(null));
   Fault("nullSync",()=>ctx.ExecuteCommandBuffer(null));
   Fault("nullAsync",()=>ctx.ExecuteCommandBufferAsync(null,ComputeQueueType.Default));
   cb.SetGlobalFloat(Key,17.25f);ctx.ExecuteCommandBuffer(cb);Val("syncQueued");
   cb.Clear();cb.SetGlobalFloat(Key,61.5f);
   ctx.Submit();Val("syncSubmitted");
   ctx.ExecuteCommandBuffer(cb);cb.Release();Val("syncReleased");
   ctx.Submit();Val("syncReleasedSubmitted");
   Fault("releasedSync",()=>ctx.ExecuteCommandBuffer(cb));
   Fault("releasedAsync",()=>ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Default));
   cb=new CommandBuffer();
   cb.SetGlobalFloat(Key,21.5f);
   ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Default);
   cb.Clear();cb.SetGlobalFloat(Key,23.5f);
   ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Background);
   cb.Clear();cb.SetGlobalFloat(Key,27.5f);
   ctx.ExecuteCommandBufferAsync(cb,ComputeQueueType.Urgent);Val("asyncQueued");
   cb.Clear();cb.SetGlobalFloat(Key,89.25f);
   ctx.Submit();Val("asyncSubmitted");
   Shader.SetGlobalFloat(Key,31);
   ctx.Submit();Val("emptySubmit");
   cb.Clear();cb.SetGlobalFloat(Key,91.75f);
   ctx.ExecuteCommandBuffer(cb);cb.Release();Val("unsubmitted");
  }
 }
}
class FixtureAsset : RenderPipelineAsset {
 protected override IRenderPipeline InternalCreatePipeline(){return new FixturePipeline();}
}
public static class PoseOracle {
 public static void Log(string line){File.AppendAllText("original-srp-camera-extra.txt",line+"\n");}
 public static void Run(){ try {
  File.WriteAllText("original-srp-camera-extra.txt","");
  var c=new GameObject("ScopeCamera").AddComponent<Camera>();c.transform.position=new Vector3(1,2,3);
  GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<FixtureAsset>();
  c.Render();Log("afterRender "+Shader.GetGlobalFloat("_Context2017Float"));
 }catch(Exception e){Log("error "+e);}finally{Environment.Exit(0);}}
}
