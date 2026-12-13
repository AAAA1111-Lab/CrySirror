// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine.Video;
using UnityEngine.Experimental.Video;
using UnityEngine.Experimental.Audio;
using Unity.Collections;

public static class AudioFrames {
    static AudioSampleProvider audio;
    static int events;
    static long last=-1;
    static void Picture(VideoPlayer source,long index) {
        events++;
        last=source.frame==index ? index : -2;
    }
    static uint managedCount, nativeCount, dropped, nativeDropped;
    static void Available(AudioSampleProvider sender, uint frames) {
        if (sender == audio && sender.availableSampleFrameCount == frames) managedCount += frames;
    }
    static void Native(IntPtr userData, uint id, uint frames) {
        if (id != audio.id) return;
        if (userData.ToInt32() == 7) nativeCount += frames;
        if (userData.ToInt32() == 8) nativeDropped += frames;
    }
    static void Overflow(AudioSampleProvider sender, uint frames) {
        if (sender == audio) dropped += frames;
    }
    public static void Configure(VideoPlayer video) {
        video.audioOutputMode = VideoAudioOutputMode.APIOnly;
        video.controlledAudioTrackCount = 1;
    }
    public static int Begin(VideoPlayer video) {
        if(video.audioTrackCount!=1 || video.GetAudioChannelCount(0)!=2)return 22;
#if UNITY_2019
        if(video.GetAudioSampleRate(0)!=8000)return 27;
#endif
        audio = video.GetAudioSampleProvider(0);
        if (!audio.valid || audio.owner != video || audio.trackIndex != 0) return 1;
        if (audio != video.GetAudioSampleProvider(0) || audio.id == 0) return 2;
        if (audio.channelCount != 2 || audio.sampleRate != 8000) return 3;
        if (audio.freeSampleFrameCount != audio.maxSampleFrameCount) return 4;
        video.frameReady+=Picture;
        video.sendFrameReadyEvents=true;
        audio.freeSampleFrameCountLowThreshold = audio.maxSampleFrameCount - 1;
        audio.enableSampleFramesAvailableEvents = true;
        audio.SetSampleFramesAvailableNativeHandler(Native, new IntPtr(7));
        audio.SetSampleFramesOverflowNativeHandler(Native, new IntPtr(8));
        audio.sampleFramesAvailable += Available;
        audio.sampleFramesOverflow += Overflow;
        return audio.enableSampleFramesAvailableEvents &&
            audio.freeSampleFrameCountLowThreshold == audio.maxSampleFrameCount - 1 ? 0 : 5;
    }
    public static int First() {
        if (audio.availableSampleFrameCount != 1 || managedCount != 0 || nativeCount != 0) return 6;
        return 0;
    }
    public static int Consume() {
        if (managedCount != 2 || nativeCount != 2 || audio.availableSampleFrameCount != 2) return 7;
        var buf = new NativeArray<float>(6, Allocator.Persistent);
        try {
            buf[4] = 123; buf[5] = 456;
            audio.enableSilencePadding = false;
            if (audio.ConsumeSampleFrames(buf) != 2) return 8;
            if (buf[0]!=0.25f || buf[1]!=-0.5f || buf[2]!=0.5f || buf[3]!=-0.25f) return 9;
            if (buf[4]!=123 || buf[5]!=456) return 10;
            audio.enableSilencePadding = true;
            if (!audio.enableSilencePadding || audio.ConsumeSampleFrames(buf) != 3) return 11;
            for(int i=0; i<6; ++i) if(buf[i]!=0) return 12;
        } finally { buf.Dispose(); }
        audio.ClearSampleFramesAvailableNativeHandler();
        audio.enableSampleFramesAvailableEvents = false;
        return 0;
    }
    public static int Full() {
        if(last!=2) return 37;
        if (audio.freeSampleFrameCount != 0 || audio.availableSampleFrameCount != audio.maxSampleFrameCount) return 13;
        if (dropped != 3 || nativeDropped != 3) return 14;
        if (managedCount != 2 || nativeCount != 2) return 15;
        audio.ClearSampleFramesOverflowNativeHandler();
        return 0;
    }
    public static int SeekTime(VideoPlayer video) {
        int before=events;
        video.time=0.5;
        if(last!=1 || events!=before+1) return 38;
        video.sendFrameReadyEvents=false;
        return video.frame==1 && audio.availableSampleFrameCount==0 ? 0 : 23;
    }
    public static int SeekStart(VideoPlayer video) {
        video.frame=0;
        if(last!=1) return 39;
        video.frameReady-=Picture;
        return video.time==0 && audio.availableSampleFrameCount==0 ? 0 : 24;
    }
    public static int FirstAgain() {
        var buf=new NativeArray<float>(2,Allocator.Persistent);
        try {
            return audio.availableSampleFrameCount==1 && audio.ConsumeSampleFrames(buf)==1 &&
                buf[0]==0.25f && buf[1]==-0.5f ? 0 : 25;
        } finally { buf.Dispose(); }
    }
    public static int SwitchOff(VideoPlayer video) {
        audio=video.GetAudioSampleProvider(0);
        video.audioOutputMode=VideoAudioOutputMode.None;
        return !audio.valid && video.isPrepared && video.audioTrackCount==0 ? 0 : 26;
    }
    public static int OpenFile(VideoPlayer video) {
        video.url="C:/game/pulse.mp4";
        Configure(video);
        video.Prepare();
        if(!video.isPrepared || video.audioTrackCount!=1) return 28;
        audio=video.GetAudioSampleProvider(0);
        if(!audio.valid || audio.channelCount!=2 || audio.sampleRate!=48000) return 29;
        video.Play();
        return video.isPlaying ? 0 : 30;
    }
    public static int ReadTone() {
        var buf=new NativeArray<float>(4096,Allocator.Persistent);
        try {
            if(audio.ConsumeSampleFrames(buf)!=2048) return 31;
            float energy=0;
            for(int i=0;i<4096;i++)energy+=buf[i]*buf[i];
            return energy>1 ? 0 : 32;
        } finally {buf.Dispose();}
    }
    public static int Rewind(VideoPlayer video) {
        video.time=0.4;
        if(video.frame!=2 || audio.availableSampleFrameCount!=0) return 33;
        video.time=0;
        if(video.frame!=0 || audio.availableSampleFrameCount!=0) return 34;
        return 0;
    }
    public static int Swap(VideoPlayer video) {
        video.audioOutputMode=VideoAudioOutputMode.None;
        if(audio.valid) return 35;
        video.audioOutputMode=VideoAudioOutputMode.APIOnly;
        audio=video.GetAudioSampleProvider(0);
        return audio.valid && audio.availableSampleFrameCount==0 ? 0 : 36;
    }
    public static int Finish(VideoPlayer video) {
        if (audio.availableSampleFrameCount != 0) return 16;
        var old = audio;
        var id = old.id;
        old.Dispose();
        audio = video.GetAudioSampleProvider(0);
        if (old.valid || audio == old || audio.id != id) return 17;
        video.Stop();
        if (audio.valid) return 18;
        audio.Dispose();
        return 0;
    }
    public static NativeArray<float> Samples() {
        var buf = new NativeArray<float>(3, Allocator.Persistent);
        buf[0]=0.25f; buf[1]=-0.5f; buf[2]=0.75f;
        return buf;
    }
    public static int ReadBack(AudioSampleProvider p, NativeArray<float> buf) {
        try {
            if (p.channelCount!=1 || p.sampleRate!=48000 || p.availableSampleFrameCount!=3) return 19;
            buf[0]=buf[1]=buf[2]=0;
            if(p.ConsumeSampleFrames(buf)!=3 || buf[0]!=0.25f || buf[1]!=-0.5f || buf[2]!=0.75f) return 20;
            p.Dispose();
            return p.valid ? 21 : 0;
        } finally { buf.Dispose(); }
    }
}
