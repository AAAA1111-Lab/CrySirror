// ORIGINAL TEST DOUBLE. This is NOT UnityEngine and cannot run real Unity games.
// It provides a few similarly shaped managed APIs solely to exercise host bridges.
using System;
using System.Collections;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace UnityEngine
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Vector3
    {
        public float x, y, z;
        public Vector3(float x, float y, float z) { this.x = x; this.y = y; this.z = z; }
        public static Vector3 operator +(Vector3 a, Vector3 b) { return new Vector3(a.x + b.x, a.y + b.y, a.z + b.z); }
    }
    public class Object { public readonly int NativeId; public Object(int id) { NativeId = id; } }
    public class Transform : Object
    {
        public Transform(int id) : base(id) { }
        public Vector3 position
        {
            get { Vector3 p; Bridge.GetPosition(this, out p); return p; }
            set { Bridge.SetPosition(this, ref value); }
        }
    }
    public class MonoBehaviour : Object
    {
        private readonly Transform target;
        public MonoBehaviour() : base(1) { target = new Transform(1); }
        public Transform transform { get { return target; } }
    }
    public sealed class WaitForSeconds { public readonly float Seconds; public WaitForSeconds(float seconds) { Seconds = seconds; } }
    public static class Time { public static float deltaTime { get { return Bridge.DeltaTime(); } } }
    public static class Bridge
    {
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern void Reset();
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern void Record(int n);
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern int Sum();
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern float DeltaTime();
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern void GetPosition(Transform t, out Vector3 p);
        [MethodImpl(MethodImplOptions.InternalCall)] public static extern void SetPosition(Transform t, ref Vector3 p);
    }
}
