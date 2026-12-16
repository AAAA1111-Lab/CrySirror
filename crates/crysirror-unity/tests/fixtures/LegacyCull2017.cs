using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Experimental.Rendering;

public class CryLegacyCullPipeline : RenderPipeline {
 static void CaptureSpot(CullResults r,List<float> data) {
     for(int i=0;i<r.visibleLights.Count;i++) {
         if(!CryLegacyCullFixture.All && r.visibleLights[i].lightType!=LightType.Spot) continue;
         Matrix4x4 v=Matrix4x4.zero,p=Matrix4x4.zero;
         ShadowSplitData split=new ShadowSplitData();split.cullingPlaneCount=1;split.SetCullingPlane(0,new Plane(Vector3.up,37));
         bool active=r.ComputeSpotShadowMatricesAndCullingPrimitives(i,out v,out p,out split);
         data.Add(i);data.Add(active?1:0);data.Add(split.cullingPlaneCount);
         for(int j=0;j<16;j++) data.Add(v[j]);
         for(int j=0;j<16;j++) data.Add(p[j]);
         data.Add(split.cullingSphere.x);data.Add(split.cullingSphere.y);data.Add(split.cullingSphere.z);data.Add(split.cullingSphere.w);
     }
 }
 static void CapturePoint(CullResults r, List<float> data) {
     int[] faces=CryLegacyCullFixture.Edge?new[]{-1,0,4,6}:new[]{0,1,2,3,4,5};
     float[] biases=CryLegacyCullFixture.Edge?new[]{-90f,-89f,89f,90f}:new[]{0f,3f,-5f};
     for(int i=0;i<r.visibleLights.Count;i++) {
         if(!CryLegacyCullFixture.All && r.visibleLights[i].lightType!=LightType.Point) continue;
         foreach(int face in faces) foreach(float bias in biases) {
             Matrix4x4 v=Matrix4x4.zero,p=Matrix4x4.zero;
             ShadowSplitData split=new ShadowSplitData();
             split.cullingPlaneCount=1;split.SetCullingPlane(0,new Plane(Vector3.up,37));split.cullingSphere=new Vector4(1,2,3,4);
             bool active=r.ComputePointShadowMatricesAndCullingPrimitives(i,(CubemapFace)face,bias,out v,out p,out split);
             data.Add(i);data.Add(face);data.Add(bias);data.Add(active?1:0);data.Add(split.cullingPlaneCount);
             for(int j=0;j<16;j++) data.Add(v[j]);
             for(int j=0;j<16;j++) data.Add(p[j]);
             data.Add(split.cullingSphere.x);data.Add(split.cullingSphere.y);data.Add(split.cullingSphere.z);data.Add(split.cullingSphere.w);
             for(int j=0;j<split.cullingPlaneCount;j++) {
                 Plane plane=split.GetCullingPlane(j);
                 data.Add(plane.normal.x);data.Add(plane.normal.y);data.Add(plane.normal.z);data.Add(plane.distance);
             }
         }
     }
 }
 static void CaptureDirectional(CullResults r, List<float> data) {
     for(int i=0;i<r.visibleLights.Count;i++) {
         if(!CryLegacyCullFixture.All && r.visibleLights[i].lightType!=LightType.Directional) continue;
         foreach(int count in new[]{1,2,4}) for(int k=0;k<count;k++) foreach(int res in new[]{256,1024}) {
             Matrix4x4 v=Matrix4x4.zero,p=Matrix4x4.zero;ShadowSplitData split=new ShadowSplitData();
             bool active=r.ComputeDirectionalShadowMatricesAndCullingPrimitives(i,k,count,new Vector3(.15f,.35f,.65f),res,.4f,out v,out p,out split);
             data.Add(i);data.Add(k);data.Add(count);data.Add(res);data.Add(active?1:0);data.Add(split.cullingPlaneCount);
             for(int j=0;j<16;j++) data.Add(v[j]);
             for(int j=0;j<16;j++) data.Add(p[j]);
             data.Add(split.cullingSphere.x);data.Add(split.cullingSphere.y);data.Add(split.cullingSphere.z);data.Add(split.cullingSphere.w);
             for(int j=0;j<split.cullingPlaneCount;j++) {
                 Plane plane=split.GetCullingPlane(j);
                 data.Add(plane.normal.x);data.Add(plane.normal.y);data.Add(plane.normal.z);data.Add(plane.distance);
             }
         }
     }
 }
 public override void Render(ScriptableRenderContext context,Camera[] cameras) {
     base.Render(context,cameras);
     var output=new List<float>();
     var c=cameras[0];
     CullResults r;
     bool ok=CullResults.Cull(c,context,out r);
     if(CryLegacyCullFixture.Fill) {
         if(ok) {
             int mode=CryLegacyCullFixture.FillMode;
             if(mode==1)r.SetLightIndexMap(new[]{0,-1,2});
             if(mode==2 || mode==3)r.SetLightIndexMap(new[]{2,0,1});
             if(mode==3)r.SetLightIndexMap(new[]{1,-1,0});
             if(mode==4)r.SetLightIndexMap(new[]{-1,-1,-1});
             int n=CryLegacyCullFixture.FillCapacity;
             var seed=new int[n];for(int j=0;j<n;j++)seed[j]=10101;
             var result=new int[n]; using(var b=new ComputeBuffer(n,4)) {
                 b.SetData(seed);r.FillLightIndices(b);b.GetData(result);
             }
             r.FillLightIndices(null);
             var released=new ComputeBuffer(16,4);released.Release();r.FillLightIndices(released);
             CryLegacyCullFixture.FillData=result;
         }
         context.Submit();return;
     }
     if(CryLegacyCullFixture.Spot || CryLegacyCullFixture.Point || CryLegacyCullFixture.Directional) {
         if(ok) {
             if(CryLegacyCullFixture.Spot) CaptureSpot(r,output);
             else if(CryLegacyCullFixture.Point) CapturePoint(r,output);
             else CaptureDirectional(r,output);
         }
         context.Submit();CryLegacyCullFixture.Data=output.ToArray();return;
     }
     output.Add(ok?1:0);
     if(ok) {
         output.Add(r.visibleLights.Count);
         output.Add(r.visibleOffscreenVertexLights.Count);
         output.Add(r.visibleReflectionProbes.Count);
         foreach(var l in r.visibleLights) {
             output.Add(l.light.GetInstanceID());
             output.Add((int)l.lightType); output.Add((int)l.flags);
             output.Add(l.screenRect.x);output.Add(l.screenRect.y);output.Add(l.screenRect.width);output.Add(l.screenRect.height);
             output.Add(l.range);output.Add(l.spotAngle);output.Add(l.finalColor.r);output.Add(l.finalColor.g);output.Add(l.finalColor.b);output.Add(l.finalColor.a);
         }
         output.Add(r.GetLightIndicesCount());
         for(int i=-1;i<=r.visibleLights.Count;i++) {
             Bounds b; output.Add(r.GetShadowCasterBounds(i,out b)?1:0);
             output.Add(b.center.x);output.Add(b.center.y);output.Add(b.center.z);
             output.Add(b.extents.x);output.Add(b.extents.y);output.Add(b.extents.z);
         }
         int[] map=r.GetLightIndexMap();foreach(var item in map)output.Add(item);
         CryLegacyCullFixture.LastCull=r;CryLegacyCullFixture.LastContext=context;
         if(CryLegacyCullFixture.Remap) {
             CullResults other=CullResults.Cull(c,context,out var second)?second:default(CullResults);
             r.SetLightIndexMap(new[]{-1,4,-1});
             output.Add(r.GetLightIndicesCount());
             foreach(var item in r.GetLightIndexMap())output.Add(item);
             r.GetLightIndexMap()[0]=99;
             foreach(var item in r.GetLightIndexMap())output.Add(item);
             foreach(var item in other.GetLightIndexMap())output.Add(item);
         }
     }
     context.Submit();
     CryLegacyCullFixture.Data=output.ToArray();
 }
}
public class CryLegacyCullAsset : RenderPipelineAsset {
 protected override IRenderPipeline InternalCreatePipeline() {return new CryLegacyCullPipeline();}
}
public static class CryLegacyCullFixture {
 public static bool Remap,Spot,Point,Directional,All,Edge;
 public static bool Fill;
 public static int FillMode,FillCapacity;
 public static int[] FillData;
 public static ScriptableRenderContext LastContext;
 public static CullResults LastCull;
 public static float[] Data;
 public static void Configure() {GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<CryLegacyCullAsset>();}
 public static float[] Run(Camera c,bool remap) {Remap=remap;Data=null;c.Render();return Data;}
 public static int[] RunFill(Camera c,int mode,int capacity) {
     Fill=true;FillMode=mode;FillCapacity=capacity;FillData=null;c.Render();Fill=false;return FillData;
 }
 public static float[] RunSpot(Camera c,bool all) {
     Spot=true;All=all; Data=null;c.Render();Spot=false;return Data;
 }
 public static float[] RunPoint(Camera c,bool all,bool edge) {
     Point=true;All=all;Edge=edge;Data=null;c.Render();Point=false;return Data;
 }
 public static float[] RunDirectional(Camera c,bool all) {
     Directional=true;All=all;Data=null;c.Render();Directional=false;return Data;
 }
 public static bool ExpiredPoint() {
     Matrix4x4 v,p;ShadowSplitData s;
     return LastCull.ComputePointShadowMatricesAndCullingPrimitives(0,CubemapFace.PositiveX,0,out v,out p,out s);
 }
 public static int ExpiredCount() {return LastCull.GetLightIndicesCount();}
 public static void ExpiredSubmit() {LastContext.Submit();}
}
