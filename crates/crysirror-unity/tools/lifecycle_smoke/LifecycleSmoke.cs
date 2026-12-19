// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;
using UnityEngine.SceneManagement;

// Same source can also be used in an Editor-built two-scene baseline.
public sealed class LifecycleSmoke : MonoBehaviour
{
    public int Role = -7; // authored serialized values: first=1, second=2

    private static int startup;
    private static bool requested;
    private static bool unloading;
    private static bool firstDestroyed;
    private static bool finished;
    private static string trace = "";
    private int phase;

    // The current CrySirror presenter resolves this built-in type even in
    // a renderer-free scene. Preserve a genuine UI module assembly ref.
    private static Canvas RequireOriginalCanvasModule() { return null; }
    private int updates;

    private static void Mark(string text)
    {
        Console.WriteLine("CRYSLIFE:" + text);
        trace = trace + text + "\n";
        PlayerPrefs.SetString("trace", trace);
        PlayerPrefs.Save();
    }

    private static void Require(bool condition, string name)
    {
        if (!condition)
        {
            Mark("FAIL." + name);
            throw new InvalidOperationException("lifecycle smoke: " + name);
        }
    }

#if CRYS_LIFECYCLE_2019_STARTUP
    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterAssembliesLoaded)]
    private static void Loaded()
    {
        Mark("assemblies.loaded");
    }

    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSplashScreen)]
    private static void Splash()
    {
        Mark("before.splash");
    }
#endif

#if CRYS_LIFECYCLE_2019_SUBSYSTEM
    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.SubsystemRegistration)]
    private static void Subsystem()
    {
        Mark("subsystem.registration");
    }
#endif

    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSceneLoad)]
    private static void Before()
    {
        Require(startup == 0, "before");
        startup = 1;
        Mark("before");
    }

    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
    private static void After()
    {
        Require(startup == 3, "after.first.enable");
        startup = 4;
        Mark("after");
    }

    private void Awake()
    {
        Require(phase == 0, "awake.once");
        Require(Role == 1 || Role == 2, "serialized.role");
        if (Role == 1)
        {
            Require(startup == 1, "first.after.before");
            startup = 2;
            Mark("first.awake");
        }
        else
        {
            Require(startup == 4 && requested, "second.after.load");
            Mark("second.awake");
        }
        phase = 1;
    }

    private void OnEnable()
    {
        Require(phase == 1, "enable.after.awake");
        phase = 2;
        if (Role == 1)
        {
            Require(startup == 2, "first.enable.before.after");
            startup = 3;
            Mark("first.enable");
        }
        else Mark("second.enable");
    }

    private void Start()
    {
        Require(phase == 2 && startup == 4, "start.once.after.enable");
        phase = 3;
        Mark(Role == 1 ? "first.start" : "second.start");
    }

    private void Update()
    {
        Require(phase == 3, "update.after.start");
        updates++;
        if (Role == 1)
        {
            Require(!firstDestroyed, "dead.first.updated");
            if (updates != 1) return;
            Require(SceneManager.sceneCount == 1, "first.scene.count");
            Mark("first.update");
            requested = true;
            Mark("load.second");
            Require(SceneManager.LoadSceneAsync(1, LoadSceneMode.Additive) != null, "load.operation");
        }
        else
        {
            if (updates == 1)
            {
                Require(SceneManager.sceneCount == 2, "additive.scene.count");
                Mark("second.update");
                // Missing selectors must not enqueue removal of either scene.
                Require(SceneManager.UnloadSceneAsync(12345) == null, "absent.index");
                Require(SceneManager.UnloadSceneAsync("not-a-built-scene") == null, "absent.name");
                Require(SceneManager.sceneCount == 2, "absent.selector.state");
                Mark("missing.rejected");
                unloading = true;
                Mark("unload.first");
#if CRYS_LIFECYCLE_UNLOAD_BY_INDEX
                var operation = SceneManager.UnloadSceneAsync(0);
#else
                var operation = SceneManager.UnloadSceneAsync("First");
#endif
                Require(operation != null, "unload.operation");
            }
            else if (firstDestroyed && !finished)
            {
                Require(SceneManager.sceneCount == 1, "unloaded.scene.count");
                finished = true;
                Mark("pass");
            }
        }
    }

    private void OnDisable()
    {
        if (Role != 1) return; // independent of how a host shuts down after pass
        Require(phase == 3 && unloading, "disable.after.unload");
        phase = 4;
        Mark("first.disable");
    }

    private void OnDestroy()
    {
        if (Role != 1) return;
        Require(phase == 4 && !firstDestroyed, "destroy.once.after.disable");
        phase = 5;
        firstDestroyed = true;
        Mark("first.destroy");
    }
}
