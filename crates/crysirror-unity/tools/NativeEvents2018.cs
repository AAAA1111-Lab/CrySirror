// SPDX-License-Identifier: MPL-2.0
// Synthetic callback harness. References only the 2018.2 framework.
using UnityEngineInternal.Input;
using System;
using System.Runtime.InteropServices;

public static class NativeEvents2018 {
    static int device;
    static void Discovered(int id, string descriptor) {
        if (descriptor != null && descriptor.Length > 0) device = id;
    }
    public static int Device() { return device; }
    static int before, after, count, first, second, firstId, secondId;
    public static void Enqueue(IntPtr ptr) { NativeInputSystem.QueueInputEvent(ptr); }
    public static void Listen() {
        NativeInputSystem.onDeviceDiscovered = Discovered;
        NativeInputSystem.onBeforeUpdate = Before;
        NativeInputSystem.onUpdate = After;
        NativeInputSystem.SetUpdateMask(NativeInputUpdateType.Dynamic);
    }
    static void Before(NativeInputUpdateType mode) {
        before = (int)mode;
    }
    static void After(NativeInputUpdateType mode, int n, IntPtr data) {
        after = (int)mode;
        count = n;
        if (n != 2) return;
        first = Marshal.ReadInt32(data, 20);
        second = Marshal.ReadInt32(data, 44);
        firstId = Marshal.ReadInt32(data, 8);
        secondId = Marshal.ReadInt32(data, 32);
    }
    public static int State() { return (before * 10 + after) * 100 + count; }
    public static int Sum() { return first + second; }
    public static int Sequence() { return secondId - firstId; }
}
