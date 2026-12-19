// SPDX-License-Identifier: MPL-2.0
using UnityEngine;
public interface ICrySirrorLookupMarker { }
public sealed class CrySirrorComponentLookupGate : MonoBehaviour, ICrySirrorLookupMarker
{
    public int AwakeCount;
    void Awake() { ++AwakeCount; }
}
