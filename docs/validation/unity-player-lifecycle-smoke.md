# Standalone Mono lifecycle gate

A synthetic two-scene test drives the real CrySirror Unity Player. The
fixture generator writes minimal scene payloads and startup tables and
compiles a test MonoBehaviour with the provided player framework. It does
not copy scripts, scenes or art from an installed game. The `.exe` in the
fixture is only the name-based CrySirror selector, not a Unity executable.
No Unity Editor-built project was available for this check.

The probe asserts that BeforeSceneLoad precedes Awake, that Awake sees
the serialized Role rather than its constructor default,
and that OnEnable precedes AfterSceneLoad. The first Start and Update queue
an additive scene load. The second scene has its own Awake, OnEnable, Start
and Update. Two missing-scene unload requests are checked while both scenes
are loaded. Then the first scene unloads, its active script receives
OnDisable and OnDestroy once and the second scene continues with exactly
one scene loaded. The adapter test also checks that the old root no longer
exists and the replacement scene is active.

The exact marker sequence is shared by the desktop and native-adapter gate.
The script records it in a sandboxed PlayerPrefs store because desktop
offscreen mode doesn't print every client log. In adapter tests we read the
same markers through the engine's ordinary console output. Treat absent,
duplicate, reordered, and FAIL markers as failures even if the process exits 0.

## Reproduce

Use a private Managed directory from the same Windows Mono player build,
including its original corlib. The offline source compiler is Mono mcs (6.12
in these runs). The Python utility will not overwrite the output directory.

```sh
qa=$(mktemp -d)
python3 crates/crysirror-unity/tools/lifecycle_smoke/lifecycle_smoke.py \
  --crysirror target/release/crysirror \
  --managed "$UNITY_PLAYER_DATA/Managed" --version 2019.4.9f1 \
  --format 21 --build-target 19 --out "$qa/fixture"
```

Use `--unload-by-index` to exercise the integer overload, not the default
name overload. Omit `--crysirror` for fixture generation alone and pass the
fixture directory as `UNITY_LIFECYCLE_FIXTURE` to this test (fresh adapter state):

```sh
cargo test -j 8 --offline --locked --release -p crysirror-unity --features player --lib \
  player::lifecycle_smoke_tests::standalone_mono_two_scene_lifecycle -- --exact --include-ignored
```

## Observations

All tests ran on arm64 macOS. The original CoreModule SHA-256 values for these
three Windows x64 Mono profiles match independently extracted Windows Mono
Player Support packages. The other framework DLLs, including mscorlib,
come unchanged from the matching installed profiles. The input fixture
manifest contains their individual SHA-256 values.

| Version | Serialized format | Named desktop, before fix | Indexed desktop, before fix | Named / indexed on patched native adapter |
|---|---:|---|---|---|
| 2017.4.24f1 | 17 | 16/16 markers | Null unload operation | 16/16 each |
| 2018.2.21f1 | 17 | 16/16 markers | Null unload operation | 16/16 each |
| 2019.4.9f1 | 21 | 16/16 markers | Null unload operation | 16/16 each |

In the original CoreModule, public `UnloadSceneAsync(int)` MethodDefs
`0600103f`, `0600195b`, and `06001907`, respectively, pass `ldstr ""` at
IL_0001 alongside the index. The native compatibility path previously
selected by index only for a null name. An empty string therefore searched
scene names, returned null and did not enqueue unload. The named route and
invalid selector handling are independent regression controls.

The same six fixtures also used the native adapter in both builds
(`prepare`, `Live::start`, 32 owner ticks). Before the fix, the three named
runs passed and the three indexed runs failed at the same public call.
After the fix all six passed, plus 285 ordinary Unity release tests
(257 ignored, not counted). The patched full desktop executable was not
rebuilt; the desktop column above is the pre-fix build.


## Scope beyond this test

This proves synthetic Mono lifecycle behavior for these exact configurations,
not complete Unity behavior. It does not assert rendered pixels, input, sound
output, process shutdown callbacks, save compatibility, frame rate,
retail game startup or same-version
native Unity equivalence. For that last claim, build and run this source in the
exact Editor/Player release and backend, then compare causal markers and target
scene state. For each release/backend/target, record the original artifact
identity, detect/prepare outcome, which scene objects received actual
callbacks, and exact failure if any. Add matched input/state, frame contents
and PCM only once there are real assertions to compare.

The existing IL2CPP startup evidence is separate. The generic player rejects
scene instance construction before it can exercise these MonoBehaviour
callbacks; a successful static initializer is not a lifecycle pass. There is
no CoreCLR standalone selector in this build. Pre-5.3 profiles requiring
different startup/serialized-file formats need their own original export to
reach this gate. Do not infer these profiles or untested patch releases from
the covered modular Mono rows.
