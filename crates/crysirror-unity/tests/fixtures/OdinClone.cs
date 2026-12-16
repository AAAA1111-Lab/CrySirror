// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;
using Sirenix.OdinInspector;

public sealed class OdinClone : SerializedMonoBehaviour {
    public int Ordinary;
    [NonSerialized] public int Ignored;
    public static int Before;
    public static int After;

    protected override void OnBeforeSerialize() { Before++; }
    protected override void OnAfterDeserialize() { After++; }

    public static int Check() {
        var original = new GameObject("Root").AddComponent<OdinClone>();
        original.Ordinary = 123;
        original.Ignored = 456;
        Before = After = 0;
        var copy = UnityEngine.Object.Instantiate(original);
        if (ReferenceEquals(copy, original) || copy.Ordinary != 123 || copy.Ignored != 0) return -1;
        return Before * 10 + After;
    }
}
