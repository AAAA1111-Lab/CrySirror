// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

namespace HistoricalFixture
{
    public class First : MonoBehaviour
    {
        public static string Trace = "";
        public static string ReadTrace() { return Trace; }
        public static Mesh StockCube()
        {
            return (Mesh) Resources.GetBuiltinResource(typeof(Mesh), "Cube");
        }
        void Awake()
        {
            if ((Transform) GetComponent(typeof(Transform)) == transform) Trace += "A";
            TextAsset notice = (TextAsset) Resources.Load("CATALOG/Sentinel", typeof(TextAsset));
            if (notice != null && notice.text == "Unity 3.0 — scene resource") Trace += "R";
        }
        void OnEnable() { Trace += "E"; }
        void OnLevelWasLoaded(int n) { if (n == 0) Trace += "0"; }
        void Start() { Trace += "S"; }
        void Update()
        {
            Trace += "U";
            if (Input.GetKeyDown(KeyCode.Space))
            {
                Trace += "K";
                Application.LoadLevel(1);
            }
        }
        void OnDisable() { Trace += "D"; }
        void OnDestroy() { Trace += "X"; }
    }

    public class Second : MonoBehaviour
    {
        void Awake() { First.Trace += "B"; }
        void OnEnable() { First.Trace += "F"; }
        void OnLevelWasLoaded(int n) { if (n == 1) First.Trace += "1"; }
        void Start() { First.Trace += "T"; }
        void Update()
        {
            First.Trace += "W";
            if (Input.GetKeyDown(KeyCode.Escape))
            {
                First.Trace += "V";
                Application.Quit();
            }
        }
        void OnApplicationQuit() { First.Trace += "Q"; }
        void OnDisable() { First.Trace += "d"; }
        void OnDestroy() { First.Trace += "x"; PlayerPrefs.SetString("lifecycle", First.Trace); }
    }
}
