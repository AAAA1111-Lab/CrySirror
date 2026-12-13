# Unity 2018.2.21f1 internal calls, 2026-12-13

## Scope

The input is the installed Windows Mono player's UnityEngine.*Module.dll set.
The audit in `native::session::framework_icall_inventory` uses an empty engine
and the production binding installer. It counts each internal-call MethodDef
separately. The comparison checks the full module name, MVID and token even
for overloads with the same arity. Both lists contain 6,449 identical
identities. The initial result had 6,279 candidates and 170 unbound. The
rescan has 6,449 candidates and zero unbound, with zero regressions.

A candidate means that dispatch found a handler. It gives no evidence of
numerical parity, supported parameter domains, platform services, or
correctness of pre-existing bindings. In particular, the other 6,279 were
not revalidated here. The scope excludes editor assemblies, package
assemblies, IL2CPP, the CLR BCL and game code. No game, game startup hook,
scene file, user save or external network was used.

## Implementation and evidence boundaries

All paths in this table are under `crates/crysirror-unity/src/native/bind`.
A test of a shared algorithm covers only the stated behavior.

| Area | Implementation | What the harness checks and what remains outside it |
| --- | --- | --- |
| Sprite buffers and projection | `sprite_data.rs`, `material/sprite_data.rs`, `sprite_shape.rs`, `sorting.rs` | Channel allocation, isolation, deformation publication, sorting, curves and concave fill. Initial editable channels may still derive from a quad. Imported tight meshes, packed bones, bevels, corner selection and returned submesh indices need native comparisons. |
| Mesh generation | `mesh/static_batch.rs`, `lines/bake.rs` | Mirrored index order, additional streams, ribbon width, gradients, cap extent and UV distance. No pixel comparison of animated trails. |
| Texture and capture | `material/pages.rs`, `material/volume/seams.rs`, `capture.rs` | Sparse tile bounds and unload, guest writes before and after Apply, aliases, cube edge blending, screenshot scaling. Capture reads the last completed presentation, returning null on the first miss. Only a mono backbuffer exists. External texture handles are engine-owned. |
| CPU jobs and fences | `physics/batch.rs`, `commandbuffer/fences.rs` | Ray hit layout, capacity, producer ordering and completion. No hardware GPU fence or independent async compute queue. |
| Physics and navigation | `physics/geometry.rs`, `physics/body/wheels.rs`, `physics2d.rs`, `nav_settings/validation.rs` | Capsule scale, rotated surface hits, substep drive, brake reversal, friction, navigation validation. The wheel model is a ray suspension approximation. Loaded vehicle dynamics, ground slip and polygon parity still need reference data. |
| Animation | `animation/human_pose.rs` | Asymmetric muscle ranges and sign changes. Humanoid rest-axis construction, ZY roll, center of mass, optimized hierarchy visibility outside public child traversal and full-body retargeting are approximations. |
| Scriptable rendering | `srp.rs`, `srp/context.rs`, `srp/shadows.rs` | Frustum rejection, remapping, caster bounds and cascade geometry. The screen path filters existing static meshes. CPU targets use triangle color, texture and depth. The backend does not provide arbitrary custom shader execution, full state overrides, simultaneous color targets, programmable custom culling planes, hardware stereo or an independent GPU compute queue. |
| Lighting and settings | `indirect.rs`, `tiers.rs`, `shader_variants.rs`, `auto.rs` | SH direction and publication thresholds, tier and compiler bits. Dynamic GI estimates one bounce using emissive bounds. No Enlighten visibility solver. Debug modes and editor variant validation use the available player data. |
| GUI, diagnostics and startup | `imgui/draw/painter.rs`, `runtime/reports.rs`, `splash.rs`, `extras.rs` | Rounded edges, nine-slice UVs, report naming and playback boundaries. Crash reports stay inside client storage. No platform crash integration, editor SceneView or embedded Unity branding. Gizmo icon requests are diagnostic only. |
| Legacy movie | `video/legacy/movie.rs` | Synthetic VP8 frames, pause, rewind, end and looping. No validation of a retail Theora clip or hardware audio. |
| Network | `unet/transport/relay.rs`, `unet/tests.rs` | Domain-local endpoints, relay identity, bandwidth, disconnect, invalid hosts and managed dispatch. No external relay or platform sockets. Full matchmaking, relay slot protocol and prefab ID discovery remain unverified. |
| XR and input | `xr/subsystems.rs`, `xr/tracking.rs`, `runtime/native_events.rs` | Stale handles, tracked controller state, managed event ordering and guest memory. The only provider is the explicit test provider. IOCTL covers device enable, disable, status and sync. The event queue is session-local and does not export the C++ plugin ABI. |
| Loading and object lookup | `assets/patch.rs`, `scenes.rs`, `core.rs` | Platform checks and object access via public wrappers. Patch replacement applies to future loads. No original binary-delta format or reference patch bundle was tested. GUID lookup needs a serialized external file identity. Fast component lookup requires a managed CastHelper reference. |

