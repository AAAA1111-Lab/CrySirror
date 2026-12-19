// SPDX-License-Identifier: MPL-2.0
using System;
using UnityEngine;
using UnityEngine.SceneManagement;

// Same authored script for the compatibility fixture and original Player.
public sealed class LifecycleSmoke : MonoBehaviour
{
    public int Role = -7;
    private static Scene first;
    private static AsyncOperation load, unload;
    private static int holdFrames, disableCount, destroyCount, loadCount, unloadCount;
    private static bool initialized, released, finished, aborted;
    private int updates;
    private static Canvas CanvasModule() { return null; }

    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSceneLoad)]
    private static void Before() {}
    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
    private static void After() {}

    private static string trace = "";
    private static void Mark(string name)
    {
        Debug.Log("CRYSHOLD:" + name);
        trace += name + "\n";
        PlayerPrefs.SetString("activation_trace", trace);
        PlayerPrefs.Save();
    }

    private static void Require(bool ok, string label)
    {
        if (ok) return;
        aborted = true;
        Mark("FAIL." + label);
        throw new InvalidOperationException(label);
    }

    private void Awake()
    {
        Require(Role == 1 || Role == 2, "serialized.role");
        if (Role == 2)
        {
            Require(released && disableCount == 0, "second.awake.after.release.before.unload");
            Mark("second.awake");
        }
    }

    private void OnEnable()
    {
        if (Role == 2) Mark("second.enable");
    }

    private void Start()
    {
        if (Role == 2) Mark("second.start");
    }

    private static void OnLoadComplete(AsyncOperation op)
    {
        Require(op == load && op.isDone && op.progress == 1f && released, "load.completion.state");
        Require(++loadCount == 1 && disableCount == 0, "load.completion.once.before.unload");
        Mark("load.completed");
    }

    private static void OnUnloadComplete(AsyncOperation op)
    {
        Require(op == unload && op.isDone && loadCount == 1 && destroyCount == 1, "unload.completion.state");
        Require(++unloadCount == 1, "unload.completion.once");
        Mark("unload.completed");
    }

    private void Update()
    {
        if (aborted || finished) return;
        updates++;
        Require(updates < 1200, "timeout");
        if (Role == 2)
        {
            Require(released && gameObject.scene.isLoaded, "second.update.live");
            if (updates == 1) Mark("second.update");
            if (unloadCount == 1 && updates >= 3)
            {
                Require(!first.IsValid() && SceneManager.sceneCount == 2, "old.scene.removed");
                Require(SceneManager.GetActiveScene() == gameObject.scene
                        || SceneManager.SetActiveScene(gameObject.scene), "second.can.be.active");
                finished = true;
                Mark("pass");
            }
            return;
        }
        Require(disableCount == 0 && destroyCount == 0, "first.update.live");
        if (!initialized)
        {
            initialized = true;
            first = gameObject.scene;
            Require(first.isLoaded && SceneManager.sceneCount == 1, "initial.scene");
            Require(SceneManager.UnloadSceneAsync(first) == null && first.isLoaded, "last.scene.rejected");
            Mark("last.scene.rejected");

            load = SceneManager.LoadSceneAsync(1, LoadSceneMode.Additive);
            Require(load != null && !load.isDone && load.allowSceneActivation, "load.enqueued");
            load.allowSceneActivation = false;
            Require(!load.allowSceneActivation && !load.isDone, "activation.held");
            load.completed += OnLoadComplete;
            Mark("load.held.queued");
            return;
        }
        if (released) return;
        Require(!load.isDone && SceneManager.GetActiveScene() == first, "first.active.while.held");
        if (load.progress < 0.9f) return;
        Require(load.progress <= 0.90001f, "activation.plateau");
        if (unload == null)
        {
            Require(first.isLoaded && !SceneManager.GetSceneByBuildIndex(1).isLoaded, "held.load.not.live");
            Mark("load.at.0.9");
            // A pending activation is not a substitute for a loaded scene
            // when checking whether the last live scene may be unloaded.
            Require(SceneManager.UnloadSceneAsync(first) == null && first.isLoaded,
                    "held.load.does.not.count.as.loaded");
            Mark("last.scene.still.rejected.while.held");
            var anchor = SceneManager.CreateScene("HoldAnchor");
            Require(anchor.isLoaded, "anchor.loaded");
            Mark("anchor.loaded");
            unload = SceneManager.UnloadSceneAsync(first);
            Require(unload != null && !unload.isDone && unload.progress == 0f, "unload.accepted.behind.hold");
            Require(first.IsValid() && !first.isLoaded, "unloading.reported.but.still.live");
            unload.allowSceneActivation = false;
            Require(unload.allowSceneActivation, "unload.has.no.activation.switch");
            Require(SceneManager.UnloadSceneAsync(first) == null, "duplicate.unload.rejected");
            Mark("unload.queued");
            unload.completed += OnUnloadComplete;
        }
        else
        {
            Require(!unload.isDone && unload.progress == 0f, "later.op.cannot.pass");
            Require(first.IsValid() && !first.isLoaded && disableCount == 0 && destroyCount == 0, "old.scene.still.ticks");
            if (++holdFrames == 4)
            {
                Mark("first.updated.four.frames.while.unload.queued");
                released = true;
                load.allowSceneActivation = true;
                Mark("load.released");
            }
        }
    }

    private void OnDisable()
    {
        if (Role != 1 || aborted) return;
        Require(released && loadCount == 1 && ++disableCount == 1, "first.disable.once.after.release");
        Mark("first.disable");
    }

    private void OnDestroy()
    {
        if (Role != 1 || aborted) return;
        Require(disableCount == 1 && ++destroyCount == 1, "first.destroy.once.after.disable");
        Mark("first.destroy");
    }
}
