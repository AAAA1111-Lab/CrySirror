# Deferred standalone Windows Mono application quit

Unity's [2017.4 quit message](https://docs.unity3d.com/2017.4/Documentation/ScriptReference/MonoBehaviour.OnApplicationQuit.html)
runs before player termination; [2017.4 CancelQuit](https://docs.unity3d.com/2017.4/Documentation/ScriptReference/Application.CancelQuit.html)
can cancel that exit from the message. Later profiles add [wantsToQuit](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Application-wantsToQuit.html)
and [quitting](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Application-quitting.html).
The original Win64 UnityPlayer binaries establish the ordering for these
profiles: broadcast the legacy instance message, test cancellation, and
emit the commit event on the accepted path only.

| Win64 Mono | Native function RVA | Broadcast | Veto | Commit event |
|---|---|---|---|---|
| 2017.4.24f1 | 4D8BA0 | 4D8BF0 | flags at input manager +14C/+14D | no managed event |
| 2018.2.21f1 | 4DDFC0 | 4DE01A | 4DE029 and flags +14C/+14D | 4DE082 |
| 2019.4.9f1 | 7931A0 | 793204 | 793223 and flags +154/+155 | 79327B |

The native 2019.4 broadcast iterates a snapshot of object IDs; its
active hierarchy check at RVA 77AEBB calls the same predicate as the managed
get_activeInHierarchy icall. Callbacks on disabled components on those active
objects are not equivalent to updates, so do not use the Update filter.
Unity 2019.4 CoreModule MethodDef 06000201 calls 06000200 with zero.
The explicit int icall queues the requested exit code at +158; the native
caller captures the code before invoking the shutdown callbacks. The
CrySirror host's Halted yield has no process exit-code transport; diagnostics
retain the accepted request code without claiming to return it from the OS.

## Behavior boundary

Consume the actual guest Application.Quit request on the Player tick after
the call returns. Send OnApplicationQuit to active, scene-owned or persistent
objects, including disabled script components. Re-enter the original managed
wantsToQuit and quitting bodies where these exact profiles have them. Veto
keeps the player live; retry sends a new broadcast. Multiple requests before
one boundary or during an accepted callback do not create another shutdown.
Use the ordinary scene-object OnDisable/OnDestroy path after acceptance and
then report Halted. A normal scene unload does not send OnApplicationQuit.
The supported standalone desktop host already exits a native game when all
VM sessions halt. No OS window-close, forced termination, pause/focus,
editor, other build targets, or native device-output changes in this patch.
Application.Unload remains distinct and is not interpreted as Quit.

## Reproduce and interpret

Use the exact original Managed directory from the matching standalone Win64
Mono build. The two-scene lifecycle fixture generator is in the workspace.
The extra authored quit C# script is compiled against those supplied files,
not shipped with any engine DLLs. Run on macOS in an isolated scratch root:

```sh
qa=$(mktemp -d)
python3 crates/crysirror-unity/tools/lifecycle_smoke/quit_fixture.py \
  --version 2019.4.9f1 --managed "$UNITY_PLAYER_DATA/Managed" --out "$qa/quit"
UNITY_QUIT_FIXTURE="$qa/quit" CRYSIRROR_CLR_LLVM_CACHE=0 \
  cargo test -j 8 --offline --locked --release -p crysirror-unity --features player --lib \
  player::quit_smoke_tests::native_guest_quit_broadcasts_before_halt -- --exact --include-ignored
```

The stock desktop executable in all three profiles ran 32 frames without a
quit message. The authored state gate reported that it had no veto callback.
The patched test uses the real Unity adapter registry, host Runtime,
original modules and two generated native-format scenes. It checks a normal
unload followed by an additive reload, both scenes' callbacks before
destruction, a disabled-but-active script receiving the message, version
appropriate veto then retry, duplicate and reentrant requests, and a
managed exception that does not strand shutdown. Any ordinary callback
exception is still logged. The guest's MonoBehaviour CIL is executed,
not substituted.

All three patched profiles reach Halted at adapter frame 5 with the old
fixture host instead continuing to frame 32. Unity 2017.4 records 13
expected markers with CancelQuit. Unity 2018.2 and 2019.4 each record 15
with the native order of the two managed events. One intentional callback
exception is logged in each run, and post-Halted ticks do not run the VM
again. The accepted request codes are 0, 0 and 7. All six previous scene
lifecycle cases and 285 ordinary tests pass (258 ignored). The last
release-profile build used opt-level 0 for the Unity crate and no LTO, not
a performance configuration. This does not assert patched desktop
binaries, physical application close, or original Unity execution of the
synthetic scenes.

The port also passed the authored quit fixture with the original **5.5.6f1**
Win64 assemblies. The monolithic UnityEngine profile supplies the
MonoBehaviour constructor entry for an already attached script. The test
recorded 14 ordered callbacks and state markers, including a normal scene
unload, cancellation of the first quit, and destruction after the second.
CrySirror halted at frame 5 with guest exit code 0.

The same fixture passed with the original **5.6.2f1** and **5.6.7f1** Win64
Mono assemblies. Dot's profile checks match the exact original module for
each release. Both players reached frame 5 with guest exit code 0 and 13
ordered markers through the canceled request and the accepted retry.
The profile tests also exercised mismatched modules and build targets.

The two Win64 profiles also passed Dot's stripped 5.6 `BundleGate` fixture
through the standard `crysirror play` desktop entry point. Its `level0`
scene contains no embedded class trees. CrySirror admitted 16 built-in class
layouts from the matching scene and managers. Each run matched the 16 original
lifecycle markers, including the pre-scene callback, canceled first request,
continued update, and second accepted request followed by disable and destroy.
The macOS arm64 host rendered using Apple M4 Max Metal in headless mode.
Both guest sessions reached `Halted` at frame 3 and the host exited with code 0.

The original Linux Mono CoreModules for 2023.2.22f1 and 6000.0.85f2 have a
separate order. CrySirror latches the requested code, runs the managed veto,
and still sends `OnApplicationQuit` for a rejected request. The request
flags control whether the loop resumes. An accepted request sends the
managed committing event once, tears down the scene and retires the VM.
Four Release cases passed across the two profiles using the original wrappers
and an authored scene. Both Win64 5.6 profiles and the separate 6000.7.0f1
Linux profile used their independently verified order.