## Reproduction

Set UNITY_MODULES_2017, UNITY_MODULES_2018 and UNITY_MODULES_2019 to the
three Managed directories for 2017.4.24f1, 2018.2.21f1 and 2019.4.9f1.
The same scanner still checks the other two inventories. A fresh output
directory preserves the earlier inventory. Use the saved initial directory
as BASELINE.

```bash
u=crates/crysirror-unity
export UNITY_MATRIX_DIR="$(mktemp -d)"
export UNITY_RENDER_2018="$UNITY_MATRIX_DIR/RenderBindings2018.dll"
export UNITY_EVENT_PROBE="$UNITY_MATRIX_DIR/NativeEvents2018.dll"
refs=()
for part in Core Animation Physics Vehicles SpriteShape; do
  refs+=("-r:$UNITY_MODULES_2018/UnityEngine.${part}Module.dll")
done
mcs -target:library "${refs[@]}" -out:"$UNITY_RENDER_2018" "$u/tools/RenderBindings2018.cs"
mcs -target:library -r:"$UNITY_MODULES_2018/UnityEngine.InputModule.dll" \
  -r:"$UNITY_MODULES_2018/UnityEngine.CoreModule.dll" \
  -out:"$UNITY_EVENT_PROBE" "$u/tools/NativeEvents2018.cs"
cargo test --config 'profile.release.package.crysirror-unity.codegen-units=16' \
  --offline --locked --release -p crysirror-unity --features player --lib -- \
  managed_render_bindings native_events:: srp:: framework_icall_inventory \
  --include-ignored --test-threads=1 --nocapture
python3 "$u/tools/compare_icall_inventory.py" "$BASELINE" "$UNITY_MATRIX_DIR" --require-zero
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```

The larger regression run also uses the local probes from
[legacy GUI](unity-legacy-gui-2026-12-13.md),
[audio](unity-audio-provider-2026-12-13.md) and
[UNet](unity-net-2026-12-13.md), plus a synthetic multi-frame VP8 WebM in
UNITY_VP8_PROBE. Keep the generated assemblies, module tables and logs in
local validation storage.

## Results on macOS arm64

- The 170 original unbound entries span 57 declaring types. None matches
  a Unity 2018 constant or missing-method fallback row in `player_stubs/rows.rs`.
  The scanner and baseline were unchanged. Earlier fallback
  rows for crash removal and holographic automation were removed so that
  calls use the same live state as the new handlers.
  The comparison also rejected four negative controls covering nonzero
  results, dropped identities, duplicates and inconsistent list lengths.
- Release check with the Unity player feature passed with warnings. The
  selected release suite passed 62 tests with 0 failures, 0 ignored and
  231 filtered out. This includes the original inventory test.
- The managed 2018 harness passed Shape, CameraSettings, GenericAvatar and
  Wheel. Checks include a directional light and light index remapping, a
  wheel without ground contact and steering. The SRP CPU target test
  checked actual pixel writes and depth rejection. The input harness
  checked event delivery. The managed UNet harness reached 124 of 124
  calls in the 2018 network module, counting reachability separately
  from behavior.
- The local outputs are in `target/unity-validation/tier-2018-20261213-extended/`.
  Compare `2018.2.21f1.tsv` to the sibling baseline without the
  `-extended` suffix. The replay script in the output directory depends
  on the session's temporary probe files. The commands above rebuild
  the focused probes from source.
- Rebuilding both C# probes and rerunning the focused subset using the
  release test executable in a fresh inventory directory passed 5 of 5.
  Those 5 are already counted in the 62 above. The comparison again
  reported 170 to zero and no binding regressions.
- The standard locked offline desktop release build completed with
  warnings in 6m 48s including lock wait. The resulting executable was
  checked on disk without launching it. No frame-time claim is made.
