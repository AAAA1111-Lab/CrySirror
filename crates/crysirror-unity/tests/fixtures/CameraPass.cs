// SPDX-License-Identifier: MPL-2.0
// Minimal managed declarations for the Rust camera pass harness. No player files.
using System;
using System.Runtime.CompilerServices;
namespace UnityEngine {
    public class Object { public IntPtr m_CachedPtr; }
    public class GameObject : Object {}
    public class Component : Object {}
    public class Transform : Component {}
    public class MeshFilter : Component {}
    public class ReflectionProbe : Component {}
    public class Renderer : Component {
        [MethodImpl(MethodImplOptions.InternalCall)]
        public extern void GetClosestReflectionProbesInternal(
            System.Collections.Generic.List<Rendering.ReflectionProbeBlendInfo> result);
        public float Weight(ReflectionProbe first) {
            var result = new System.Collections.Generic.List<Rendering.ReflectionProbeBlendInfo>();
            GetClosestReflectionProbesInternal(result);
            if (result.Count != 2) return -result.Count;
            if (result[0].probe != first) return -3;
            return result[0].weight;
        }
    }
    public class MeshRenderer : Renderer {}
    public class Material : Object {}
    public class Mesh : Object {}
    public class RenderTexture : Object {}
    public class Camera : Component {
        public static extern Camera current { [MethodImpl(MethodImplOptions.InternalCall)] get; }
        [MethodImpl(MethodImplOptions.InternalCall)] public extern void Render();
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern void SetupCurrent(Camera camera);
    }
    public class Probe : Component {
        public Camera seen;
        public int order;
        void OnPreCull() { order = 1; }
        void OnWillRenderObject() { seen = Camera.current; order = order * 10 + 2; }
        void OnPreRender() { order = order * 10 + 3; }
        void OnRenderObject() { order = order * 10 + 4; }
        void OnPostRender() { order = order * 10 + 5; }
    }
}

namespace UnityEngine {
    public struct Color { public float r,g,b,a; }
    public class Cubemap : Object {
        [MethodImpl(MethodImplOptions.InternalCall)]
        public static extern void Internal_Create(Cubemap self,int size,int format,bool mipmap,bool linear);
        [MethodImpl(MethodImplOptions.InternalCall)]
        public extern void SetPixelImpl_Injected(int face,int x,int y,ref Color color);
        [MethodImpl(MethodImplOptions.InternalCall)]
        public extern void Apply(bool mipmap,bool release);
        public void Fill(float r,float g) {
            Color c = new Color {r=r,g=g,a=1};
            for (int face=0;face<6;face++) SetPixelImpl_Injected(face,0,0,ref c);
            Apply(false,false);
        }
    }
    public static class DynamicGI {
        [MethodImpl(MethodImplOptions.InternalCall)]
        public static extern void UpdateEnvironment();
    }
    public static class Shader {
        [MethodImpl(MethodImplOptions.InternalCall)]
        public static extern void SetGlobalRenderTextureImpl(int key,RenderTexture target,int element);
        [MethodImpl(MethodImplOptions.InternalCall)]
        public static extern void SetGlobalFloatArrayImpl(int key,float[] values,int count);
        public static void Feed(int rtKey, RenderTexture target, int waveKey) {
            SetGlobalRenderTextureImpl(rtKey,target,0);
            SetGlobalFloatArrayImpl(waveKey,new float[]{2,3},2);
            SetGlobalFloatArrayImpl(waveKey,new float[]{4},1);
        }
    }
}

namespace UnityEngine.Rendering {
    public struct ReflectionProbeBlendInfo {
        public UnityEngine.ReflectionProbe probe;
        public float weight;
    }
}
