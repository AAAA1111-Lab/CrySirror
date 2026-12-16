# Installed Unity Mono bindings: 2017.4 and 2019.4

This check uses the Windows player modules from three installed games and
CrySirror's production binding installer. It does not launch the games.
Each row is a MethodDef identified by its module, MVID and token. The
compared manifests have identical identities, including overloads.

| Installed game | Engine | Audited declarations | Unbound before → after |
| --- | --- | ---: | ---: |
| Emotion Creators | Mono 2017.4.24f1 | 6,118 | 216 → 132 → 121 → 48 |
| AI-Syoujyo | Mono 2018.2.21f1 | 6,449 | 0 → 0 |
| Koikatsu Sunshine | Mono 2019.4.9f1 | 7,679 | 394 → 327 → 191 → 0 |

A dispatch candidate is not a guarantee of parity. Of the changed rows,
84 in 2017.4 and 67 in 2019.4 moved from unbound to candidate, with no
binding regressions. The integrated macOS arm64 Release run passed 68
selected CPU tests. Two other, pre-existing SRP tests were not run in that
selection because their synthetic custom-pipeline fixture was unavailable.

## Behavior checks

- **2017.4 input:** the original managed wrappers deliver a 20-byte event
  header with distinct update and event callbacks, and receive a separate
  guest event-queue identity. The tests cover exact queued bytes, lifecycle
  callbacks, device-ID and connection events, and the no-provider cases.
  They do not establish real HID configuration, haptics or external native
  queue ABI. The existing 2018.2 managed input test still passes.
- **2017.4 render buffer and log:** installed managed surface accessors
  verify stable color aliases and distinct depth identity. The value is a
  CrySirror-owned handle, not a host graphics pointer. The old log entry
  preserves Unicode and applies the retail null/CR/CRLF rules.
- **2017.4 legacy networking:** the managed `NetworkViewID` and configuration
  comparisons cover 103 original code cases for ID equality/formatting and
  two settings, plus 65 original cases for seven additional configuration
  pairs. An installed `NetworkView` test also matches 25 Wine observations
  of local group, synchronization, and observed-component properties. Local
  ViewID lookup preserves registration order and matches original component
  activation, cloning, and destruction. No peer allocation, replication,
  or external service behavior is claimed. The unassigned ViewID returns
  a genuine managed null in the inactive branch. The legacy proxy password
  tests cover unset, Unicode, length and embedded-NUL handling without
  contacting a network service. In-memory incoming settings were tested
  with synthetic Unicode and byte boundaries. On macOS the independent raw
  system clock also matches the original when game time and frames stop.
- **2017.4 AssetBundle requests:** 110 original-player file and memory
  cases distinguish optional stripped type-hash validation from mandatory
  platform/header/CRC checks. Does not implement the separate stream
  pathway. Single-pair same-CAB manifest patching matches cold dependency
  remapping, warm object invalidation and count-mismatch behavior. This
  does not support arbitrary resource bundle patching.
- **2017.4 SRP sorting:** the installed original managed API agreed with
  36 original cases. This covers camera activation, prior-frame matrix
  latching and conventional/reversed clip-depth profiles; it does not
  verify the full SRP pipeline or GPU output. The non-XR culling
  parameter builder matches 56 original payload/error cases and the
  installed managed output layout. A separate manual Camera.Render test
  uses the installed SRP manager in eight small scenes against original
  output: visible lights, light indices, shadow caster bounds and result
  lifetime. The original spot, point (all six faces) and directional shadow
  matrix tests verify CPU values but not shadow drawing; directional only
  covers standard symmetric mono cameras. Managed camera setup and
  sync/async command buffers apply on Submit, including queued snapshot
  retention across edits and release. Built-in cubemap DrawSkybox matches
  25 original callback observations, and managed ReadPixels confirms
  color changed on the supported CPU offscreen path. Automatic rendering,
  GPU, custom sky and backbuffer calls remain out of scope. The original
  light-index encoder was compared against the managed stride-4 CPU
  ComputeBuffer path, including bounds and cumulative remapping.
- **2017.4 player settings:** the installed `GraphicsSettings` wrapper
  reads 81 defined bits across the three D3D11 tiers using the actual
  serialized `globalgamemanagers`. The original `UnityAdsSettings` platform
  query is independent of the Ads enabled flag and returns true on this
  player. Neither check implies a working ad provider.
