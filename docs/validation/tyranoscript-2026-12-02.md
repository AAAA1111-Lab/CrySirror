# TyranoScript games, headless (2026-12-01 – 12-02)

Implementation: `crates/crysirror-tyrano` (adopt), the shared
`crates/crysirror-html`, the parser in `crates/crysirror-kag/src/tyrano.rs`,
launch detection `crates/crysirror-launch/src/detect/tyrano.rs`. Shared
additions this round: `crysirror-core` `Oscillator::Periodic`/`WaveShape`
and `crysirror-audio` `carriers::shaped` (Web Audio oscillator shapes and
gain automation).

## Compilation

`cargo build --release -p crysirror-desktop` (macOS arm64). Tests:
`cargo test --release -p crysirror-tyrano` (12),
`-p crysirror-html` (9), `-p crysirror-kag` (60),
`-p crysirror-audio --lib` (100, 2 ignored, including the periodic-wave and
gain-automation tests). The API reference was regenerated (fingerprint
`1fa5c0d644882e61`, `tyrano` adapter configuration). The `crysirror-launch`
and `api_docs` results are listed at the end.

## Corpus

Local clones, not distributed: game projects at their default branch
heads, and upstream sample projects exported from release tags of
`ShikemokuMK/tyranoscript`.

| Project | Revision | Detected release | Source of the release |
| --- | --- | --- | --- |
| `hama3ura-dev/ruru_avg` | `4dc3b9c40866` | 6.00 | tag set |
| `cylhah/TyranoScript-Demo` (`public/`) | `890a2e3e7271` | 4.61 | tag set |
| `nil-two/tyrano-example` | `39422304d91d` | 6.00 | readme |
| `negisalt/TyranoScript` (two games in subfolders) | `3811b4e36755` | 6.00 | tag set |
| `tempura17654/tyranoscript_tech_1` | `a51dae9014ca` | 4.55 | tag set |
| `tempura17654/tyranoscript_tech_2` | `6dfc7545c915` | 4.55 | tag set |
| upstream tag `v2.93` | `7ac1963842f0` | 2.93 | readme |
| upstream tag `v3.0.1` | `51ab6fbc3fd0` | 3.01 | readme |
| upstream tag `v450` | `e3fc3f314168` | 4.50 | readme |
| upstream tag `v514` | `e46b9f516d99` | 5.00 | readme ("Ver5.00") |
| upstream `master` | `4868f30bca2d` | 6.00 | readme |

Before the readme was read, ties between releases with identical tag sets
resolved to an older release (the v2.93 tree read as 2.80, v450 as 4.21);
the engine's own readme now decides when it names TyranoScript.

Command: `crysirror play <dir> --headless --no-audio --frames N --capture
out.png [--input-track track.json]` with `CRYSIRROR_TYRANO_AUTOPLAY=250`
(clicks through and takes choices in turn). A 4000-frame autoplay of every
project above reported no errors (no unimplemented tag, no script error,
no inexpressible CSS on the paths reached). The 2.93 and 3.01 samples are
long linear demos that had not reached a choice by frame 4000.

## Behaviour

Earlier in this port (same corpus): title → scenes → glink choices → links
→ end on the 6.00 sample; menu, save and load screens; save, return to
title, load and continue; plugins (`switch`, `progressbar`, `dice`);
camera, layer modes, filters and movies in the technique samples.

New this round:

* `[edit]`/`[commit]` (tech_1 `kaisetsu/15_input_1.ks`, reached with
  `CRYSIRROR_TYRANO_GOTO` and `AUTOPLAY_FOR=goto`). The box shows its
  `initial` value with the input UA border. A click focuses it and opens the
  host text-input session. Typed "太郎", Backspace, then "Ab" gave
  "山田花子太Ab" within `maxchars=8`. Unit test: typing, Backspace, the
  length limit and `[commit]` into `f.who`.
* `[dialog type=confirm]` waits for a button and jumps by it (unit test).
  Remodal markup comes from the page and alertify markup is built for older
  pages.
* `[popopo]` in ruru_avg scene2: per-character settings with entity volumes
  run without error. Blips are generated PCM submitted as `PlayPcm`. Audio
  output itself was not heard (`--no-audio`).
* `[fuki_*]` on a scratch copy of the 6.00 sample with a short scenario
  (not distributed). The bubble is sized to its text beside each speaker:
  akane's with an upward tail and rounded border, yamato's with a left
  tail. Narration uses the `others` style at the top. A click hides the
  bubble until the next text. Unit test: placement from the character, the
  tail sheet and its two triangles, `others`, `[fuki_stop]` restoring the
  window.
* `[xanim]` waits only with `wait=true` and a finite count. `[stop_xanim]`
  holds the element where it stopped. `[kanim]` now keeps its last frame
  (fill-mode forwards) instead of snapping back (unit test).
* Version-specific back-to-title questions and the keyboard/mouse key
  configuration are covered by unit paths only, not by a corpus run.

Not covered: heard audio, physical devices and console targets, visual
chat pages, AR/QR camera tags, lip sync. 3D is in its own section below.

## Launch and API tests

Results of `cargo test --release -p crysirror-launch` and
`-p crysirror-engine --test api_docs`, run after the changes above:

