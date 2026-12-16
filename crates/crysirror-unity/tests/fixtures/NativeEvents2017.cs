// SPDX-License-Identifier: MPL-2.0
using System;
using System.Runtime.InteropServices;
using UnityEngineInternal.Input;

public static class NativeEvents2017
{
    private static int update = -1, count = -1, text, id, packetSize, dId = -1, eventType;
    private static string descriptor;
    private static double time;
    private static void Update(NativeInputUpdateType mode) { update = (int)mode; }
    private static void Events(int n, IntPtr p)
    {
        count = n;
        if (n == 0) return;
        eventType = Marshal.ReadInt32(p, 0);
        packetSize = Marshal.ReadInt32(p, 4);
        id = Marshal.ReadInt32(p, 8);
        long timeBits = Marshal.ReadInt64(p, 12);
        time = BitConverter.Int64BitsToDouble(timeBits);
        if (eventType == 0x54455854)
            text = Marshal.ReadInt32(p, 20);
    }
    private static void Device(NativeInputDeviceInfo info) {
        dId = info.deviceId;
        descriptor = info.deviceDescriptor;
    }
    public static void Install() {
        NativeInputSystem.onUpdate = Update;
        NativeInputSystem.onEvents = Events;
        NativeInputSystem.onDeviceDiscovered += Device;
    }
    public static void Inject(IntPtr p) { NativeInputSystem.SendInput(p); }
    public static int LastMode() { return update; }
    public static int Count() { return count; }
    public static int TypeId() { return eventType; }
    public static int PacketId() { return id; }
    public static int PacketSize() { return packetSize; }
    public static int Code() { return text; }
    public static double Time() { return time; }
    public static int DeviceId() { return dId; }
    public static string Descriptor() { return descriptor; }
}
