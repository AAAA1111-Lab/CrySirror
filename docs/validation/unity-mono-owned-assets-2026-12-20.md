# Managed asset references in recent Unity Mono players

CrySirror runs the original Mono public wrappers for `AudioSource.clip`,
`AudioSource.resource`, `AudioSource.generatorObject`, `Renderer.sharedMaterial`,
`Renderer.sharedMaterials`, `Renderer.GetSharedMaterials`, and
`SkinnedMeshRenderer.rootBone` and `.bones`. The implementations adapt Dot's
owned-asset and skinned-renderer bindings. The original managed signatures,
module identities, and Linux build target determine which bindings install.

A renderer's material population preserves order, null slots, and identity.
Returned arrays are independent snapshots. The list route mutates only the
validated guest list's own storage. A skinned renderer's root changes the
coordinate space used for its retained bone palette. Bone-array access
preserves null slots and live Transform identity across managed collection.
The AudioSource routes return the current clip or supported audio resource
through the existing owned object marshaller.

Forty Release tests passed with the original Linux Mono framework assemblies.
Each of the four asset families was exercised on 2023.1.22f1, 2023.2.22f1,
6000.0.85f2, 6000.1.17f1, 6000.2.15f1, 6000.3.30f1, 6000.4.12f1,
6000.5.11f1, 6000.6.12f1, and 6000.7.0f1. The tests use original managed CIL,
assert authoritative CrySirror asset state, and exercise an extracted draw's
material slots or bone palette for the applicable renderer routes. The test
assemblies are supplied locally through `UNITY_FRAMEWORK_DIR` and
`UNITY_FRAMEWORK_VERSION`.

## Material matrices and texture transforms

Two Release cases passed on each of the ten original Linux Mono profiles
listed above. They exercised the original `Material` matrix and texture
wrappers, then checked the retained material state and the renderer's shader
uniform values for texture scale, offset and dimensions. The tests inspect
the uniform data before GPU submission.

## Renderer matrices, sorting, lightmaps and property blocks

Twelve focused Release cases passed across 2023.2.22f1, 6000.0.85f2
and 6000.7.0f1 using the original Linux Mono managed modules. Dot's
Renderer bindings share the live state used to prepare draw packets.
The cases exercise live static-batch transforms, sprite sorting, baked
lightmap indices and atlas coordinates, and property block snapshots for
the renderer and individual material slots. They verify slot clearing
when materials are removed and release renderer state when its owning
object is destroyed. The rendering assertions inspect CPU output.

## Runtime AudioClip creation and PCM

Ten focused Release cases covered the original public CIL in Linux Mono
2023.1.22f1, 2023.2.22f1 and eight Unity 6 branches. Each created a
resident stereo AudioClip, used its original getters, wrote samples across
the wrap point, and read back the exact interleaved values. The adapter
uses checked guest spans and protects playback snapshots. The tests also
check cleanup after an unsupported streaming request, and retirement of
the native asset and its PCM. Imported FSB5 metadata uses the bounded
single-record frame count parser. The audio test here observes PCM storage
before device submission.

## Unity 5.5.6f1 Win64 materials and shader globals

Seven focused Release cases compare the original Mono wrappers with the
recorded stock Win64 runs. They cover typed material and global shader
floats, vectors, colors, matrices, list-backed properties, texture scale
and offset, and texture identity and retirement. They also check which
runtime property values survive Material copying and its saved-property
constructor. The original three-argument Cubemap constructor allocates
through the adapter's shared cubemap storage. These cases check retained
CPU state and original diagnostics.

## AudioSource transport and mixed output

Thirty-eight focused Release cases passed with the original Linux Mono
managed wrappers and authored audio assets. Eight Unity 6 profiles
exercised play, delay, rewind and stop. Ten profiles each exercised
pause/resume, pitch changes, and playback after writes to imported
decompressed PCM. The owner read the completed mixer cursor before
dispatching guest updates. The tests compared exact stereo samples,
verified silence during pause and delay, and checked continuation on
the same host channel after pitch changes. The output was the host
mixer's PCM buffer.
