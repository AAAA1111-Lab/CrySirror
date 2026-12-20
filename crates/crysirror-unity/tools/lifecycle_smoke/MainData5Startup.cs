// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;

public sealed class LifecycleSmoke : MonoBehaviour
{
    public int Role;
    private bool updated;

    public static void Before() { Debug.Log("CRYS5MAIN:callback.1"); }
    public static void After() { Debug.Log("CRYS5MAIN:callback.2"); }

    private void Awake()
    {
        if (Role < 1 || Role > 2 || transform.gameObject != gameObject)
            throw new InvalidOperationException("invalid serialized scene owner");
        if (Role == 1)
        {
            TextAsset asset = (TextAsset) Resources.Load("CATALOG/Sentinel", typeof(TextAsset));
            if (asset == null || asset.text != "early mainData catalogue")
                throw new InvalidOperationException("ResourceManager lost its 64-bit TextAsset reference");
        }
        transform.localPosition = new Vector3(2f, 3f, 4f);
        Debug.Log("CRYS5MAIN:awake." + Role);
    }

    private void OnEnable() { Debug.Log("CRYS5MAIN:enable." + Role); }
    private void OnLevelWasLoaded(int index) { Debug.Log("CRYS5MAIN:loaded." + index); }

    private void Start()
    {
        if (transform.localPosition != new Vector3(2f, 3f, 4f))
            throw new InvalidOperationException("transform did not retain its pose");
        Debug.Log("CRYS5MAIN:start." + Role);
    }

    private void Update()
    {
        if (updated) return;
        updated = true;
        Debug.Log("CRYS5MAIN:update." + Role);
        if (Role == 1) Application.LoadLevel(1);
        else Application.Quit();
    }

    private void OnApplicationQuit() { Debug.Log("CRYS5MAIN:quit." + Role); }
}
