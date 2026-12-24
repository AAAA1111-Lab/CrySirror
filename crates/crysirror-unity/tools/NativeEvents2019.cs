// SPDX-License-Identifier: MPL-2.0
// Synthetic guest fixture; compile against the installed Unity 2019.1–4 assemblies
// with the assembly name Unity.RuntimeTests (a friend of the original InputModule).
using UnityEngineInternal.Input;
using System;
using System.Runtime.InteropServices;

public static unsafe class NativeEvents2019 {
#if INPUT_2019_1
    const int IdOffset = 8, TimeOffset = 12;
#else
    const int IdOffset = 16, TimeOffset = 8;
#endif
    static int device, before, updates, gate, pending, size, layout, wire, fieldRef;
    static IntPtr replacement, enqueueAfter;
    public static void Begin() {
        NativeInputSystem.onDeviceDiscovered = (id, json) => { if (json.Length > 0) device = id; };
        NativeInputSystem.onShouldRunUpdate = Should;
        NativeInputSystem.onBeforeUpdate = Before;
        NativeInputSystem.onUpdate = After;
    }
    public static void Enqueue(IntPtr ptr) { NativeInputSystem.QueueInputEvent(ptr); }
    public static void Replace(IntPtr ptr, IntPtr next) { replacement = ptr; enqueueAfter = next; }
    public static void Unlisten() { NativeInputSystem.onUpdate = null; }
    public static int Device() { return device; }
    public static int Result() { return (before * 10 + updates) * 10 + gate; }
    public static int Pending() { return pending; }
    public static int Bytes() { return size; }
    public static int Layout() { return layout; }
    public static int Wire() { return wire; }
    public static int FieldRef() { return fieldRef; }
    public static void WriteCount(IntPtr buffer, int value) {
        ((NativeInputEventBuffer*)buffer.ToPointer())->eventCount = value;
    }
    static int Bump(ref int field) { return ++field; }

    static bool Should(NativeInputUpdateType mode) {
        gate++;
        return mode == NativeInputUpdateType.Dynamic;
    }
    static void Before(NativeInputUpdateType mode) { before++; }
    static void After(NativeInputUpdateType mode, NativeInputEventBuffer* buffer) {
        updates++;
        pending = buffer->eventCount;
        size = buffer->sizeInBytes;
        var p = (IntPtr)buffer->eventBuffer;
        if (pending == 2) {
            if (size == 47 && Marshal.ReadInt16(p, 4) == 21 && Marshal.ReadInt16(p, 28) == 23
                && Marshal.ReadInt16(p, 6) == device && Marshal.ReadInt16(p, 30) == device
                && Marshal.ReadInt64(p, TimeOffset) == BitConverter.DoubleToInt64Bits(3.125)
                && Marshal.ReadInt32(p, 24 + IdOffset) == Marshal.ReadInt32(p, IdOffset) + 1)
                layout++;
        }
        if (pending == 3) {
            if (p == replacement && size == 71 && Marshal.ReadInt32(p, IdOffset) == 7
                && Marshal.ReadInt16(p, 52) == 23 && Marshal.ReadByte(p, 68) == 30)
                wire++;
        }
        if (updates == 1 && replacement != IntPtr.Zero) {
            fieldRef = Bump(ref buffer->eventCount);
            buffer->eventBuffer = replacement.ToPointer();
            buffer->capacityInBytes = 512;
            buffer->eventCount = 2;
            buffer->sizeInBytes = 47;
            Enqueue(enqueueAfter);
        } else {
            buffer->eventCount = 0;
            buffer->sizeInBytes = 0;
        }
    }
}
