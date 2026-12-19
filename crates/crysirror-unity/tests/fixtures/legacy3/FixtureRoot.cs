// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

namespace HistoricalFixture
{
#if SCRIPT_FIELDS
    public class ScalarFixture : MonoBehaviour
    {
        public int InheritedInteger = -900;
        public bool InheritedFirst = false;
        public bool InheritedSecond = false;
        public float InheritedSingle = -900f;
        [System.NonSerialized] public int Omitted = 123;
        public readonly int ReadOnly = 234;
        private int constructorValue = 345;

        protected bool CheckInherited(int integer, bool first, bool second, float single)
        {
            return InheritedInteger == integer && InheritedFirst == first && InheritedSecond == second
                && InheritedSingle == single && Omitted == 123 && ReadOnly == 234
                && constructorValue == 345;
        }
    }

    public class First : ScalarFixture
#else
    public class First : MonoBehaviour
#endif
    {
#if SCRIPT_FIELDS
        public string Caption = "constructor";
        public int Count = -1;
#endif
        public static string Trace = "";
        public static string ReadTrace() { return Trace; }
        public static Mesh StockCube()
        {
            return (Mesh) Resources.GetBuiltinResource(typeof(Mesh), "Cube");
        }
        static bool Near(float actual, float expected)
        {
            float delta = actual - expected;
            return delta > -0.003f && delta < 0.003f;
        }
        static bool Near(Vector3 actual, Vector3 expected)
        {
            return Near(actual.x, expected.x) && Near(actual.y, expected.y)
                && Near(actual.z, expected.z);
        }
        public string ProbeCamera()
        {
            Camera value = (Camera) GetComponent(typeof(Camera));
            Rect previous = value.rect;
            value.rect = new Rect(0.25f, 0.125f, 0.5f, 0.75f);
            try
            {
#pragma warning disable 618
                if (value.GetScreenWidth() != 320f || value.GetScreenHeight() != 240f)
                    return "screen dimensions";
#pragma warning restore 618
                Vector3 point = new Vector3(1f, 2f, 5f);
                Vector3 screen = value.WorldToScreenPoint(point);
                if (!Near(screen, new Vector3(170.3923f, 140.7846f, 15f)))
                    return "screen projection";
                Vector3 viewport = value.WorldToViewportPoint(point);
                if (!Near(viewport, new Vector3(0.56495f, 0.61547f, 15f)))
                    return "viewport projection";
                if (!Near(value.ScreenToWorldPoint(screen), point)
                    || !Near(value.ViewportToWorldPoint(viewport), point))
                    return "world projection";
                if (!Near(value.ScreenToViewportPoint(screen), viewport)
                    || !Near(value.ViewportToScreenPoint(viewport), screen))
                    return "screen and viewport conversion";
                Ray screenRay = value.ScreenPointToRay(screen);
                Ray viewportRay = value.ViewportPointToRay(viewport);
                if (!Near(screenRay.origin, new Vector3(0.02f, 0.04f, -9.7f))
                    || !Near(screenRay.direction, new Vector3(0.06594f, 0.13188f, 0.98907f)))
                    return "screen ray";
                if (!Near(viewportRay.origin, screenRay.origin) || !Near(viewportRay.direction, screenRay.direction))
                    return "viewport ray";
                value.rect = new Rect(0.1015625f, 0.2021484375f, 0.501953125f, 0.4033203125f);
                value.aspect = 2f;
#if UNITY_47
                Vector3 fractional = new Vector3(117.6188f, 108.0851f, 15f);
#else
                Vector3 fractional = new Vector3(118.1477f, 108.7006f, 15f);
#endif
                if (!Near(value.WorldToScreenPoint(point), fractional)
                    || !Near(value.ScreenToWorldPoint(fractional), point))
                    return "fractional viewport projection";
                value.rect = new Rect(0.25f, 0.25f, 0f, 0f);
                Ray fallback = value.ScreenPointToRay(new Vector3(80f, 60f, 25f));
                if (!Near(value.ScreenToWorldPoint(new Vector3(80f, 60f, 3f)), new Vector3(0f, 0f, 0f))
                    || !Near(fallback.origin, new Vector3(0f, 0f, -10f))
                    || !Near(fallback.direction, new Vector3(0f, 0f, 1f)))
                    return "zero pixel viewport";
#if UNITY_47
                Matrix4x4 clipped = value.CalculateObliqueMatrix(new Vector4(0f, 0f, -1f, -1f));
                if (!Near((-clipped.m22 + clipped.m23) / (-clipped.m32 + clipped.m33), -1f))
                    return "oblique near plane";
#endif
                return "ok";
            }
            finally
            {
                value.ResetAspect();
                value.rect = previous;
            }
        }
        void Awake()
        {
            bool matches = (Transform) GetComponent(typeof(Transform)) == transform;
#if SCRIPT_FIELDS
            matches = matches && CheckInherited(172, true, false, 0.25f)
                && Caption == "Unity 測試 😀" && Count == 101;
#endif
#if FORMAT_9
            Camera[] cameras = GetComponents<Camera>();
            Camera[] descendants = gameObject.GetComponentsInChildren<Camera>(true);
            Component[] components = GetComponents(typeof(Camera));
            matches = matches && cameras.Length == 1 && descendants.Length == 1 && components.Length == 1
                && cameras[0] == camera && descendants[0] == camera && components[0] == camera;
#endif
            if (matches) Trace += "A";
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

#if SCRIPT_FIELDS
    public class Second : ScalarFixture
#else
    public class Second : MonoBehaviour
#endif
    {
#if SCRIPT_FIELDS
        public int Count = -1;
        public string Caption = "constructor";
        public float Scale = 7f;
#endif
        void Awake()
        {
#if SCRIPT_FIELDS
            bool matches = CheckInherited(-43, false, true, 2.5f)
                && Count == 42 && Caption == "" && Scale == -1.5f;
            First.Trace += matches ? "B" : "?";
#else
            First.Trace += "B";
#endif
        }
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
