// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;
using UnityEngine.SceneManagement;

public sealed class LifecycleSmoke : MonoBehaviour
{
    public int Role = -7;
    private int incarnation;
    private static int firstCount;
    private static int attempt;
    private static int quitCallbacks;
    private static bool originalFirstGone;
    private static bool requestedReload;
    private static bool reloadedReady;
    private static bool quittingAccepted = false;
    private static string trace = "";

    // Load the real UI module needed by the renderer-free baseline.
    private static Canvas RequireCanvasModule() { return null; }

    private static void Mark(string message)
    {
        Console.WriteLine("CRYSQUIT:" + message);
        trace = trace + message + "\n";
        PlayerPrefs.SetString("trace", trace);
        PlayerPrefs.Save();
    }

    private static void Require(bool ok, string label)
    {
        if (!ok)
        {
            Mark("FAIL." + label);
            throw new InvalidOperationException("quit smoke: " + label);
        }
    }

    private static void Before() {}
    private static void After()
    {
#if CRYS_QUIT_EVENTS
        Application.wantsToQuit += Wants;
        Application.quitting += Quitting;
#endif
    }

#if CRYS_QUIT_EVENTS
    private static bool Wants()
    {
        Require(quitCallbacks == 2 && SceneManager.sceneCount == 2, "wants.after.broadcast");
        Mark(attempt == 1 ? "wants.veto" : "wants.allow");
        return attempt == 2;
    }

    private static void Quitting()
    {
        Require(attempt == 2 && quitCallbacks == 2 && SceneManager.sceneCount == 2, "quitting.after.allow");
        quittingAccepted = true;
        Mark("quitting");
    }
#endif

    private void Awake()
    {
        Require(Role == 1 || Role == 2, "serialized.role");
        if (Role == 1) incarnation = ++firstCount;
    }

    private void Start()
    {
        if (Role != 1) return;
        if (incarnation == 1)
        {
            Require(SceneManager.LoadSceneAsync(1, LoadSceneMode.Additive) != null, "load.second");
        }
        else
        {
            Require(incarnation == 2 && originalFirstGone, "reload.first");
            enabled = false;
            reloadedReady = true;
            Mark("first.reloaded.disabled");
        }
    }

    private void Update()
    {
        if (Role != 2) return;
        if (!requestedReload && !originalFirstGone)
        {
            Require(SceneManager.UnloadSceneAsync("First") != null, "unload.original.first");
            requestedReload = true;
            return;
        }
        if (originalFirstGone && requestedReload)
        {
            requestedReload = false;
            Require(SceneManager.LoadSceneAsync(0, LoadSceneMode.Additive) != null, "reload.first");
            return;
        }
        if (!reloadedReady || attempt == 2) return;
        Require(SceneManager.sceneCount == 2, "two.live.scenes");
        if (attempt == 1)
        {
            Require(quitCallbacks == 2 && !quittingAccepted, "veto.kept.player.alive");
            Mark("continued.after.veto");
        }
        ++attempt;
        quitCallbacks = 0;
#if CRYS_QUIT_EXIT_CODE
        Application.Quit(-11);
        Application.Quit(7);
#else
        Application.Quit();
        Application.Quit();
#endif
        Mark(attempt == 1 ? "request.1.returned" : "request.2.returned");
    }

    private void OnApplicationQuit()
    {
        Require(attempt >= 1 && SceneManager.sceneCount == 2, "callback.before.teardown");
        if (Role == 1) Require(incarnation == 2 && !enabled, "active.disabled.first");
        ++quitCallbacks;
        Mark(Role == 1
             ? (attempt == 1 ? "first.quit.1" : "first.quit.2")
             : (attempt == 1 ? "second.quit.1" : "second.quit.2"));
#if !CRYS_QUIT_EVENTS
        if (Role == 2 && attempt == 1)
        {
#pragma warning disable 0618
            Application.CancelQuit();
#pragma warning restore 0618
            Mark("legacy.cancel");
        }
#endif
        if (Role == 2 && attempt == 2)
        {
            // A redundant request during a callback must not cause another
            // dispatch or override the exit code captured at this boundary.
            Application.Quit();
            throw new InvalidOperationException("expected quit callback exception");
        }
    }

    private void OnDisable()
    {
        if (Role == 2)
        {
            Require(attempt == 2 && quitCallbacks == 2, "disable.after.broadcast");
#if CRYS_QUIT_EVENTS
            Require(quittingAccepted, "disable.after.quitting");
#endif
            Mark("second.disable");
        }
    }

    private void OnDestroy()
    {
        if (Role == 1 && incarnation == 1)
        {
            Require(attempt == 0 && quitCallbacks == 0, "scene.unload.is.not.quit");
            originalFirstGone = true;
            Mark("first.unloaded.normally");
        }
        else
        {
            Require(attempt == 2 && quitCallbacks == 2, "destroy.after.broadcast");
#if CRYS_QUIT_EVENTS
            Require(quittingAccepted, "destroy.after.quitting");
#endif
            Mark(Role == 1 ? "first.destroy" : "second.destroy");
        }
    }
}
