using System;using System.IO;using UnityEngine;using UnityEngine.Rendering;using UnityEngine.Experimental.Rendering;
class SkyProbePipeline : RenderPipeline {
 public override void Render(ScriptableRenderContext ctx,Camera[] cams) {
  base.Render(ctx,cams);
  foreach(var c in cams) {
   if(c.name!="ScopeCamera")continue;
   var cb=new CommandBuffer();Shader.SetGlobalFloat(PoseOracle.Key,2);
   PoseOracle.V("initial");
   var rt=new RenderTexture(32,16,0);
   c.targetTexture=rt;RenderTexture.active=rt;
   ctx.SetupCameraProperties(c);
   ctx.DrawSkybox(c);PoseOracle.V("queued");
   ctx.Submit();PoseOracle.V("submitted");
   PoseOracle.O("rt "+(RenderTexture.active==rt));
   Shader.SetGlobalFloat(PoseOracle.Key,3);c.clearFlags=CameraClearFlags.SolidColor;
   ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("solid");
   c.clearFlags=CameraClearFlags.Skybox;Shader.SetGlobalFloat(PoseOracle.Key,4);
   RenderSettings.skybox=null;ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("noMaterial");
   c.GetComponent<Skybox>().material=PoseOracle.Mat;
   ctx.DrawSkybox(c);
   c.GetComponent<Skybox>().material=null;
   ctx.Submit();PoseOracle.V("materialClearedBeforeSubmit");
   c.GetComponent<Skybox>().material=PoseOracle.Mat;
   ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("cameraMaterial");
   var hooks=c.GetCommandBuffers(CameraEvent.AfterSkybox);
   PoseOracle.O("hooks "+c.commandBufferCount+" "+hooks.Length);
   var post=hooks[0];post.Clear();post.SetGlobalFloat(PoseOracle.Key,23);
   c.AddCommandBuffer(CameraEvent.AfterSkybox,post);
   PoseOracle.O("duplicate "+c.commandBufferCount+" "+c.GetCommandBuffers(CameraEvent.AfterSkybox).Length);
   ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("mutated");
   c.RemoveCommandBuffer(CameraEvent.AfterSkybox,post);
   PoseOracle.O("removed "+c.commandBufferCount+" "+c.GetCommandBuffers(CameraEvent.AfterSkybox).Length);
   ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("removedSubmitted");
   c.AddCommandBuffer(CameraEvent.AfterSkybox,post);post.Release();
   ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("releasedSubmitted");
   PoseOracle.O("released "+c.commandBufferCount+" "+c.GetCommandBuffers(CameraEvent.AfterSkybox).Length);
   c.RemoveCommandBuffers(CameraEvent.AfterSkybox);
   ctx.DrawSkybox(c);ctx.Submit();PoseOracle.V("removedEvent");
   c.RemoveAllCommandBuffers();PoseOracle.O("all "+c.commandBufferCount);
   Shader.SetGlobalFloat(PoseOracle.Key,5);ctx.DrawSkybox(c);PoseOracle.V("discarded");
   c.targetTexture=null;RenderTexture.active=null;rt.Release();cb.Release();
  }
 }
}
class SkyProbeAsset : RenderPipelineAsset {protected override IRenderPipeline InternalCreatePipeline(){ return new SkyProbePipeline();}}
public static class PoseOracle {
 public static Material Mat;
 public static readonly int Key=Shader.PropertyToID("_SkyContext2017Float");
 public static void O(string s){File.AppendAllText("original-srp-sky-hooks.txt",s+"\n");}
 public static void V(string s){O(s+" "+Shader.GetGlobalFloat(Key));}
 public static void Run(){try {
  File.WriteAllText("original-srp-sky-hooks.txt","");
  O("events "+(int)CameraEvent.BeforeSkybox+" "+(int)CameraEvent.AfterSkybox);
  var go=new GameObject("ScopeCamera");var c=go.AddComponent<Camera>();go.AddComponent<Skybox>();c.clearFlags=CameraClearFlags.Skybox;
  Mat=RenderSettings.skybox;if(Mat==null){ var sh=Shader.Find("Hidden/BlitToDepth");O("fixture shader "+(sh==null?"null":sh.name));Mat=new Material(sh);}RenderSettings.skybox=Mat;
  var pre=new CommandBuffer();pre.SetGlobalFloat(Key,13);
  var post=new CommandBuffer();post.SetGlobalFloat(Key,19);
  c.AddCommandBuffer(CameraEvent.BeforeSkybox,pre);c.AddCommandBuffer(CameraEvent.AfterSkybox,post);
  GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<SkyProbeAsset>();c.Render();V("afterRender");pre.Release();post.Release();
 }catch(Exception e){O("error "+e);}finally{Environment.Exit(0);}}
}
