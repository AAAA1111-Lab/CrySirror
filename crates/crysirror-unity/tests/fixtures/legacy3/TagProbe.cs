// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

namespace HistoricalFixture
{
    // Adapted from Dot's Win32 tag fixtures. The 4.7 assertions also check
    // its inherited activity and its earlier native tag-list update.
    public class Tags : MonoBehaviour
    {
        public static bool SeenDuringEnable;
        public static bool SeenDuringDisable;

        static bool Same(Object x, Object y)
        {
            return object.ReferenceEquals(x, y);
        }

        static bool Ordered(string tag, params GameObject[] expected)
        {
            GameObject[] row = GameObject.FindGameObjectsWithTag(tag);
            if (row.Length != expected.Length) return false;
            for (int i = 0; i < row.Length; i++)
                if (!Same(row[i], expected[i])) return false;
            GameObject first = expected.Length == 0 ? null : expected[0];
            return Same(GameObject.FindGameObjectWithTag(tag), first)
                && Same(GameObject.FindWithTag(tag), first);
        }

        static bool InvalidNames(GameObject target)
        {
            bool search = false;
            bool alias = false;
            bool compare = false;
            bool assignment = false;
            try { GameObject.FindGameObjectsWithTag("respawn"); }
            catch (UnityException ex) { search = ex.Message == "Tag: respawn is not defined!"; }
            try { GameObject.FindWithTag(null); }
            catch (UnityException ex) { alias = ex.Message == "Tag:  is not defined!"; }
            try { target.transform.CompareTag("NoSuchTag"); }
            catch (UnityException ex) { compare = ex.Message == "Tag: NoSuchTag is not defined!"; }
            try { target.transform.tag = "NoSuchTag"; }
            catch (UnityException ex) { assignment = ex.Message == "Tag: NoSuchTag is not defined!"; }
            return search && alias && compare && assignment && target.tag == "Respawn";
        }

#pragma warning disable 618
        public static string Probe()
        {
            GameObject a = new GameObject("Tag first");
            GameObject b = new GameObject("Tag second");
            GameObject c = new GameObject("Tag third");
            if (!Ordered("Untagged") || !Ordered("Finish"))
                return "empty and untagged search";
            b.tag = "Respawn";
            a.tag = "Respawn";
            c.tag = "Respawn";
            if (!Ordered("Respawn", b, a, c) || !InvalidNames(a))
                return "initial tag order or validation";
            GameObject[] snapshot = GameObject.FindGameObjectsWithTag("Respawn");
            b.transform.tag = "Respawn";
            if (!b.transform.CompareTag("Respawn") || b.transform.tag != "Respawn" || !Ordered("Respawn", a, c, b))
                return "owner tag re-registration";
            a.active = true;
            if (!Ordered("Respawn", a, c, b))
                return "unchanged activity";
            a.transform.active = false;
            if (a.transform.active || !Ordered("Respawn", c, b))
                return "owner deactivation";
            a.transform.active = true;
            if (!a.transform.active || !Ordered("Respawn", c, b, a))
                return "owner reactivation";
            Object.DestroyImmediate(b, false);
            if (!Ordered("Respawn", c, a) || snapshot.Length != 3 || !Same(snapshot[0], b))
                return "destroyed object and snapshot";

            GameObject parent = new GameObject("Tagged parent");
            GameObject child = new GameObject("Tagged child");
            child.transform.parent = parent.transform;
            parent.tag = "Finish";
            child.tag = "Finish";
            parent.active = false;
#if UNITY_47
            if (child.transform.active || !child.activeSelf || !Ordered("Finish"))
                return "inherited activity";
            child.transform.parent = null;
            if (!child.transform.active || !Ordered("Finish", child))
                return "detached child registration";
            child.transform.parent = parent.transform;
            if (child.transform.active || !Ordered("Finish"))
                return "reparented child registration";
#else
            if (!child.transform.active || !Ordered("Finish", child))
                return "local activity";
#endif
            parent.active = true;
            if (!Ordered("Finish", child, parent))
                return "child-before-parent tag registration";
            Object.DestroyImmediate(parent, false);

            GameObject watched = new GameObject("Tag callback observer");
            watched.active = false;
            watched.tag = "GameController";
            watched.AddComponent(typeof(Tags));
            watched.active = true;
            if (!Ordered("GameController", watched))
                return "enabled callback owner";
            watched.active = false;
            if (!Ordered("GameController"))
                return "disabled callback owner";
#if UNITY_47
            if (!SeenDuringEnable || SeenDuringDisable) return "queue tag visibility";
#else
            if (SeenDuringEnable || !SeenDuringDisable) return "local callback tag visibility";
#endif
            Application.LoadLevel(1);
            return "ok";
        }
#pragma warning restore 618

        public static bool SceneTagsCleared()
        {
            GameObject camera = GameObject.FindWithTag("MainCamera");
            return camera != null && camera.name == "Second"
                && Ordered("Respawn") && Ordered("Finish") && Ordered("GameController");
        }

        void OnEnable()
        {
            SeenDuringEnable = Same(GameObject.FindWithTag("GameController"), gameObject);
        }

        void OnDisable()
        {
            SeenDuringDisable = Same(GameObject.FindWithTag("GameController"), gameObject);
        }
    }
}
