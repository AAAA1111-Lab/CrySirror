# Unity 3.5.7f6 Win64 standalone bootstrap

## Original profile

- Unity 3.5.7 Windows installer, standalone Win64 target 19, with the
  `UnityEngine.dll` module version ID
  `15687c97-1e78-43b1-9a72-8c5f0ad49c85`.
- Native Win64 player and its shipped symbol file identify the `mainData`
  layouts. BuildSettings uses address `0x1401bef10` in the original PE image,
  MonoManager `0x14020fea0`, PlayerSettings `0x1401d93d0`,
  and ResourceManager `0x1401eda10`. Additional scenes start at `level0`.
- The same package includes `3.5.3f3` target-5 built-in format-9 resources.
  Their stripped MonoScript schema is shared with the target-19 player.
- Camera's streamed transfer at `0x140075c90` adds a final HDR byte.
  AudioClip at `0x140038300` reads a 32-bit stream mode before its data.
  AudioSource at `0x140048410` retains the older narrow inline-clip pointer.
  The exact managed image uses the direct PlayOneShot and Stop native routes.

## Implementation

CrySirror owns managed execution, scene loading and teardown, input, render
packets, sample decoding, and saved preferences. The standalone player uses
the established native world and rendering paths for verified scene objects.
The component array routes preserve the original typed-array option, and the
Camera and AudioSource shortcut properties query their component owner.

The authorized fixture uses only the original framework DLLs and authored
data. The native executable and symbols were inspected as files. The
stripped player admits the [verified scalar script fields](unity-historical-script-fields-2026-12-20.md).
Other script tails, unverified native classes, resource dependency preloading
and external AudioClip stream mode remain unsupported. Full game startup
remains unverified for this profile.

## Compilation and behavior

Run from the repository with `mcs` available. The original managed directory
contains the Win64 `UnityEngine.dll` plus the installer's CLR 2.0
`mscorlib.dll`, `System.dll`, `System.Xml.dll`, `System.Configuration.dll`,
`System.Security.dll` and `Mono.Security.dll`. Use private fresh output directories.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py 3.5.7f6 "$UNITY_35_MANAGED" "$UNITY_35_FORMAT9_BOOT"
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py 3.5.7f6 "$UNITY_35_MANAGED" "$UNITY_35_AUDIO_BOOT" --audio
export UNITY_35_FORMAT9_BOOT UNITY_35_AUDIO_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_35_ -- --ignored --test-threads=1
```

Both Release tests passed with the original managed dependencies. The boot
fixture asserts the detected 320×240 mode, original IL component queries,
TextAsset contents, input-triggered scene replacement, blue and green camera
clear packets, lifecycle order `ARE0SUUKDXBF1TWWVQdx`, accepted status 0,
and release of the session and save marker. The audio fixture decodes 128
authored PCM16 frames at 44,100 Hz and calls the original managed
`PlayOneShot(clip, volumeScale)` and `Stop()` paths to check one-shot ownership.

The adapter audit counted 2,169 InternalCall declarations. Dispatch exposed
1,539 candidates and 630 unbound declarations after the component changes.
A candidate identifies a matching dispatch shape and does not establish
handler parity.
