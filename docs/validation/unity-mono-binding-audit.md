# Unity Mono internal-call audit

The inventory loads original standalone engine assemblies as metadata and
registers the bindings for their release and platform. Each row identifies
a module and MethodDef token. A candidate matches a registration. Its native
behavior still requires a fixture or an original-game comparison.

## Reproduce one profile

Use a fresh output directory and the original standalone Mono Managed
directory. The audit supports `win32`, `win64`, `linux64`, and `macos`
profiles.

```sh
UNITY_FRAMEWORK_VERSION=6000.7.0f1 \
  UNITY_FRAMEWORK_BACKEND=mono UNITY_FRAMEWORK_TARGET=linux64 \
  UNITY_FRAMEWORK_DIR="$ORIGINAL_MANAGED" UNITY_FRAMEWORK_OUT="$NEW_OUTPUT_DIRECTORY" \
  cargo test --release --locked -p crysirror-unity --features player --lib \
  standalone_framework -- --ignored --nocapture
```

## December 20 binding pass

The first scan covered 36 standalone profiles. It counted 228,405
declarations, 126,397 registration candidates and 102,008 unbound
declarations. The same API can contribute rows in several releases.

The adapter ported Dot's framework audit and his Physics2D, material,
renderer, light probe, time, input, and scene async binding packets.
Seventy-five focused Release cases passed across the exercised original
managed profiles. The fixtures cover:

- Legacy Win64 raycasts, linecasts, world-space point velocity, rigid-body
  transforms and property-block snapshots.
- Linux Mono material properties and render queues, renderer state, owned
  light-probe counts, typed input spans and double-precision time.
- Linux Mono 2023.2 scene loads by name and index and public unload.

The Physics2D fixtures exercise runtime-created bodies with negative
Transform IDs. Each Unity session now owns the simulation used for its
queries and updates. The Linux input surfaces check that a string span
belongs to guest memory before reading it.

## Transform and RectTransform

Dot's typed Transform and RectTransform bindings reuse the existing world
pose and UI layout operations. They check the managed receiver and the exact
type in each guest by-reference slot before calling those operations.

The Release fixtures passed on the original Linux Mono modules from
2023.1.22f1, 2023.2.22f1, and all eight audited Unity 6 branches. They ran
public CIL for local and world poses, point and direction conversions,
parented transforms, and RectTransform fields and dimensions. The layout
fixture also passed as a control on 2019.4.40f1. The regular Unity suite
passed all 254 tests.

## Camera, lights, probes, lines and audio source fields

The adapter shares Dot's typed property route between the exact Linux Mono
2023.1.22f1 and 2023.2.22f1 modules and the audited Unity 6 releases. The
2023 AudioSource accessors additionally check the matching AudioModule.
The accessors feed the existing camera, draw packet, probe selection,
line geometry, and audio mixer operations.

All five original CIL fixtures passed on each of the ten profiles. They
cover camera values, point-light radiance and masks, reflection-volume
ranking and box projection, indexed line positions and ribbon geometry,
and audio source activation and mixer controls. The AudioSource mixer reads
the same nested listener overrides that its managed setters update. The
regular Unity suite passed 256 tests in this build.
