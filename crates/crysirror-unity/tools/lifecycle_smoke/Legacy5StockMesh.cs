// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;

public sealed class LifecycleSmoke : MonoBehaviour
{
    public int Role;

    public static void Before() {}
    public static void After() {}

    private static void Check(bool ok, string stage)
    {
        if (!ok) throw new InvalidOperationException("Stock Cube: " + stage);
    }

    private void Start()
    {
        Check(Role == 1, "scene field");
        Camera camera = (Camera) GetComponent(typeof(Camera));
        if (camera == null)
            camera = (Camera) gameObject.AddComponent(typeof(Camera));
        camera.clearFlags = CameraClearFlags.SolidColor;
        transform.localPosition = new Vector3(0, 0, -10);

        Mesh mesh = (Mesh) Resources.GetBuiltinResource(typeof(Mesh), "Cube");
        Check(mesh != null && mesh.isReadable, "resource access");
        Check(mesh.vertexCount == 24 && mesh.vertices.Length == 24
            && mesh.normals.Length == 24 && mesh.tangents.Length == 24, "vertex channels");
        Check(mesh.uv.Length == 24 && mesh.uv2.Length == 24
            && mesh.uv3.Length == 0 && mesh.uv4.Length == 0
            && mesh.colors.Length == 0 && mesh.colors32.Length == 0, "optional channels");
        Check(mesh.vertices[0] == new Vector3(0.5f, -0.5f, 0.5f)
            && mesh.normals[0] == new Vector3(0, 0, 1)
            && mesh.tangents[0] == new Vector4(-1, 0, 0, -1)
            && mesh.uv[0] == Vector2.zero
            && mesh.uv2[0] == new Vector2(0.6909865f, 0.3471644f), "vertex values");
        Bounds bounds = mesh.bounds;
        Check(bounds.center == Vector3.zero && bounds.extents == new Vector3(0.5f, 0.5f, 0.5f), "bounds");
        int[] all = mesh.triangles;
        int[] part = mesh.GetTriangles(0);
        Check(all.Length == 36 && part.Length == 36, "triangle counts");
        for (int i = 0; i < all.Length; i++)
            Check(all[i] == part[i] && 0 <= part[i] && part[i] < mesh.vertexCount, "triangle range");
#if CRYS_STOCK_MESH_EARLY_WINDING
        Check(part[0] == 0 && part[1] == 3 && part[2] == 1, "Unity 5.0–5.2 triangle order");
#else
        Check(part[0] == 0 && part[1] == 2 && part[2] == 3, "Unity 5.3–5.6 triangle order");
#endif

        GameObject cube = new GameObject("Stock Cube");
        MeshFilter filter = (MeshFilter) cube.AddComponent(typeof(MeshFilter));
        MeshRenderer renderer = (MeshRenderer) cube.AddComponent(typeof(MeshRenderer));
        filter.sharedMesh = mesh;
        Material first = new Material((Shader) null);
        Material second = new Material(first);
        renderer.sharedMaterial = first;
        Check(filter.sharedMesh == mesh && renderer.sharedMaterial == first, "shared geometry");
        renderer.sharedMaterials = new Material[] { first, second };
        Material[] shared = renderer.sharedMaterials;
        Check(shared.Length == 2 && shared[0] == first && shared[1] == second, "shared material array");
        renderer.material = second;
        Check(renderer.sharedMaterial == second, "material setter");
        renderer.materials = new Material[] { first };
        Check(renderer.sharedMaterial == first && renderer.sharedMaterials.Length == 1, "material array setter");
        Debug.Log("CRYS5STOCK: ready");
    }
}
