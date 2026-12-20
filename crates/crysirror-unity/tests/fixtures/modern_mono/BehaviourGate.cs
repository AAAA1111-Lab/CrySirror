// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

public sealed class CrySirrorBehaviourGate : MonoBehaviour
{
    public int Awakes;
    public int Enables;
    public int Disables;
    public int IllegalCallbackState;

    void Awake() { ++Awakes; }
    void OnEnable()
    {
        ++Enables;
        if (!isActiveAndEnabled) ++IllegalCallbackState;
    }
    void OnDisable()
    {
        ++Disables;
        if (isActiveAndEnabled) ++IllegalCallbackState;
    }
}
