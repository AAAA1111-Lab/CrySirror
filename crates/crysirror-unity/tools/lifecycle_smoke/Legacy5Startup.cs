// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;

public sealed class LifecycleSmoke : MonoBehaviour
{
    public int Role;
    private bool updated;

    public static void Before() { Debug.Log("CRYS5START:before"); }
    public static void After() { Debug.Log("CRYS5START:after"); }

    private void Awake()
    {
        if (Role != 1 || transform.gameObject != gameObject)
            throw new InvalidOperationException("invalid serialized scene owner");
        transform.localPosition = new Vector3(2f, 3f, 4f);
        Debug.Log("CRYS5START:awake");
    }

    private void OnEnable() { Debug.Log("CRYS5START:enable"); }

    private void Start()
    {
        if (transform.localPosition != new Vector3(2f, 3f, 4f))
            throw new InvalidOperationException("transform did not retain its pose");
        Debug.Log("CRYS5START:start");
    }

    private void Update()
    {
        if (updated)
            return;
        updated = true;
        Debug.Log("CRYS5START:update");
    }
}
