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
#if STOCK_MESH
        public string ProbeStockGeometry()
        {
            Mesh value = StockCube();
            if (value == null || value.vertexCount != 24 || value.vertices.Length != 24
                || value.normals.Length != 24 || value.tangents.Length != 24
                || value.uv.Length != 24 || value.uv2.Length != 24 || value.triangles.Length != 36)
                return "stock mesh channels";
            if (!Near(value.bounds.center, Vector3.zero)
                || !Near(value.bounds.extents, new Vector3(0.5f, 0.5f, 0.5f)))
                return "stock mesh bounds";
            int[] indices = value.GetTriangles(0);
            if (indices.Length != 36)
                return "stock mesh indices";
            foreach (int index in indices)
                if (index < 0 || index >= value.vertexCount) return "stock vertex index";
#if STOCK_MESH_40
            if (indices[0] != 0 || indices[1] != 1 || indices[2] != 2)
                return "4.0 stock triangle order";
#elif STOCK_MESH_41_42
            if (indices[0] != 0 || indices[1] != 3 || indices[2] != 1)
                return "4.1/4.2 stock triangle order";
#endif

            GameObject cube = new GameObject("Stock Cube");
            MeshFilter filter = (MeshFilter) cube.AddComponent(typeof(MeshFilter));
            MeshRenderer renderer = (MeshRenderer) cube.AddComponent(typeof(MeshRenderer));
            filter.sharedMesh = value;
            Material first = new Material((Shader) null);
            Material second = new Material(first);
            renderer.sharedMaterial = first;
            if (filter.sharedMesh != value || renderer.sharedMaterial != first)
                return "direct shared geometry";
            renderer.sharedMaterials = new Material[] { first, second };
            Material[] shared = renderer.sharedMaterials;
            if (shared.Length != 2 || shared[0] != first || shared[1] != second)
                return "direct shared materials";
            renderer.material = second;
            if (renderer.sharedMaterial != second) return "direct material setter";
            renderer.materials = new Material[] { first };
            if (renderer.sharedMaterial != first || renderer.sharedMaterials.Length != 1)
                return "direct material array setter";
            return "ok";
        }
#endif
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
#if UNITY_ROUNDED_EDGES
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
#if UNITY_OBLIQUE_CAMERA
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
        public string ProbeShortcuts()
        {
            GameObject owner = new GameObject("Component owner");
            GameObject child = new GameObject("Component child");
            owner.transform.position = new Vector3(10f, -4f, 2f);
            Vector3 childPosition = new Vector3(1f, 2f, 3f);
            child.transform.position = childPosition;
            child.transform.parent = owner.transform;
            if (!object.ReferenceEquals(child.transform.parent, owner.transform)
                || !Near(child.transform.position, childPosition))
                return "world-space parenting";
            Transform component = owner.transform;
            if (!object.ReferenceEquals(owner.collider, null) || !object.ReferenceEquals(component.rigidbody, null))
                return "missing local component";
            Rigidbody body = (Rigidbody) owner.AddComponent(typeof(Rigidbody));
            BoxCollider box = (BoxCollider) owner.AddComponent(typeof(BoxCollider));
            SphereCollider sphere = (SphereCollider) owner.AddComponent(typeof(SphereCollider));
            MeshRenderer renderer = (MeshRenderer) owner.AddComponent(typeof(MeshRenderer));
            Camera eye = (Camera) owner.AddComponent(typeof(Camera));
            Light lamp = (Light) owner.AddComponent(typeof(Light));
            AudioSource audio = (AudioSource) owner.AddComponent(typeof(AudioSource));
#pragma warning disable 618
            owner.active = false;
#pragma warning restore 618
            if (!object.ReferenceEquals(owner.rigidbody, body) || !object.ReferenceEquals(component.rigidbody, body)
                || !object.ReferenceEquals(owner.collider, box) || !object.ReferenceEquals(component.collider, box))
                return "direct physical component";
            if (!object.ReferenceEquals(child.rigidbody, null) || !object.ReferenceEquals(child.transform.collider, null)
                || !object.ReferenceEquals(child.transform.light, null))
                return "ancestor excluded from direct lookup";
#if UNITY_COMPONENTS_IN_PARENT
            Camera[] parents = child.transform.GetComponentsInParent<Camera>(true);
            if (parents.Length != 1 || !object.ReferenceEquals(parents[0], eye))
                return "parent component traversal";
#endif
            if (!object.ReferenceEquals(owner.renderer, renderer) || !object.ReferenceEquals(component.renderer, renderer)
                || !object.ReferenceEquals(owner.camera, eye) || !object.ReferenceEquals(component.camera, eye)
                || !object.ReferenceEquals(owner.light, lamp) || !object.ReferenceEquals(component.light, lamp)
                || !object.ReferenceEquals(owner.audio, audio) || !object.ReferenceEquals(component.audio, audio))
                return "direct graphics and audio component";
            Object.DestroyImmediate(box, false);
            if (!object.ReferenceEquals(owner.collider, sphere) || !object.ReferenceEquals(component.collider, sphere))
                return "ordered Collider descendants";
#if UNITY_PHYSICS_2D
#pragma warning disable 618
            GameObject planar = new GameObject("2D component owner");
            Rigidbody2D body2D = (Rigidbody2D) planar.AddComponent(typeof(Rigidbody2D));
            BoxCollider2D box2D = (BoxCollider2D) planar.AddComponent(typeof(BoxCollider2D));
            if (!object.ReferenceEquals(planar.rigidbody2D, body2D)
                || !object.ReferenceEquals(planar.transform.rigidbody2D, body2D)
                || !object.ReferenceEquals(planar.collider2D, box2D)
                || !object.ReferenceEquals(planar.transform.collider2D, box2D))
                return "direct 2D physics component";
            Object.DestroyImmediate(planar, false);
#pragma warning restore 618
#endif
            Object.DestroyImmediate(owner, false);
            return "ok";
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
        void Start()
        {
            Trace += "S";
#if STOCK_MESH
            string result = ProbeStockGeometry();
            if (result != "ok") throw new System.InvalidOperationException(result);
#endif
        }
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
