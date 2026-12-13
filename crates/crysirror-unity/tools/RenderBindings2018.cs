// SPDX-License-Identifier: MPL-2.0
// Compile against the installed 2018.2 player modules only.
using UnityEngine;
using UnityEngine.Experimental.Rendering;
using UnityEngine.Experimental.U2D;
public static class RenderBindings2018 {
    public static int Shape() {
        var mesh = new Mesh();
        var points = new ShapeControlPoint[4];
        var meta = new SpriteShapeMetaData[4];
        for(int i=0;i<4;i++){
            points[i].position = new Vector3(i==1||i==2?2:0,i>=2?1:0,0);
            meta[i].height = 1;
        }
        var p = new SpriteShapeParameters { transform = Matrix4x4.identity, fillScale = 1,
            fillTexture = new Texture2D(4,4), carpet = true, splineDetail = 4 };
        var result = SpriteShapeUtility.Generate(mesh,p,points,meta,new AngleRangeInfo[0],new Sprite[0],new Sprite[0]);
        if (result.Length!=1 || mesh.vertexCount!=4 || mesh.triangles.Length!=6) return 1;
        if (mesh.bounds.size.x!=2 || mesh.bounds.size.y!=1) return 2;
        return 0;
    }
    public static int CameraSettings() {
        var go = new GameObject("QA");
        var cam = go.AddComponent<Camera>();
        cam.cullingMask = 0x12;
        cam.transform.position = new Vector3(3, 4, 5);
        ScriptableCullingParameters p;
        if (!CullResults.GetCullingParameters(cam, out p)) return 1;
        if (p.cullingMask != 0x12 || p.cullingPlaneCount != 6) return 2;
        var d = new DrawRendererSettings(cam, new ShaderPassName("ForwardBase"));
        if (d.sorting.cameraPosition.z!=5) return 3;
        var sun=new GameObject("Sun");sun.layer=1;sun.AddComponent<Light>().type=LightType.Directional;
        var c=CullResults.Cull(ref p,default(ScriptableRenderContext));
        if(c.visibleLights.Count!=1)return 4; var list=c.GetLightIndexMap();if(list.Length!=1||list[0]!=0)return 5;
        c.SetLightIndexMap(new int[]{-1}); if(c.GetLightIndexMap()[0]!=-1)return 6;
        return 0;
    }
    public static int GenericAvatar() {
        var go = new GameObject("QA");
        var avatar = AvatarBuilder.BuildGenericAvatar(go, "");
        if (!avatar.isValid || avatar.isHuman) return 1;
        if (AvatarBuilder.BuildGenericAvatar(go, "not-a-node").isValid) return 2;
        return 0;
    }
    public static int Wheel() {
        var go = new GameObject("Car");
        var wheel = go.AddComponent<WheelCollider>();
        wheel.suspensionDistance=0.5f;
        wheel.steerAngle=90;
        wheel.ConfigureVehicleSubsteps(3,4,2);
        Vector3 p;Quaternion q;
        wheel.GetWorldPose(out p,out q);
        WheelHit h;
        if(wheel.GetGroundHit(out h))return 1;
        if(System.Math.Abs(p.y + 0.5f)>1e-6f || (q*Vector3.forward).x<0.99f)return 2;
        return 0;
    }
}
