// SPDX-License-Identifier: MPL-2.0
// Build with mcs -target:library -out:StartupQueries.dll.bytes StartupQueries.cs.
using System;
using System.Linq;
using System.Collections.Generic;
using System.Threading;

[AttributeUsage(AttributeTargets.Class)]
public sealed class LevelAttribute : Attribute {
    public readonly int Level;
    public LevelAttribute(int level) { Level = level; }
}

[Level(27)]
public static class StartupQueries {
    public static int ReadAttribute() {
        object[] matches = typeof(StartupQueries).GetCustomAttributes(typeof(LevelAttribute), false);
        LevelAttribute[] typed = matches.Cast<LevelAttribute>().ToArray();
        return ((ICollection<LevelAttribute>)typed).Count == 1 ? typed[0].Level : -1;
    }

    public static int ResourceSegment() {
        string logical = "  //a/RESOURCES/root\\  ".Trim()
            .TrimStart(new char[] { '/' }).TrimEnd(new char[] { '\\' }).Replace('a', 'b');
        return logical.IndexOf("/resources/", StringComparison.OrdinalIgnoreCase);
    }

    private class Nested<T> {}
    public static bool ReadTypeShape() {
        Type type = typeof(Nested<int>);
        return typeof(int).MakePointerType().IsPointer && typeof(int).MakePointerType().GetElementType() == typeof(int)
            && type.IsNested && type.IsGenericType && !type.IsGenericParameter && !type.IsByRef
            && type.GetGenericTypeDefinition().IsGenericTypeDefinition
            && type.DeclaringType == typeof(StartupQueries) && typeof(int[]).GetElementType() == typeof(int);
    }

    public static bool LockAndRelease() {
        object gate = new object();
        bool entered = false;
        Monitor.Enter(gate);
        try {
            Monitor.Enter(gate, ref entered);
            if (!entered || !Monitor.IsEntered(gate)) return false;
            Monitor.Exit(gate);
            if (!Monitor.IsEntered(gate) || !Monitor.TryEnter(gate)) return false;
            Monitor.Exit(gate);
        } finally {
            Monitor.Exit(gate);
        }
        if (Monitor.IsEntered(gate)) return false;
        try {
            Monitor.Exit(gate);
            return false;
        } catch (SynchronizationLockException) {
            return true;
        }
    }
}
