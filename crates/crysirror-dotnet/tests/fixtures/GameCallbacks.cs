// SPDX-License-Identifier: MPL-2.0
using System;
using System.Runtime.InteropServices;

public delegate int Map(int value);
public delegate int Other(int value);

public static class GameCallbacks {
    static int Triple(int value) { return value * 3; }
    static readonly Map kept = Triple;
    public static int RoundTrip(int value) {
        IntPtr p = Marshal.GetFunctionPointerForDelegate<Map>(kept);
        IntPtr q = Marshal.GetFunctionPointerForDelegate((Delegate)kept);
        var a = (Map)Marshal.GetDelegateForFunctionPointer(q, typeof(Map));
        var b = Marshal.GetDelegateForFunctionPointer<Map>(p);
        return (p==q && object.ReferenceEquals(kept,a) && object.ReferenceEquals(kept,b))
            ? a(value)+b(value+1) : -1;
    }
    sealed class Accumulator {
        public int total;
        public int Add(int x) { return total += x; }
        public int Read(int x) { return 10*total + x; }
    }
    public static int Multicast(int x) {
        var receiver = new Accumulator();
        Map fn = receiver.Add;
        fn += receiver.Read;
        var p = Marshal.GetFunctionPointerForDelegate(fn);
        var restored = Marshal.GetDelegateForFunctionPointer<Map>(p);
        int result = restored(x+1);
        if(!object.ReferenceEquals(fn, restored)) return -1;
        return result+restored(x);
    }
    public static int Generic(int x) {
        try {
            Func<int,int> invalid=Triple;
            Marshal.GetFunctionPointerForDelegate(invalid);
        } catch(ArgumentException) { return x+17; }
        return -1;
    }
    public static IntPtr Temporary() {
        return Marshal.GetFunctionPointerForDelegate(new Map(Triple));
    }
    public static int InvokeHost(IntPtr p, int input) {
        var fn=(Map)Marshal.GetDelegateForFunctionPointer(p,typeof(Map));
        return Marshal.GetFunctionPointerForDelegate(fn)==p ? fn(input) : -1;
    }
    public static int RejectType(IntPtr p) {
        try { return Marshal.GetDelegateForFunctionPointer<Other>(p)(1); }
        catch (InvalidCastException) { return 8; }
    }
    public static int Nulls(int i) {
        try {
            switch(i) {
                case 0: Marshal.GetFunctionPointerForDelegate((Delegate)null); break;
                case 1: Marshal.GetDelegateForFunctionPointer<Map>(IntPtr.Zero); break;
                case 2: Marshal.GetDelegateForFunctionPointer(new IntPtr(1),null); break;
                case 3: Marshal.GetDelegateForFunctionPointer(new IntPtr(1),typeof(string)); break;
            }
        } catch (ArgumentNullException) { return 4; }
          catch (ArgumentException) { return 5; }
        return -1;
    }
    public static void Main() {
        for(int i=0;i<4;i++)Console.WriteLine(RoundTrip(i)+" "+Nulls(i)+" "+Multicast(i)+" "+Generic(i));
    }
}