- **2017.4 humanoids:** `HumanTrait.HasCollider` follows the authored
  skeleton/bone mapping instead of querying scene physics. `Avatar.GetZYRoll`
  uses the original per-bone normalization and asymmetric muscle limits.
  The installed managed wrappers match 880 collider cases and 750 roll
  evaluations. `Avatar.GetZYPostQ` selects the four authored axis modes and
  was checked using 1,320 original rows across five mappings. General
  humanoid retargeting remains unverified. Handler construction and
  disposal preserve separate real owned resources, with disposed and invalid
  Avatar cases tested. Input sampling matches 184 original rows from two
  authored rigs. SetHumanPose writes actual bone transforms on verified
  direct-axis rigs (288 original rows, including hand/twist cases), with
  another 156 direct-reference and 321 linked translation-degree rows.
  Scoped GetHumanPose matched 2,280 original output lanes (including 320
  finger lanes) without mutating the rig. It rejects unsupported profiles
  before writing outputs. General retargeting and AvatarBuilder remain unbound.
- **2017.4 realtime GI groundwork:** the actual Karaoke archive links 35
  live receivers to two systems and validates packed CPU source textures.
  Original registration and additive atlas numbering match, including
  single-system loss when a source file is missing. Solver output and
  SetEmissive remain unimplemented; this added no API bindings.
- **2019.4:** installed managed wrappers test the 2D normal angle filter,
  copying and normalizing the audio low-pass curve, and five value-noise
  and curl-noise entry points. The second batch tests the distinct mutable
  input buffer (including stale and undersized guest pointers), original
  sprite vertex streams and repacking, and five Perlin/curl entry points.
  The next batch tests domain-owned Baselib allocation, reallocation, and
  freeing (ordinary/aligned), and six cellular, curl and Voronoi noise
  entry points. Numeric IPv4/IPv6 conversion also passes through the original
  managed definitions using a checked guest buffer. No Baselib page or socket
  support is implied.
  The managed SRP camera and sky commands queue until Submit, and their
  command buffers are retained as snapshots. This does not verify XR,
  complete SRP culling, or the rendered frame.
  The three local UnityConnect URLs preserve independent reads and writes,
  empty defaults and the original short/long ASCII and Unicode boundaries.
  The installed KKS management file lacks the settings object; these APIs
  do not connect to or configure any external service. The two
  CrashReportHandler user-metadata calls reproduce the original local map
  behavior; they do not collect reports, persist data, or transmit it.
  Three 2019 SpriteRenderer entry points work for audited position streams:
  an installed KKS sprite fixture verified both buffer overloads, bounds,
  deactivation and rejection after the source buffer is freed. GPU
  rendering and other stream layouts were not verified. The HEVC
  capability query uses the actual decoder; 8- and 10-bit fixtures match
  existing RGB reference samples, with previous VP8 pull also passing.
  For the splash lifecycle, the installed public Stop handles immediate
  and invalid enum cancellation, including invalidating a queued draw.
  Explicit FadeOut now resets its original half-second clock, and the
  supported CPU background uses the original fade curve. Installed KKS
  PlayerSettings also exercises explicit Begin/SetTime on its default
  preview timeline. Original built-in logo art and custom playlists were
  not verified. The global shader keyword registry matches original
  startup keys/types, non-allocating query, and register-on-use behavior,
  including the global 256-slot limit. Local names/types and indices
  derive from original serialized shader pass tables; the five built-in
  shader controls verify ownership and global fallback. Command-buffer
  registration and unverified shader profiles remain out of scope.
  These are not hardware, title, shader-image, or level acceptance tests.

## Additional same-version checks

- Emotion Creators: the single-sample ARGB32/D24 render-pass sequence
  clears and stores real color and depth at submission. Managed readback
  matched RGBA [77, 140, 186, 255], with 512 retained depth values at 0.625.
  Different extents and foreign depth targets are rejected before mutation.
- Three legacy DrawRenderers entry points execute the measured offscreen
  static Unlit/Color path, including ShaderTag selection and depth
  comparison/write for both state overloads. Pixel readback confirms
  retained depth across Submit. Other materials, GPU parity, shadows,
  in-subpass drawing, and non-depth state overrides are not covered.
- Koikatsu Sunshine: Light.Reset and ReflectionProbe.Reset restore
  the measured live settings observed in the original retail player.
  Enabled state, object identity, and the owning transform are preserved.
  Full renderer cache behavior has not been claimed.

- Emotion Creators: AvatarBuilder constructs direct 15–22-role humanoid
  Avatars. Eight original valid rigs and four invalid descriptions were
  checked through the installed managed wrappers; valid Avatars support
  public HumanPoseHandler Get and Set. Hands, face, TDoF, and rigs with
  an outer parent are outside this builder profile.

- Koikatsu Sunshine: the configured render-pipeline list returns the
  default first and non-null per-quality assets in level order. Duplicate
  references are retained, and per-quality settings persist when switching
  levels. The fixture matches 13 original-player checkpoints; this does
  not imply automatic SRP GPU rendering works.

## Remaining boundaries

