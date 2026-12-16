using System;using System.IO;using System.Globalization;using UnityEngine;using UnityEngine.Experimental.Rendering;using UnityEngine.Rendering;
class FixturePipeline : RenderPipeline {
 static void M(string label, Matrix4x4 m){var a=new string[16];for(int i=0;i<16;i++)a[i]=PoseOracle.F(m[i]);PoseOracle.O(label+" "+String.Join(" ",a));}
 static void V(string label, Vector4 x) {PoseOracle.O(label+" "+PoseOracle.F(x.x)+" "+PoseOracle.F(x.y)+" "+PoseOracle.F(x.z)+" "+PoseOracle.F(x.w));}
 static void Check(CullResults r,int i) {
    foreach(int f in (PoseOracle.label=="edges"?new[]{-1,0,4,6}:new[]{0,1,2,3,4,5}))foreach(float bias in (PoseOracle.label=="edges"?new[]{-90f,-89f,89f,90f}:new[]{0f,3f,-5f})) {
     Matrix4x4 v=Matrix4x4.identity,p=Matrix4x4.identity;ShadowSplitData s=new ShadowSplitData();
     s.cullingPlaneCount=1;s.SetCullingPlane(0,new Plane(Vector3.up,37));s.cullingSphere=new Vector4(1,2,3,4);
     bool ok=r.ComputePointShadowMatricesAndCullingPrimitives(i,(CubemapFace)f,bias,out v,out p,out s);
     PoseOracle.O("point "+i+" "+f+" "+bias+" "+ok+" "+s.cullingPlaneCount);M("view",v);M("proj",p);V("sphere",s.cullingSphere);
     for(int k=0;k<s.cullingPlaneCount;k++){var a=s.GetCullingPlane(k);V("plane",new Vector4(a.normal.x,a.normal.y,a.normal.z,a.distance));}
    }
 }
 public override void Render(ScriptableRenderContext ctx,Camera[] cams){
  base.Render(ctx,cams);
  foreach(var c in cams){
   if(c.name!="CullingFixtureCamera")continue;
   CullResults r;
   bool ok=CullResults.Cull(c,ctx,out r);PoseOracle.O("case "+PoseOracle.label+" "+ok);
   if(ok){
    PoseOracle.O("count "+r.GetLightIndicesCount());
    foreach(var l in r.visibleLights) {
      if ((PoseOracle.label=="wrongKind") || l.lightType==LightType.Point)Check(r,r.visibleLights.IndexOf(l));
    }
    foreach(var l in r.visibleLights)
    {var q=l.screenRect;var col=l.finalColor;PoseOracle.O("light "+l.light.name+" "+l.lightType+" "+(int)l.flags+" "+PoseOracle.F(q.x)+" "+PoseOracle.F(q.y)+" "+PoseOracle.F(q.width)+" "+PoseOracle.F(q.height)+" "+PoseOracle.F(l.range)+" "+PoseOracle.F(l.spotAngle)+" "+PoseOracle.F(col.r)+" "+PoseOracle.F(col.g)+" "+PoseOracle.F(col.b)+" "+PoseOracle.F(col.a));}
    for(int i=0;i<r.visibleLights.Count;i++){Bounds b;PoseOracle.O("bound "+i+" "+r.GetShadowCasterBounds(i,out b)+" "+b);}
    if(PoseOracle.label=="map"){
     r.SetLightIndexMap(new[]{-1,4,-1});PoseOracle.O("count remap "+r.GetLightIndicesCount());
     PoseOracle.O("map "+String.Join(",",Array.ConvertAll(r.GetLightIndexMap(),x=>x.ToString())));
    }
   }
   ctx.Submit();
  }
 }
}
class FixtureAsset : RenderPipelineAsset {
 protected override IRenderPipeline InternalCreatePipeline(){return new FixturePipeline();}
}
public static class PoseOracle {
 public static string label;
 public static string F(float f){return f.ToString("R",CultureInfo.InvariantCulture);}
 public static void O(string s){File.AppendAllText("original-srp-point.txt",s+"\n");}
 static Light L(string name,LightType t,Vector3 p,float range=2f,LightShadows shadow=LightShadows.Hard,int lay=28) {
  var g=new GameObject(name); g.layer=lay;g.transform.position=p;var l=g.AddComponent<Light>();l.type=t;l.range=range;l.shadows=shadow;l.cullingMask=1<<28;
  l.color=new Color(.2f,.4f,1f,.7f);l.intensity=2;
  return l;
 }
 static void R(Camera c,string n){label=n;c.Render();}
 public static void Run() { try {
  File.WriteAllText("original-srp-point.txt","");
  foreach(var l in UnityEngine.Object.FindObjectsOfType<Light>())l.enabled=false;
  var cg=new GameObject("CullingFixtureCamera");var c=cg.AddComponent<Camera>();c.cullingMask=1<<28;
  GraphicsSettings.renderPipelineAsset=ScriptableObject.CreateInstance<FixtureAsset>();
  var d=L("dirA",LightType.Directional,Vector3.zero);var p=L("pointA",LightType.Point,new Vector3(2,0,8),1);
  var s=L("spotA",LightType.Spot,new Vector3(0,0,1),9);
  var p2=L("pointB",LightType.Point,new Vector3(-3,1,13),2);
  var d2=L("dirB",LightType.Directional,Vector3.zero);d2.intensity=1;
  var s2=L("spotB",LightType.Spot,new Vector3(-1,1,4),3);s2.spotAngle=45;
  var excluded=L("wrongLayer",LightType.Point,Vector3.forward*3,1,LightShadows.Hard,27);
  var affects=L("wrongMask",LightType.Point,Vector3.forward*9,1);affects.cullingMask=1<<19;
  var cube=GameObject.CreatePrimitive(PrimitiveType.Cube);cube.transform.position=new Vector3(0,0,5);cube.layer=28;
  R(c,"baseline");
  s.transform.rotation=Quaternion.Euler(0,179,0);R(c,"spotBackward");
  p.transform.position=new Vector3(.4f,.2f,.4f);R(c,"nearSphere");
  c.farClipPlane=10;R(c,"farSphere");
  c.orthographic=true;c.orthographicSize=5;R(c,"orthographic");
  c.orthographic=false;c.farClipPlane=1000;
  d2.enabled=false;p2.enabled=false;s2.enabled=false;affects.enabled=false;excluded.enabled=false;s.transform.rotation=Quaternion.identity;p.transform.position=new Vector3(2,0,8);p.range=6;
  R(c,"map");
  p.shadowNearPlane=.6f; R(c,"near");
  p.transform.rotation=Quaternion.Euler(17,31,49);p.transform.localScale=new Vector3(2,3,9);R(c,"pointRotated");
  p.range=1; p.shadowNearPlane=.001f;R(c,"nearClampSmall");
  p.range=30;R(c,"nearClampLarge");
  p.range=2;p.shadowNearPlane=5;R(c,"invertedClips");R(c,"edges");p.range=6;p.shadowNearPlane=.6f;
  p.transform.rotation=Quaternion.identity;p.transform.localScale=Vector3.one;
  s.transform.rotation=Quaternion.Euler(12,18,30); s.transform.position=new Vector3(-1,1,1);s.spotAngle=64f;R(c,"rotated");
  p.shadows=LightShadows.None; R(c,"noShadows"); p.shadows=LightShadows.Hard;
  s.range=.1f;R(c,"shortRange");s.range=9;
  s.transform.rotation=Quaternion.identity;s.transform.position=new Vector3(0,0,1);s.spotAngle=30;
  cube.GetComponent<MeshRenderer>().shadowCastingMode=ShadowCastingMode.Off;R(c,"noCaster");
  R(c,"wrongKind");
  c.transform.position=new Vector3(0,0,-10); c.farClipPlane=100;
  var sd=QualitySettings.shadowDistance;QualitySettings.shadowDistance=3;R(c,"shadowDist");
  QualitySettings.shadowDistance=sd;c.transform.position=Vector3.zero;c.farClipPlane=1000;
  var sh=QualitySettings.shadows; QualitySettings.shadows=ShadowQuality.Disable;R(c,"qualityOff"); QualitySettings.shadows=sh;
  s.shadowNearPlane=.001f; R(c,"nearMin");
  s.shadowNearPlane=5; s.range=2; s.transform.position=new Vector3(0,0,3);R(c,"nearLong");
  p.shadowNearPlane=.6f;s.range=9;s.transform.position=new Vector3(0,0,1);
  cube.GetComponent<MeshRenderer>().shadowCastingMode=ShadowCastingMode.On;
  cube.transform.position=new Vector3(10,0,5);R(c,"outsideCaster");
  c.rect=new Rect(0,0,0,0);R(c,"invalidRect");
 } catch(Exception e){O("error "+e);}finally{Environment.Exit(0);}}
}
