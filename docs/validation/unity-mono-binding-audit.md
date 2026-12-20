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

Repeating the original 36-profile scan after the component, transform,
historical camera and property changes found 127,541 candidates and
100,864 unbound declarations across the same 228,405 rows. This is a
net gain of 1,144 candidate rows. The count includes repeated declarations
across releases and is separate from the behavior tests above.

## Physics2D overlaps, shape casts and live bodies

The Win64 Mono fixtures passed ten focused cases across 4.3.4, 4.5.5,
4.6.9, 4.7.2f1 and 5.5.6f1. They exercise overlap depth ordering, layer masks,
oriented shapes, and circle and box casts. The 5.5.6f1 fixtures also exercise
the original capsule queries. The nonallocating overloads preserve unused
caller array slots.

Forty focused cases passed across the two audited Linux Mono 2023 profiles
and eight Unity 6 branches. The original CIL wrappers query live Rigidbody2D
coordinate conversions, point velocity and center of mass. Position and
rotation update the live body before the fixed step publishes its pose to the
Transform. The tests also cover sleep and wake, live collider bounds and
properties, attached-body identity and transforms. All 256 regular tests
passed in the same Release build.

With this pass the original 36-profile comparison found 127,934 candidates
and 100,471 unbound rows. The wider scan also loaded 2.0.0, 2.1.0, 2.5.1,
2.6.1, 4.7.2f1, 5.6.2f1 and 5.6.7f1. Across the 43 profiles there were
248,051 declarations, 143,030 candidates and 105,021 unbound rows.

## Mounted Mono primitive colliders and CharacterController

Dot's 3D collision bindings passed twelve focused Release cases across
2023.2.22f1, 6000.0.85f2 and 6000.7.0f1 using the original Linux Mono CIL.
Box, sphere and capsule settings feed retained collider shapes and queries.
The fixtures exercise closest-point results, trigger filtering, inherited
activation, and retirement. The two older profiles also exercise their
original Collider.Raycast hit layout. The CharacterController fixtures
exercise explicit movement, live transforms, collisions, flags, and velocity.
Movement history belongs to the controller's owning world. The same build
passed 265 ordinary tests.

## Unity 6.7 scene root collections

Four focused Release cases passed with the original 6000.7.0f1 Linux
Mono CoreModule and an authored scene. The public array and list overloads
report the owning scene's root objects in order. The cases cover additive
scene isolation, caller-owned buffers, resizing and clearing, and
membership after unload. Native boundary cases verify type and domain
ownership before writing the supplied array or list.

## Declarations absent from original Windows players

Eight focused cases reproduced Dot's original Win64 Mono exception probes
for 5.6.2f1, 2017.1.5f1, 2017.2.5f1, 2017.3.1f1, 2017.4.24f1, and
2018.1.9f2. These player binaries leave specific Android JNI and legacy
CSS declarations unregistered. CrySirror reports the original managed
MissingMethodException for the verified profile and preserves the
caller's by-reference values. The registry audit labels such declarations
`native-unavailable`. The label uses the original module identity,
MethodDef token, and Windows x64 build target.

The expanded metadata scan at this stage covered 67 profiles with
366,168 declarations, 246,407 registration candidates, 1,180 confirmed
native absences, and 118,581 unbound declarations. Each profile contributes
its own rows. Candidate counts do not establish runtime correctness.

## December 20 integration scan

The final bare scan counted 367,093 declarations across 68 profiles,
including Unity 1.6.2. It found 247,549 registration candidates, 1,326
confirmed native absences and 118,218 unbound rows. The scan loads metadata
without mounting a Player scene. Some bindings require a mounted standalone
profile and appear in the separate behavior evidence.

The [mounted Line/Trail cases](unity-mono-ribbon-2026-12-20.md) passed all
12 targeted checks. The final integration build also passed 269 ordinary
tests, 224 mesh and renderer cases, and 18 Canvas cases.
