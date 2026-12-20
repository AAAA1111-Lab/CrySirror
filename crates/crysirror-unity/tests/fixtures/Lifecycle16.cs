// SPDX-License-Identifier: MPL-2.0
using System.Collections;
using UnityEngine;

public sealed class Lifecycle16 : MonoBehaviour
{
    public static string trace = "";
    public static string ReadTrace() { return trace; }


    void Awake() { trace += "A"; }
    void OnEnable() { trace += "E"; }
    void Main() { trace += "M"; }
    IEnumerable Start()
    {
        trace += "S";
        return new Sequence();
    }
    void Update() { trace += "U"; }

    private class Sequence : IEnumerable
    {
        public IEnumerator GetEnumerator()
        {
            trace += "G";
            return new Enumerator();
        }
    }
    private class Enumerator : IEnumerator
    {
        private int step;
        public bool MoveNext()
        {
            trace += "N";
            return step++ == 0;
        }
        public object Current { get { return null; } }
        public void Reset() { step = 0; }
    }
}
