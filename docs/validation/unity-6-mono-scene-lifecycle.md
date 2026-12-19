# Unity 6 Linux Mono scene lifecycle

## Implementation

Dot's scene handle, queued public unload, serialized public load, and
default marker work was ported to the Unity adapter. Scenes use the
original managed layout, including the wider EntityId representation. The
load path reads scene names from bounded VM-owned UTF-16 storage. It
preserves activation gates and ordered load and unload operations.

Default ProfilerMarker registration and lookup use a catalog local to the
managed runtime. For the exact **6000.7.0f1 Linux x64 Mono** player, the
verified native order calls the managed quit veto before
`OnApplicationQuit`. A canceled request leaves the scene live, and an
accepted request sends the managed commit event before releasing the scene.

## Release tests

| Scope | Verified behavior |
| --- | --- |
| 6000.0.85f2, 6000.1.17f1, 6000.2.15f1, 6000.3.30f1, 6000.4.12f1, 6000.5.11f1, 6000.6.12f1, 6000.7.0f1 | Sixteen runs using original Mono assemblies and two authored serialized scenes. Both scene selectors, a Unicode name and a build index, produced the same 19 ordered markers in each version |
| The same eight profiles | Original CIL creates and retrieves a named default ProfilerMarker. Unknown names and separate runtimes preserve distinct catalog state |
| The same eight profiles | The original public scene-unload wrapper completes its AsyncOperation and preserves objects in the other scene |
| 6000.7.0f1 | Thirty ordered markers cover managed veto, cancellation during the object callback, accepted quit with code 23, and scene cleanup |

The fixtures run the original managed wrappers in CrySirror's CLR and
exercise the native adapter session. The release tests model the Linux
player's observed behavior on a macOS host.

The Desktop CLI also opened the Linux x64 Mono layout using the authored
6000.7.0f1 fixture and the original managed assemblies. On an Apple M4 Max
with headless Metal output, the session halted at guest frame 6 and reported
guest exit code 23. The original native executable was not run.

Set `UNITY_FRAMEWORK_DIR` to the matching original Managed directory,
`UNITY_SUPPORT_DIR` to the accompanying support assemblies, and
`UNITY_FRAMEWORK_VERSION` to the exact release. Set `UNITY_LOAD_FIXTURE`
to Dot's corresponding authored scene or quit fixture directory.

```sh
cargo test --release --locked -p crysirror-unity --features player --lib \
  unity6_public_additive_load_and_unload_runs_serialized_lifecycle -- --ignored
cargo test --release --locked -p crysirror-unity --features player --lib \
  unity607_native_linux_order_guest_quit_reaches_session_exit -- --ignored
```

The mounted scene metadata and scene-move routes also passed nine Release
cases on 2023.2.22f1, 6000.0.85f2 and 6000.7.0f1. The original CIL reads
the live name and path, creates and renames a runtime scene, rejects changes
to the name of a saved scene, and observes distinct null and empty results.
The public test changes active scenes, unloads both runtime and saved scenes,
and reaches `Halted` with guest exit code 47. Scene-move tests verify the
original typed ownership path and reject moving a child or moving to an
unavailable destination. The moves retain the original hierarchy and managed
wrapper identities.