- 2017.4.24f1: the 48 Substance `ProceduralMaterial`/`ProceduralTexture`
  declarations remain. They need either a Substance graph runtime
  (proprietary) or serialized class 185/186 samples to map the stored
  inputs and baked textures; the installed EC data has neither (see below).
- 2019.4.9f1: no unbound rows remain after the two completion passes
  below. Several families are bound without an installed behavior test;
  they are listed per pass.
- An API matching a declaration does not prove every input profile works.
  Preserve the real behavior fixtures and keep launch, interactive gameplay,
  and memory acceptance separate. The Emotion Creators character selector
  freeze and the roughly 3 GiB memory target have not been closed.

## 2019 completion pass

This pass reduced 2019.4 from 327 to 191 unbound rows (136 bound, no
binding regressions in any version; 2017.4 and 2018.2 are unchanged). Each
of the 327 was located
in the KKS `UnityPlayer.dll` registration table; all are registered and
none returns a constant, so none could be closed as absent from the
player. The handlers follow the decompiled original bodies. No original
player ran in this pass, so there is no same-run comparison against
retail output. The analysis files stay local.

Rows bound in this pass, by family:

- Device settings: graphics-jobs and present sync points (zero, as the
  base device constructor leaves them), debug sleeps, depth memoryless
  mode, paper white, the Enlighten upgrade flag, and 2019 radiance-probe
  and DynamicGI material flags. (`materialUpdateTimeSlice` was bound in
  round 2.)
- Diagnostics and reports: `NativeAssert` is compiled out of the release
  player; errors and warnings log, and `ForceCrash` ends the session. The
  crash-log ring starts at 10 lines, with a maximum of 50.
- Absent services:
  - Coverage reports disabled because the player has no
    `-enableCodeCoverage` flag.
  - Remote-config helpers see only the null map.
  - The integrated subsystem registry is empty because no provider
    manifests ship.
  - AndroidJNI string calls return an empty string.
  - The VR test mock updates only registered nodes.
  - WSA controller and hand queries return the player's constants.
- Rendering:
  - The 2019 scriptable pipeline ABI covers culling parameters, native
    culling rows, index maps, shadow matrices, split data, queued draws,
    shadow draws, passes, stereo and OnRenderObject. Automatic 2019
    routing runs when `GraphicsSettings` names a pipeline.
  - Also bound: `GraphicsFence`, a GraphicsFormat `SparseTexture`,
    cubemap external handles, the built-in realtime probe update and
    `Gizmos` no-ops.
- Data paths:
  - Baselib page allocation.
  - `VFXExpressionMesh` vertex lanes.
  - Sphere, capsule and box cast batches.
  - Scene-handle batch reads.
  - Legacy `VideoPlayback` frame count and frame/time seeks.
  - TilemapCollider2D and SpriteShapeRenderer serialized properties.

Behavior checks in the installed KKS modules use the original managed
wrappers:

| Test | Covers |
| --- | --- |
| `installed_kks_2019_device_settings_diagnostics_and_coverage` | sync points, debug-settings marshalling, log levels, ForceCrash, Coverage, null fences, crash-log bounds |
| `installed_kks_2019_baselib_pages` | page-size info, zeroed aligned pages, page-state range and state errors, invalid size/count/alignment, release and double release |
| `installed_kks_2019_cull_writes_native_rows_through_original_wrappers` | `TryGetCullingParameters` defaults and normalized planes, `Cull` writing a 116-byte VisibleLight row, index map size, row release |
| `installed_kks_2019_vfx_expression_mesh_reads_vertex_lanes` | stride, channel offsets, float lanes and the invalid-vector default on a mesh built through the managed API |
| `installed_kks_2019_pull_video_keeps_texture_frame_and_owner` (extended) | frame count and frame/time seeks on a local synthetic 5 fps, five-frame VP8 stream |

These rows have no test yet: sweep batches, scene-handle batches, 2019
draw/pass/stereo replay, subsystem, WSA and VR-mock paths, sparse and
cubemap external textures, and the DynamicGI flags. Baselib pages do not
fault on Reserved or NoAccess memory. The 2019 SRP rows reuse the 2018 CPU
cull model; GPU output and full SRP culling remain unverified.

## 2019 completion pass, round 2

This pass bound the remaining 191 2019.4 rows and 84 of the 132 2017.4
rows, with no
binding regressions in any version. As before, the handlers follow the
decompiled KKS/EC `UnityPlayer.dll` bodies and no original player ran.

- Asset bundles: recompression to uncompressed or runtime-LZ4 UnityFS
  (format 7, 128 KiB blocks) with the player's result codes and texts;
  `Lz4HC` and LZMA targets raise its ArgumentException. Patching and the
  compatibility flag are bound for 2018.2 and 2019.4.
