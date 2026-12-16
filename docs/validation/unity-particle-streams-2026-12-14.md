# Particle movement and programmable billboards · 2026-12-14

## Contract

The Mono adapter maps serialized modules and live property overrides to
the same VFX data. CPU emitters accumulate distance across calls that do
not reach a fixed tick. The birth path uses a fractional rate and samples
the distance curve at the emitter phase. World simulation adds velocity
at birth or adds displacement using the current emitter velocity and the
particle-age curve. Local-space particles follow their transform, in line
with [Unity's velocity inheritance contract](https://docs.unity3d.com/es/2017.4/ScriptReference/ParticleSystem.InheritVelocityModule.html).
The source here is transform motion. Rigidbody velocity, exact birth times
inside a simulation tick, and historical transforms for a late script
readback remain outside this check.

[Grid animation](https://docs.unity3d.com/ru/2018.3/Manual/PartSysTexSheetAnimModule.html)
uses a start phase, per-particle age, curves, cycles, row selection and
seeded flips. Sprite lists require individual rectangles and remain
diagnosed. The standard CPU sprite path publishes discrete tiles. Program
draws can also read the next tile and interpolation factor.

Desktop camera-facing particles select translated vertex and fragment
programs by their pass and input layout. Shared VFX publishes the target
entity within the emitter's client. The renderer expands six vertices per
particle into float4 streams and retains one resizable GPU buffer per
draw. A missing draw is diagnosed. The standard renderer skips those
particles to prevent duplicate blending. CPU expansion is limited to
65,536 particles and eight channels per draw. At that limit the staging
array is 48 MiB and the power-of-two buffer is 64 MiB, plus ordering
indices, uploads and any previous buffer awaiting GPU completion.

Position, color, normal and the default two texture-coordinate streams
are supported. Arbitrary custom stream layouts, mesh and stretched
particle programs, multi-pass transparent feedback and GPU simulation
of the new motion modules are not covered. The screen sample is the
opaque scene before transparent draws. Unsupported shader translation
still reports fallback or omission. No game, shader asset name or
object ID is used to select this path.

## Independent checks

The tests use generated data and synthetic render inputs. No game process
or save data is required. The programmable GPU harness supplies WGSL
directly and does not establish DXBC parity for a third-party shader.

On macOS arm64, the simulation test group passed all 13 checks, including
fractional path length, motion during sub-tick calls, the two inheritance
modes, local-space exclusion, per-particle age and changing the sheet
without resetting live particles or emission phase. Seven Unity tests
passed. They cover field conversion, stream signature selection and
curve/multiplier property routing. One constructs SM4 vertex MOV and
pixel MAD instruction streams, links them by semantic, checks nonadjacent
TEXCOORD inputs against the renderer layout and validates both WGSL
stages with Naga. That translation test is independent of the GPU
harness. No managed game script was executed.
A managed setter/getter round trip through a shipped player remains
untested. The generated API fingerprint is `bf4dde054085641e`. All eight
API reference checks passed.

All 16 VFX render tests passed, including the tests that require an
offscreen adapter. These exercise depth fade, tile selection, indirect
particle sorting, heat displacement, ribbons and sprite compositing.
The separate programmable draw passed with Cargo release and the
offscreen adapter. This gives 37 distinct particle checks across the
four groups, excluding the API reference checks.

The offscreen program test uses a synthetic wall and a particle in a
64×64 render target. Red carries particle color. Green is sampled from
the opaque wall and gated by a comparison of the wall and background
reversed depth values. Blue combines tile coordinates and the fractional
blend value. The active pixel read [137, 255, 166, 255] at (48, 32) on
the first frame and (36, 32) on the second. The previous location and
both locations after clearing read [0, 0, 0, 255]. The first harness
attempt supplied a camera at an invalid project location. The test now
sets it via the public scene command before ticking.

### Reproduction

From the workspace root, use a GPU-capable host. The VFX render suite
writes its diagnostic images to `target/verification/vfx-render`.
The following Cargo commands reproduce the test selections. To avoid
blocking the shared build queue, the extended unit, simulation, VFX render and API
test binaries were also linked directly with `rustc --test` against the
local Cargo release dependency artifacts.

```sh
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- particles::tests:: billboard_signature particle_multiplier_sources --test-threads=1
cargo test --offline --locked --release -p crysirror-vfx --test unity_shuriken
cargo test --offline --locked --release -p crysirror-wgpu --test vfx_render -- --include-ignored --test-threads=1
cargo test --offline --locked --release -p crysirror-wgpu --test billboard_program -- --ignored --nocapture
cargo test --offline --locked --release -p crysirror-engine --test api_docs
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```

### Desktop build

The final locked offline release build linked `target/release/crysirror`
on macOS arm64 with warnings. Calling the binary with `--help` returned
exit code 0. Gameplay, other platforms and frame time remain unverified.
