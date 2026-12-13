// SPDX-License-Identifier: MPL-2.0
using UnityEngine;
using UnityEngine.Audio;
#if LEGACY
using UnityEngine.Collections;
#else
using Unity.Collections;
#endif

public static class MixerStates {
    static AudioMixer mixer;
    static AudioMixerSnapshot normal, quiet;
    public static int Begin(AudioMixer m, AudioSource source) {
        mixer=m;
        var selection=m.FindMatchingGroups("Master/Music");
        if(selection.Length != 1 || m.FindMatchingGroups("").Length != 2) return 1;
        var music=selection[0];
        if (music.name!="Music" || music.audioMixer!=m) return 2;
        normal=m.FindSnapshot("Normal");
        quiet=m.FindSnapshot("Quiet");
        if (normal==null || quiet==null || quiet.audioMixer!=m || m.FindSnapshot("missing")!=null) return 3;
        float p;
        if (m.GetFloat("Missing",out p) || m.SetFloat("Missing",5) || m.ClearFloat("Missing")) return 4;
        if (!m.GetFloat("Volume",out p) || p!=0) return 5;
        source.outputAudioMixerGroup=music;
        if(source.outputAudioMixerGroup!=music)return 6;
        source.clip=AudioClip.Create("tone",64,1,48000,false);
        var pcm = new float[64];
        for(int i=0;i<64;i++) pcm[i]=0.5f;
        if(!source.clip.SetData(pcm,0))return 13;
        source.loop=true;
        source.Play();
        quiet.TransitionTo(2);
        return 0;
    }
    public static int Half(){
        float v;
        if(!mixer.GetFloat("Volume",out v) || v!=-10) return 7;
        if(!mixer.SetFloat("Volume",-3) || !mixer.GetFloat("Volume",out v) || v!=-3) return 8;
        mixer.updateMode=AudioMixerUpdateMode.UnscaledTime;
        return mixer.updateMode==AudioMixerUpdateMode.UnscaledTime ? 0 : 9;
    }
    public static int End(){
        float v;
        if(!mixer.GetFloat("Volume",out v) || v!=-3) return 10;
        if(!mixer.ClearFloat("Volume") || !mixer.GetFloat("Volume",out v) || v!=-20) return 11;
        mixer.TransitionToSnapshots(new[]{normal,quiet},new[]{0.75f,0.25f},0);
        if(!mixer.GetFloat("Volume",out v) || v!=-5) return 12;
        return 0;
    }

    public static int StartRecording(AudioSource source) {
        if(!AudioRenderer.Start() || AudioRenderer.Start()) return 14;
        if(AudioRenderer.GetSampleCountForCaptureFrame()!=0) return 15;
        source.Play();
        return 0;
    }
    public static NativeArray<float> Buffer() {
        return new NativeArray<float>(32, Allocator.Persistent);
    }
    public static int Record(NativeArray<float> sink) {
        if(AudioRenderer.GetSampleCountForCaptureFrame()!=16)return 16;
        var shortBuf=new NativeArray<float>(8,Allocator.Persistent);
        var dst=Buffer();
        try {
            shortBuf[0]=123;
            if(AudioRenderer.Render(shortBuf) || shortBuf[0]!=123) return 17;
            if(!AudioRenderer.Render(dst)) return 18;
            if(AudioRenderer.GetSampleCountForCaptureFrame()!=0)return 19;
            for(int i=0;i<32;i++) {
                if(dst[i]!=0) return 20;
                if(sink[i]<0.01f || sink[i]>0.51f) return 21;
            }
        } finally {dst.Dispose();shortBuf.Dispose();sink.Dispose();}
        return 0;
    }
    public static int SecondFrame() {
        var dst=Buffer();
        try {
            if(!AudioRenderer.Render(dst))return 22;
            if(dst[0]<0.01f || dst[1]!=dst[0])return 23;
        } finally {dst.Dispose();}
        return AudioRenderer.Stop() && !AudioRenderer.Stop() ? 0 : 24;
    }
}
