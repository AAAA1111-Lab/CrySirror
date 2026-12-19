// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;
public static class CrySirrorComponentInventoryProbe
{
    public static int TryGet(GameObject go, GameObject foreign, Component known, Type hit, Type absent)
    {
        var result = known;
        int mask = 0;
        if (go.TryGetComponent(hit, out result) && object.ReferenceEquals(result, known)) mask |= 1;
        if (known.TryGetComponent(hit, out result) && object.ReferenceEquals(result, known)) mask |= 2;
        if (!go.TryGetComponent(absent, out result) && object.ReferenceEquals(result, null)) mask |= 4;
        result = known;
        if (!foreign.TryGetComponent(hit, out result) && object.ReferenceEquals(result, null)) mask |= 8;
        return mask;
    }
}
