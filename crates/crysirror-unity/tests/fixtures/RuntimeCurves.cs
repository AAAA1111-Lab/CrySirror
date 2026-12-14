// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

public static class RuntimeCurves {
    static AnimationCurve Line(float a,float b) {
        return new AnimationCurve(new Keyframe(0,a,0,b-a),new Keyframe(1,b,b-a,0));
    }
    public static int Run(GameObject go,Transform child) {
        var clip=new AnimationClip();
        clip.legacy=true;
        var type=typeof(Transform);
        var source=Line(2,8);
        clip.SetCurve("",type,"localPosition.x",source);
        clip.SetCurve("Leaf",type,"localScale.z",Line(1,5));
        source.AddKey(.5f,50);
        if (clip.length!=1 || clip.empty) return 1;
        var animation=(Animation)go.AddComponent(typeof(Animation));
        animation.AddClip(clip,"Whole");
        animation.AddClip(clip,"Slice",15,45);
        if(animation["Whole"].length!=1 || animation["Slice"].length!=.5f) return 8;
        clip.SampleAnimation(go,.5f);
        if (go.transform.localPosition.x!=5 || go.transform.localPosition.y!=0) return 2;
        if (child.localScale.z!=3 || child.localScale.x!=1) return 3;
        clip.SetCurve("",type,"localPosition.x",Line(10,14));
        clip.SetCurve("Leaf",type,"localScale.z",null);
        child.localScale=new Vector3(2,3,4);
        clip.SampleAnimation(go,.25f);
        if(go.transform.localPosition.x!=11 || child.localScale.z!=4) return 4;
        clip.SetCurve("Leaf",type,"localRotation.x",Line(0,0));
        clip.SetCurve("Leaf",type,"localRotation.y",Line(0,0));
        clip.SetCurve("Leaf",type,"localRotation.z",Line(0,0));
        clip.SetCurve("Leaf",type,"localRotation.w",Line(1,-1));
        clip.EnsureQuaternionContinuity();
        clip.SampleAnimation(go,.75f);
        if(child.localRotation.w!=1 || go.transform.localPosition.x!=13) return 5;
        clip.ClearCurves();
        if (!clip.empty || clip.length!=0) return 6;
        if(animation["Whole"].length!=0 || animation["Slice"].length!=0) return 9;
        clip.SampleAnimation(go,.25f);
        if(go.transform.localPosition.x!=13) return 7;
        clip.SetCurve("",type,"localPosition.y",Line(2,4));
        if(animation["Whole"].length!=1 || animation["Slice"].length!=.5f) return 10;
        return 0;
    }
}
