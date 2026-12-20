# Unity 4.7.2f1 Win64 development standalone bootstrap

## Original profile

- The [Unity 4.7.2 Windows installer](https://beta.unity3d.com/download/UnitySetup-4.7.2.exe)
  contains the Win64 development `UnityEngine.dll` with module version ID
  `108ad77e-e8e6-4212-a56e-1b6e5d20ee03`. Its player and symbol file share
  debug GUID `30c47b1f-607a-4da1-8275-8178c18dd4d9` and age 1.
- The player accepts serialized formats up to 9. The editor build-target enum
  assigns Win64 target 19. BuildSettings registers slot zero as `mainData`
  and formats the remaining names as `level%d` with the build index minus one.
  The packaged default resources retain the separate format-9 `4.6.4p4`
  stamp and platform 5.
- The streamed BuildSettings reader at `0x1402002e0` reads a scene vector,
  15 one-byte flags, two aligned strings and an integer class map.
  The MonoManager redirect at `0x14016afa0` reads the script-pointer set and
  assembly-name vector. PlayerSettings at `0x1402210d0` places a cursor
  pointer and hotspot vector ahead of the dimensions. Camera at `0x140064de0`
  appends target display, aligned HDR and occlusion flags, convergence and
  separation. The level loader at `0x14021b3b0` sends the legacy
  `OnLevelWasLoaded` message. The shipped MonoBehaviour constructor
  entry at `0x1409b36e0` returns immediately.

## Implementation

CrySirror uses its native session for the historical file names, CLR objects,
typed component lookup, render packets, keyboard events and preferences.
The selected stripped layout covers the startup managers, GameObject,
Transform, Camera, MonoBehaviour metadata, MonoScript, TextAsset and
[verified scalar script fields](unity-historical-script-fields-2026-12-20.md).
Other script tails, unverified native classes and resource dependency preloading
remain unsupported. The admitted managed module is the Win64 development
variation. Full game startup and device output remain unverified.

## Compilation and behavior

Run from the repository with `mcs` available. Use a fresh output directory.
The original framework directory contains the Win64 development
`UnityEngine.dll` plus the installer's CLR 2.0 `mscorlib.dll`, `System.dll`,
`System.Xml.dll`, `System.Configuration.dll`, `System.Security.dll` and
`Mono.Security.dll`.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py 4.7.2f1 "$UNITY_47_MANAGED" "$UNITY_47_FORMAT9_BOOT"
export UNITY_47_FORMAT9_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_47_boots_authored_format9_player -- --ignored --nocapture --test-threads=1
```

The Release fixture passed with the original managed framework. It checks
the launcher probe's 320×240 dimensions, the original component-query IL,
TextAsset content, input-triggered `level0` load, blue and green camera clear
packets, lifecycle order `ARE0SUUKDXBF1TWWVQdx`, accepted status 0, and the
persisted teardown marker. The existing 3.0, 3.1 and 3.5 scene fixtures and
3.5 inline audio fixture also passed against this loader.

The exact managed image has 3,053 InternalCall declarations. The bootstrap
run recorded 2,262 dispatch candidates and 791 unbound declarations,
including overloads. A candidate identifies a matching dispatch signature.