* `-p crysirror-engine --test api_docs`: 8 pass.
* `-p crysirror-launch`: 26 pass, 2 ignored, 1 fail. The failure is
  `detect::tests::circus_recognition_selects_only_the_available_native_profile`,
  the earlier unrelated one also recorded in the cocos2d validation.

## 3D (`kag.tag_three.js`)

Implementation: `crates/crysirror-tyrano/src/three*.rs`. Shared additions:
`Paint::world_view`, `AnimationState.opacity`, `Material.blend_alpha_test`,
the WebGL tone mappings and `Environment.output_transfer`,
`FogModel::smoothstep`, `Falloff::linear` (scene/wgpu, API fingerprint
`9f62c686cdcb7493`); `crysirror-asset` `shapes` and `interchange::three`;
`crysirror-scene` `raycast`; anime.js curves and `Env::replaced` in
`crysirror-html`. The tag profiles now include the parenthesised 5.20/6.00
definitions of `[3d_gyro]`, `[3d_gyro_stop]` and `[3d_debug_camera]`.

Compilation: `cargo check --release --workspace` (libraries, excluding
`crysirror-softpal-kira`, whose tests lack `approx`). Test targets that do
not build on HEAD either: `crysirror-image` `effects` (`rule_table`) and
`crysirror-wgpu` `vfx_integration` (`PbrRenderer::new` arity).

Tests: `-p crysirror-tyrano` 20 (3D: entities and the `world_view` layer,
a held click firing an event, anime.js alternate loops, save/restore
visibility per release, first-person keys, the mouse gyro, the debug
camera drag and close), `crysirror-asset` `shapes` 3 and
`interchange::three` 3, `crysirror-scene` `raycast` 1, `-p crysirror-html`
9, `crysirror-wgpu` `shader_migration` 2, `api_docs` 8. `crysirror-scene`
`input_routes::tests::menu_collision_leaves_ui_journal_and_clock_uncommitted`
fails on HEAD as well (checked in a clean worktree).

Behaviour, headless on macOS (Metal), with a scratch copy of the 6.00
sample (not distributed) holding Khronos' `Fox.glb` and `Box.glb` from
local copies, the sample's own pictures, and a small OBJ/MTL:

* The 3D view sits inside layer 0: the `[bg]` picture shows around the
  objects and the message window draws over them. A textured box turns
  (`[3d_anim loop=true]`), Fox runs its first clip, a red sphere and an
  `akane` sprite face the camera. A click on the sphere at `[s]` jumped to
  `*clicked`, and `[3d_hide]` faded it.
* A second scene (`material_type=lambert`, ambient 0.4, directional 0.8,
  fog 800–3000): Fox switched to `Run` (`[3d_motion]`), the OBJ pyramid
  with its MTL colours, a lit image plane, `[3d_text_new]` "Hello 3D",
  a cylinder fogged at 1700 units, the JSON placeholder block (#D98D85)
  for a missing file, and a red point light tinting what faces it.
* The same first scene as 5.20 and 5.15 (readme version changed): no
  6.00 size normalisation (the fox at `scale=100` fills the corner, as
  upstream), 5.20 ambient only and unencoded output, 5.15 lit from above;
  the click event fires in both (5.20 click, 5.15 nearest-object click).

The 4000-frame autoplay of all twelve corpus projects after these changes
reported no errors (no corpus game uses 3D). Not covered: heard
positional sound, video textures (no game or sample with a 3D video),
save/load through the menu screens with a 3D scene (unit-tested only),
touch input, XR/AR.

### Shared additions for the remaining 3D tags (2026-12-02)

API fingerprint `7fd94ad2ac7009e1` (docs/api/CHANGES.md): World `lines`
geometry, `Camera.orthographic`, `ShaderEffect` `vertex_color`,
`view_normal` and `toon_step`, `Material.tone_mapped`/`base_color_linear`,
`AnimationState.tone_mapped`, `AudioParameters.spatial_distance` with the
mixer's `inverse_clamped` law, and `InputSourcesFrame.extended_keys`
(desktop host maps G, K, O, P, U, X, Y, minus and plus).

Compilation: `cargo check --release --workspace --exclude
crysirror-softpal-kira`. Tests: `-p crysirror-tyrano` 22 (adds the
TransformControls drag with snapping and the pm write-back, and the
orthographic camera arguments), `crysirror-asset` (vertex colours),
`crysirror-audio` lib 103 (adds the clamped inverse distance law),
`crysirror-html`, `crysirror-wgpu` lib and `shader_migration`,
`api_docs`.

Behaviour, headless on macOS (Metal), scratch scenes in the 6.00 sample:
`[3d_helper]` grid and axes, a point-light helper, the `[3d_debug]`
translate handles over the box, a `material_type=normal` box in packed
normal colours, a `toon` sphere, a JSON triangle with vertex colours, the
stats panel. With and without `[3d_scene tonemap=ACESFilmic]` the
`tonemap=false` sprite and the normal box sampled the same pixels (within
one 8-bit step). An orthographic `[3d_init]` drew a box with upstream's
45/aspect bounds. The 4000-frame corpus autoplay reported no errors after
these changes. Not covered: heard positional sound and dragging the
handles with a real mouse (unit-tested only), Raptex update files (no
sample).
