// SPDX-License-Identifier: MPL-2.0
using UnityEngine;
using UnityEngine.Rendering;

public static class Unity2D {
    static SpriteRenderer Make(string name, int layer, int order, Color tint) {
        var go = new GameObject(name);
        go.layer = layer;
        go.transform.position = new Vector3(0, 0, 2);
        var r = (SpriteRenderer)go.AddComponent(typeof(SpriteRenderer));
        r.sprite = Sprite.Create(new Texture2D(8, 8), new Rect(0, 0, 8, 8), new Vector2(0.25f, 0.5f), 8);
        r.color = tint;
        r.sortingOrder = order;
        return r;
    }
    public static int Render() {
        var camera = (Camera)new GameObject("projection").AddComponent(typeof(Camera));
        camera.orthographic = true;
        camera.orthographicSize = 3;
        camera.cullingMask = 1 << 31;
        camera.depth = 1000;
        var top = Make("top", 31, 7, Color.red);
        Make("masked", 2, 0, Color.blue);
        Make("bottom", 31, -3, Color.green);
        if (camera.cullingMask != (1 << 31)) return 1;
        if (top.sortingOrder != 7) return 2;
        return Shapes(top.sprite);
    }
    static int Shapes(Sprite sprite) {
        var triangle = new Vector2[] { new Vector2(-1, -2), new Vector2(0, 3), new Vector2(1, 0) };
        var quad = new Vector2[] { new Vector2(0, 0), new Vector2(1, 0), new Vector2(1, 1), new Vector2(0, 1) };
        var paths = new System.Collections.Generic.List<Vector2[]> { triangle, quad };
        sprite.OverridePhysicsShape(paths);
        triangle[0] = new Vector2(9, 9);
        if (sprite.GetPhysicsShapeCount() != 2 || sprite.GetPhysicsShapePointCount(1) != 4) return 11;
        var points = new System.Collections.Generic.List<Vector2> { new Vector2(8, 7) };
        if (sprite.GetPhysicsShape(1, points) != 4 || points.Count != 4 || points[3].y != 1) return 12;
        if (sprite.GetPhysicsShape(0, points) != 3 || points.Count != 3 || points[0].x != -1 || points[0].y != -2) return 13;
        paths[1] = new Vector2[2];
        try { sprite.OverridePhysicsShape(paths); return 14; }
        catch (System.ArgumentException) { }
        if (sprite.GetPhysicsShapePointCount(1) != 4) return 15;
        paths.Clear();
        sprite.OverridePhysicsShape(paths);
        if (sprite.GetPhysicsShapeCount() != 0) return 16;
        try { sprite.GetPhysicsShapePointCount(0); return 17; }
        catch (System.IndexOutOfRangeException) { }
        return 0;
    }
    public static int Layers() {
        var sprite = (SpriteRenderer)new GameObject("sprite").AddComponent(typeof(SpriteRenderer));
        var group = (SortingGroup)new GameObject("group").AddComponent(typeof(SortingGroup));
        var canvas = (Canvas)new GameObject("canvas").AddComponent(typeof(Canvas));
        foreach (var layer in SortingLayer.layers) {
            sprite.sortingLayerName = group.sortingLayerName = canvas.sortingLayerName = layer.name;
            if (sprite.sortingLayerID != layer.id || sprite.sortingLayerName != layer.name) return 1;
            if (group.sortingLayerID != layer.id || group.sortingLayerName != layer.name) return 2;
            if (canvas.sortingLayerID != layer.id || canvas.sortingLayerName != layer.name) return 3;
        }
        return 0;
    }
}
