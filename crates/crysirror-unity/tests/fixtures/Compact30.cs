// SPDX-License-Identifier: MPL-2.0
using UnityEngine;
public sealed class Compact30 : MonoBehaviour
{
    public static string trace = "";
    private static Compact30 current;
    public static string ReadTrace() { return trace; }
    public static void Spawn()
    {
        GameObject target = new GameObject("CompactPlayerScript");
        current = (Compact30)target.AddComponent(typeof(Compact30));
    }
    public static void Stop()
    {
        current.enabled = false;
        UnityEngine.Object.Destroy(current);
    }
    void Awake() { trace += "A"; }
    void OnEnable() { trace += "E"; }
    void Start() { trace += "S"; }
    void Update()
    {
        trace += Time.frameCount > 0 ? "U" : "F";
        if (Input.GetKeyDown(KeyCode.Space)) trace += "K";
    }
    void OnDisable() { trace += "D"; }
    void OnDestroy() { trace += "X"; }
}
