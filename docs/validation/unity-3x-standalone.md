# Unity 3.x standalone validation

## Implementation

Dot's format-8 standalone, compact Mono, static mesh and inline audio work
was ported from the historical runtime handoff and Stage 136. The code
selects Windows x86 Mono **3.0.0f5** or **3.1.0f4** using the standalone
serialized build layout and the original UnityEngine module version ID.
The CLR uses the original installed compact framework assemblies. Engine
selection checks compatibility and retains the existing CLR admission policy.

The adapter resolves slot zero to `mainData` and later slots to numbered
level files. Original scripts run in CrySirror's CLR with native object
identity and scene lifecycle. Static mesh and material data use CrySirror's
render path. The original inline audio headers select bounded PCM16 WAV or
Vorbis decoding through the existing mixer and task system. Unknown stripped
object layouts and unrecognized script field tails report an unsupported
layout.

## Compilation and runtime

The Release test target and the launcher passed compilation with the Unity
player enabled. On both original managed profiles, authored fixtures loaded
the blue first scene from `mainData`, read a Unicode TextAsset, switched
to the green second scene on Space, and saved the callback trace when
Escape requested exit. Scene shutdown released the session's resources.
Separate geometry tests matched the topology and vertex channels of all nine
stock meshes and loaded Cube through the original public Mesh APIs. The
scene's render packet used the stock Cube and Diffuse material.

The rebuilt desktop also launched both authored installs through game
detection, drew the stock Cube on Metal, switched to the second scene,
and halted at frame 47 with guest exit code 0. The six captures for each
profile agreed with Dot's reference colors and pixel counts. Both runs
captured 39,168 stereo samples per channel at 48 kHz and produced the
expected WAV and Vorbis playback and stop intervals. A muted fixture
produced zero PCM. An incorrectly labeled PCM clip failed before the first
frame with an invalid RIFF header. The audio output was captured offline.

The Rust suite returned 251 passes, 248 fixture-dependent skips, and one
existing UNet failure (`unet_profile_does_not_override_managed_wrappers`).
The same failure reproduces on the pre-port test binary. The Python Unity
schema tooling test passed. A later Release run passed all 254 ordinary
tests after the obsolete UNet registration was removed.

## Fixture setup

Extract the original Windows standalone `Managed/UnityEngine.dll` and
`Data/Resources/unity default resources` from the matching Unity installer,
and the companion Mono `unity` profile DLLs into a local fixture input
directory. The installer and its contents stay outside the repository.
[Unity 3.0 and 3.1 installer archive](https://discussions.unity.com/t/early-unity-versions-downloads/927331)

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py \
  3.0.0f5 "$ORIGINAL_MANAGED" "$FIXTURE_ROOT" --compare-profiles
UNITY_3_FORMAT8_BOOT="$FIXTURE_ROOT" \
  cargo test --release --locked -p crysirror-unity --features player --lib \
  original_compact3_boots_authored_format8_player -- --ignored --nocapture
```

For the geometry fixture, generate a separate output directory with
`--builtins "$ORIGINAL_DEFAULT_RESOURCES"`. Use it with
`original_compact3_scene_emits_stock_cube_geometry`. Repeat the setup with
`3.1.0f4` and its corresponding original files. The C# source and generated
scene inputs are authored fixtures. Original template executables take no
part in managed execution.