- Audio:
  - DSPGraph (57 rows) on the ABI of the last native-backed package,
    `com.unity.audio.dspgraph` 0.1.0-preview.5. It covers handles, command
    blocks applied at the next mix, kernel execution through job
    reflection data on the player's NativeAudioData layout, parameter and
    attenuation keys, update requests, node events, the root mix and
    `ReadMix`. Both execution modes run synchronously on the mixer
    thread.
  - Audio output hooks receive BeginMix/EndMix for each DSP buffer of
    real time, over a silent stereo buffer. Their result streams to the
    host as one PCM ring voice. The player's 8/16-bit provider reads
    raise its "Not Implemented." UnityException.
  - Clip sample providers decode `[start, end)` of a loaded persistent
    clip, with loop and allow-drop. AudioSource registration plays a
    provider as a ring voice at the source volume.
- Rendering:
  - Ray tracing behaves as on a device without support.
  - BatchRendererGroup batches are culled through the managed callback
    and drawn as instances.
  - UIElements UIR buffers and ranges are presented as GL triangles,
    with the overlay repaint callback.
  - Also bound: `TextNative`, the immediate-mode painter, `SpriteShape`
    generation, the `SpriteRendererGroup`, screenshot-to-RenderTexture,
    shader warm-up, and DynamicGI time slicing.
  - VFX Graph systems are not simulated, so effects report no live
    particles and culled, and cameras need no VFX buffers.
- Physics 2D: `Collider2D.CreateMesh` merges the collider shapes, snapped
  to the player's 1e7 grid with 60-segment arcs. The player uses Clipper
  and libtess2. Here the shared lyon tessellator merges with the same
  non-zero rule, so the covered area matches but the triangle layout and
  the name hash input differ.
- Other 2019 rows:
  - Avatar human descriptions and exposed-reference resolution.
  - Managed particle job data.
  - Baselib registered UDP sockets with the player's error explanation
    format.
  - UNet relay and encryption entries.
  - Legacy video audio tracks.
- 2017.4: shadow draws and the three stereo calls of the 2017
  scriptable render context, `DynamicGI.SetEmissive`, and six UNet relay
  calls with the same ABI as 2018.2.

- 2017.4 legacy networking (73 rows, `legacy_network/peer.rs`): the
  EC `NetworkManager` local state. `InitializeServer` makes player 0 the
  server and sends `OnServerInitialized`. Server view IDs are allocated
  from 1. `Instantiate` clones locally and assigns the views. RPCs to the
  server run locally, buffered RPCs are kept, and `Destroy` and
  `DestroyPlayerObjects` remove the instances.
  - The constructor defaults are unset addresses ("0.0.0.0"), facilitator
    port 50005, tester 10737 and proxy 10746. Diagnostics use the
    player's strings.
  - The RakNet wire protocol is not implemented, so a connection
    attempt fails on the next frame (`OnFailedToConnect`). The master
    server and the connection tester fail the same way, and no remote
    player exists.
  - Not from the player: the master server port 23466, the one-frame
    failure timing, and the RPC lookup, which matches by name and arity
    without the `[RPC]` attribute check.

Tests added: `recompressed_archive_reads_back` (stored and LZ4 round trip),
`dsp::graph` interpolation, attenuated root mix and traversal order,
`overlapping_shapes_merge_into_one_area` and
`explanation_matches_player_format` and
`installed_ec_2017_legacy_peer_server_and_failed_connect` (defaults, server
view IDs and ownership, a failed connect, the tester). The installed KKS/EC checks listed
above, and the 2017 SRP tests, pass again after this pass, 14 in total.
These rows have no test yet: DSPGraph kernels against a real package
build, output hooks, clip providers, UIR, BRG, SpriteShape, TextNative,
the painter, ray tracing, particle jobs and the 2017 shadow/stereo replay.

## Emotion Creators procedural assets

Metadata-only inspection covered 63 top-level serialized files and 613
serialized entries across all 572 installed `abdata` UnityFS bundles.
None of the 645,030 object records used class ID 184, 185, or 186
(Substance archive, procedural material, or procedural texture). This does
not exclude baked textures, user mods, or objects constructed at runtime.
The retail player reports Substance supported; CrySirror does not currently
provide that procedural graph runtime.

For a fresh inventory, set `UNITY_MODULES_2017`, `UNITY_MODULES_2018` and
`UNITY_MODULES_2019` to the three original `Managed` folders and use an
empty output directory:

```sh
export UNITY_MATRIX_DIR="$(mktemp -d)"
cargo test --locked --offline --release -p crysirror-unity \
  --features player --lib framework_icall_inventory -- --ignored --nocapture
```

Do not infer the state of the separate IL2CPP backend, ability to reach
playable gameplay, or memory usage from these numbers.
