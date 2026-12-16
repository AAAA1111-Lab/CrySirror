// SPDX-License-Identifier: MPL-2.0
// Run PoseOracle.Run() in the original 2017.4.24f1 player, batchmode/nographics.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using UnityEngine;

public static class PoseOracle {
    static bool started;
    public static void Run() {
        if(started)return;started=true;
        try {
            using (var o = new StreamWriter("original-avatar-build-optional-2017.txt")) {
                o.AutoFlush = true;
                o.WriteLine("unity="+Application.unityVersion);
                foreach(var variant in new[]{0,1,2,3}) Fixture(o,variant);
            }
        } catch(Exception e) { File.AppendAllText("original-avatar-build-optional-2017.txt",e.ToString()); }
        finally { Environment.Exit(0); }
    }
    static void Fixture(StreamWriter o,int v) {
                var root = new GameObject(v==0?"qa-root-A":"qa-root-B").transform;
                var bones = new Dictionary<HumanBodyBones,Transform>();
                Bone(bones, root, HumanBodyBones.Hips, v==0?0f:.04f, v==0?1f:1.25f, v==0?0f:-.03f);
                var hips=bones[HumanBodyBones.Hips];
                Bone(bones, hips, HumanBodyBones.Spine,0,v==0?.17f:.23f,0);
                Bone(bones, bones[HumanBodyBones.Spine], HumanBodyBones.Chest,0,.21f,0);
                Bone(bones, bones[HumanBodyBones.Chest], HumanBodyBones.UpperChest,0,.13f,0);
                Bone(bones, bones[HumanBodyBones.UpperChest], HumanBodyBones.Neck,0,.12f,0);
                Bone(bones, bones[HumanBodyBones.Neck], HumanBodyBones.Head,0,.13f,0);
                Limb(bones,false); Limb(bones,true);
                if(v==1) bones[HumanBodyBones.Head].localPosition=new Vector3(0,.17f,.02f);
                if(v==1){ bones[HumanBodyBones.Head].localScale=new Vector3(1.03f,0.95f,1.07f); root.localScale=new Vector3(1.2f,1.2f,1.2f); }

                if(v==1) {
                    bones[HumanBodyBones.Spine].localRotation=Quaternion.Euler(6,-13,3);
                    bones[HumanBodyBones.RightShoulder].localRotation=Quaternion.Euler(-3,8,11);
                    bones[HumanBodyBones.LeftUpperArm].localPosition+=new Vector3(0,.03f,-.02f);
                }
                // Retain the same live surface proportions while closing
                // the reduced chain; these are real independently authored rigs.
                if(v==0 || v==1 || v==3) Drop(bones,HumanBodyBones.UpperChest);
                if(v==1 || v==3) Drop(bones,HumanBodyBones.Neck);
                if(v==2 || v==3) {
                    Drop(bones,HumanBodyBones.LeftShoulder);
                    Drop(bones,HumanBodyBones.RightShoulder);
                }
                if(v==3) {
                    Drop(bones,HumanBodyBones.Chest);
                    Drop(bones,HumanBodyBones.LeftToes);
                    Drop(bones,HumanBodyBones.RightToes);
                }
                var sk=new List<SkeletonBone>();
                sk.Add(Sk(root));
                foreach(var t in bones.Values) sk.Add(Sk(t));
                var extra=new GameObject("qa-decoration").transform;
                extra.SetParent(bones[v==0?HumanBodyBones.Spine:HumanBodyBones.LeftHand],false);
                extra.localPosition=new Vector3(.1f,.13f,-.4f);
                extra.localRotation=Quaternion.Euler(11,37,55);
                sk.Add(Sk(extra));
                var extra2=new GameObject("qa-extra2").transform;
                extra2.SetParent(bones[v==0?HumanBodyBones.RightHand:HumanBodyBones.Hips],false);
                extra2.localPosition=new Vector3(.51f,-.17f,.2f);
                sk.Add(Sk(extra2));
                var human=new List<HumanBone>();
                foreach(var kv in bones) {
                    var hb=new HumanBone();
                    hb.boneName=kv.Value.name;
                    hb.humanName=HumanTrait.BoneName[(int)kv.Key];
                    hb.limit.useDefaultValues=true;
                    if(kv.Key==HumanBodyBones.LeftUpperArm || kv.Key==HumanBodyBones.RightLowerLeg ||
                       kv.Key==HumanBodyBones.Spine) {
                       var l=hb.limit;
                       l.useDefaultValues=false;
                       l.min=new Vector3(-83f,-39f,-45f); l.max=new Vector3(39f,98f,65f);
                       var length=kv.Value.childCount==0 ? .4f : kv.Value.GetChild(0).localPosition.magnitude;
                       l.axisLength=length;
                       hb.limit=l;
                    }
                    human.Add(hb);
                }
                var desc=new HumanDescription();
                desc.human=human.ToArray(); desc.skeleton=sk.ToArray();
                desc.upperArmTwist=.5f; desc.lowerArmTwist=.5f;
                desc.upperLegTwist=.5f; desc.lowerLegTwist=.5f;
                desc.armStretch=.05f; desc.legStretch=.05f; desc.feetSpacing=0;
                o.WriteLine("build "+v);
                var nodes=root.GetComponentsInChildren<Transform>(true);
                if(v==2){ var s=desc.skeleton; s[1].position.y+=.25f; s[1].rotation=Quaternion.Euler(14,9,4); desc.skeleton=s; }
                if(v==3){ var s=desc.skeleton; for(int i=1,j=s.Length-1;i<j;i++,j--){var k=s[i];s[i]=s[j];s[j]=k;} desc.skeleton=s; }
                if(v==4){ desc.human=desc.human.Where(x=>x.humanName!="Hips").ToArray(); }
                if(v==5){ desc.skeleton=new SkeletonBone[0]; }
                if(v==6){ desc.human=desc.human.Concat(new[]{desc.human[0]}).ToArray(); }
                if(v==7){ var x=desc.human;x[0].boneName="absent-hip-transform";desc.human=x; }
                foreach(var hb in desc.human)o.WriteLine("roleMap "+hb.humanName+" "+hb.boneName);
                foreach(var t in nodes)o.WriteLine("inputNode "+Array.IndexOf(nodes,t)+" "+Array.IndexOf(nodes,t.parent)+" "+t.name+" "+TR(t));
                foreach(var t in desc.skeleton)o.WriteLine("describedNode "+t.name+" "+t.position.x+" "+t.position.y+" "+t.position.z+" "+t.rotation.x+" "+t.rotation.y+" "+t.rotation.z+" "+t.rotation.w+" "+t.scale.x+" "+t.scale.y+" "+t.scale.z);
                var avatar=AvatarBuilder.BuildHumanAvatar(root.gameObject,desc);
                o.WriteLine("avatar="+(avatar==null?"null":avatar.isValid+"/"+avatar.isHuman));
        if(avatar!=null) o.WriteLine("name "+avatar.name);
        if(avatar!=null && avatar.isValid && avatar.isHuman){
            using(var h=new HumanPoseHandler(avatar,root)){
                var p=new HumanPose();
                h.GetHumanPose(ref p);
                o.WriteLine("body "+string.Join(" ",new[]{p.bodyPosition.x,p.bodyPosition.y,p.bodyPosition.z,p.bodyRotation.x,p.bodyRotation.y,p.bodyRotation.z,p.bodyRotation.w}.Select(F).ToArray()));
                o.WriteLine("muscles "+string.Join(" ",p.muscles.Select(F).ToArray()));
                // Different body/angles ensure this is neither a neutral
                // pose getter alias nor a no-op transform update.
                p.bodyPosition=new Vector3(.027f+v*.015f,.82f,-.22f);
                p.bodyRotation=Quaternion.Euler(4f,-7f*(v+1),11f);
                for(int i=0;i<p.muscles.Length;i++)p.muscles[i]=(((i*19)%37)-18)*.014f;
                o.WriteLine("setBody "+string.Join(" ",new[]{p.bodyPosition.x,p.bodyPosition.y,p.bodyPosition.z,p.bodyRotation.x,p.bodyRotation.y,p.bodyRotation.z,p.bodyRotation.w}.Select(F).ToArray()));
                h.SetHumanPose(ref p);
                for (int i=0;i<nodes.Length;i++) o.WriteLine("setLive "+i+" "+TR(nodes[i]));

            }
        }
    }
    static string TR(Transform t) {
        Vector3 u=t.localPosition, s=t.localScale, g=t.position; Quaternion q=t.localRotation;
        return string.Join(" ",new[]{u.x,u.y,u.z,q.x,q.y,q.z,q.w,s.x,s.y,s.z,g.x,g.y,g.z}.Select(F).ToArray());
    }
    static void Drop(Dictionary<HumanBodyBones,Transform> bones,HumanBodyBones role) {
        Transform t=bones[role];
        while(t.childCount>0)t.GetChild(0).SetParent(t.parent,true);
        bones.Remove(role);
        UnityEngine.Object.DestroyImmediate(t.gameObject);
    }
    static SkeletonBone Sk(Transform t) {
        return new SkeletonBone{name=t.name,position=t.localPosition,rotation=t.localRotation,scale=t.localScale};
    }
    static void Limb(Dictionary<HumanBodyBones,Transform> b,bool right) {
        var s=right?.15f:-.15f;
        var hip=right?HumanBodyBones.RightUpperLeg:HumanBodyBones.LeftUpperLeg;
        var shin=right?HumanBodyBones.RightLowerLeg:HumanBodyBones.LeftLowerLeg;
        var foot=right?HumanBodyBones.RightFoot:HumanBodyBones.LeftFoot;
        var toe=right?HumanBodyBones.RightToes:HumanBodyBones.LeftToes;
        var shoulder=right?HumanBodyBones.RightShoulder:HumanBodyBones.LeftShoulder;
        var upper=right?HumanBodyBones.RightUpperArm:HumanBodyBones.LeftUpperArm;
        var lower=right?HumanBodyBones.RightLowerArm:HumanBodyBones.LeftLowerArm;
        var palm=right?HumanBodyBones.RightHand:HumanBodyBones.LeftHand;
        Bone(b,b[HumanBodyBones.Hips],hip,s,-.06f,0);
        Bone(b,b[hip],shin,0,-.44f,.01f);
        Bone(b,b[shin],foot,0,-.41f,-.01f);
        Bone(b,b[foot],toe,0,-.045f,.13f);
        Bone(b,b[HumanBodyBones.UpperChest],shoulder,s,.04f,0);
        Bone(b,b[shoulder],upper,s*.56f,0,0);
        Bone(b,b[upper],lower,s*2.05f,0,0);
        Bone(b,b[lower],palm,s*1.65f,0,0);
    }
    static void Bone(Dictionary<HumanBodyBones,Transform> b,Transform parent,HumanBodyBones id,float x,float y,float z) {
        var t=new GameObject("qa_"+id).transform;
        t.SetParent(parent,false); t.localPosition=new Vector3(x,y,z);
        b[id]=t;
    }
    static string F(float x) { return x.ToString("R",CultureInfo.InvariantCulture); }
    static string FmtV(Vector3 v) { return string.Join(",",new float[]{v.x,v.y,v.z}.Select(F).ToArray()); }
    static string FmtQ(Quaternion q) { return string.Join(",",new float[]{q.x,q.y,q.z,q.w}.Select(F).ToArray()); }
    static void Sample(StreamWriter o,string tag,HumanPoseHandler h,Transform root,Dictionary<HumanBodyBones,Transform> b) {
        var p=new HumanPose(); h.GetHumanPose(ref p);
        var hips=b[HumanBodyBones.Hips];
        o.WriteLine(tag+" "+FmtV(p.bodyPosition)+" "+FmtQ(p.bodyRotation)+" root="+FmtV(root.position)+" hips="+FmtV(hips.position)+"/"+FmtQ(hips.rotation)+" muscles="+string.Join(",",p.muscles.Select(F).ToArray()));
    }
    static void Dump(StreamWriter o,string tag,Dictionary<HumanBodyBones,Transform> b) {
        foreach(var kv in b) o.WriteLine(tag+" "+(int)kv.Key+" "+FmtV(kv.Value.localPosition)+" "+FmtQ(kv.Value.localRotation));
    }
}
