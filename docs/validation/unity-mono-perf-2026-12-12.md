# Unity Mono memory, timing and API checks on 2026-12-12

## Scope and changes

The working tree was based on main 4e861bdb with other work in progress.
These are local Apple Silicon measurements. The baseline was the pre-change
release executable on disk. The comparison uses the desktop release rebuilt
with the changes below, before the separate Sprite physics path work.

* Blit reuses uniquely held RGBA buffers and precomputes source coordinates.
  Shared and self-referential blits retain source pixels. The regression compares
  bytes with scalar sampling including flips, clipping and unusual dimensions.
* The renderer retires the CPU mip images of exclusively held, automatically
  prepared generated GLBs after upload. Immutable external images and GLBs
  remain reimportable. Other consumers, leases, pins and explicit tickets
  prevent the transfer. GPU sharing keys include allocation identity and sRGB.
* Live Unity textures with large inline images (at least 256 KiB) read a
  checked subrange of the original asset through the stream path. Normal
  TypeTree inspection and external sidecars retain their original semantics.
* TextAsset, web, MessagePack and stream paths use packed bytes. Stream
  expansion zeroes newly exposed bytes. CLR array creation and reversal avoid
  expanding byte buffers to arrays of runtime values.
* Canvas, SortingGroup and Renderer use TagManager layer names and IDs.
  Sprite projection uses layer rank, order and camera masks including bit 31.
  A missing built-in shader mapping in 2017 can resolve by class and exact
  shader name in the other built-in resources.
* AssetBundleManifest hashes use the name-to-ID map and stored 16-byte hash.
  The 2017/2018 static and 2019 injected ABIs differ. AnimatorClipInfo resolves
  clip instance IDs and null. The CLR Stream.ReadExactly byte-array overload
  handles intrinsic streams, offsets, short reads and overlapping buffers.
  The bounded Unity Mono BinaryFormatter path consumes one byte-array or string
  record per call and leaves trailing records and sentinels readable.

## Desktop release

Each row is one fresh process, muted, JIT flag off, isolated state, 1,100 frames
without input. The filesystem cache was not flushed. Other development tasks
were running. Elapsed time includes setup and teardown. No texture resolution,
render scale, frame count or scene density reductions were used.

Windowed Metal, MiB from Darwin proc_pid_rusage sampled every 100 ms.
Peak is the largest lifetime maximum reported. Late memory is the median
physical footprint over the interval 4 to 1 seconds before the last sample.
The trace buffer wrapped. The final column covers only the retained intervals
between desktop.present events, so it cannot establish a full-run percentile.

| Player | Wall s before → after | Peak MiB | Late MiB | Tail median ms (intervals per run) |
|---|---:|---:|---:|---:|
| AI | 52.57 → 42.35 | 6899.0 → 5907.3 | 5793.7 → 4720.6 | 32.11 → 17.39 (20) |
| KKS | 21.45 → 21.34 | 2357.0 → 2345.4 | 2282.6 → 2270.6 | 10.66 → 10.71 (422) |

A separate AI baseline window gave 5726.3 MiB late. Its footprint snapshot
and the optimized window both showed 2111 MB of owned unmapped graphics
memory. Malloc Large went from 2051 to 1305 MB and Malloc Small from 1284 to
1025 MB in those snapshots. These are components of process memory. Do not
add the graphics values to the total on unified memory hardware.

Headless Metal, all 1,100 CPU vm.step samples per run. These timings exclude
presentation. The last frame PNG was byte-identical within each pair.

| Player | Wall s | Peak MiB | Median ms | P95 ms | Worst ms |
|---|---:|---:|---:|---:|---:|
| AI 1920×1080 | 44.29 → 34.89 | 6819.9 → 5862.0 | 20.70 → 11.16 | 21.91 → 12.38 | 5058.55 → 4957.92 |
| KKS 1280×720 | 21.87 → 21.57 | 2301.1 → 2293.4 | 10.07 → 10.21 | 12.58 → 12.28 | 4267.37 → 4203.54 |

* AI PNG SHA-256 `2a70575a7a435bd95fcfd4c8edb6acf6dc039d87ed3bcafc27150fe2b3118941`
* KKS PNG SHA-256 `0d7ecbab3f84fc814a4aa56ef601d8901ddb4561268dc9c7e6a406f9053e462c`

In separately instrumented AI runs, aggregate Graphics.Blit self time over
1,521 calls fell from 8777 to 1569 ms. The 10,469 PngFile.GetPngSize calls
fell from 8845 to 2960 ms. One EnviroSkyRendering.LoadNoise3dTexture call
still took 3327 ms inclusive. KKS showed little change. No repeated scene
cycle, leak, physical input latency or JIT benefit was established.

At AI frame 1100 (Title + map_title, 4695 objects), the intermediate build
and the inline texture change both reported 410628 managed objects with
323034140 payload bytes and 112664860 bytes of RGBA textures. Serialized
field bytes fell from 616510103 to 252420633. This diagnostic counts field
payloads separately from heap payloads and does not estimate process memory.

## Reproduction

Use a fresh directory for each command and an installed player executable
as GAME. Capture and profile outputs stay outside the source tree.

```sh
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
export CRYSIRROR_CLR_LEAF_JIT=0
qa=$(mktemp -d)
target/release/crysirror play "$GAME" --no-audio --frames 1100 \
  --data-dir "$qa/window" --profile "$qa/window.json"
target/release/crysirror play "$GAME" --no-audio --frames 1100 --headless \
  --data-dir "$qa/headless" --capture "$qa/title.png" > "$qa/run.json"
```

Repeat separately with CRYSIRROR_CLR_HEAP_REPORT and CRYSIRROR_CLR_METHOD_PROFILE
set to two distinct file paths for attribution. The timings above exclude
these extra reports.

## Behavior checks

The Unity library release suite passed 125 tests with 107 opt-in tests
skipped. The runtime async_assets suite passed 12 tests including automatic
model transfer, reimport and protection of explicit tickets. The installed
checks below run separately in isolated Mono sessions. The raw binding
counts include declarations outside the paths reached by these games.

| Data and modules | Sorting layers | Verified manifest hashes | Internal MethodDefs | Binding candidates | Unbound |
|---|---:|---:|---:|---:|---:|
| EC 2017.4.24f1 | 1 | 382 | 6118 | 5618 | 500 |
| AI 2018.2.21f1 | 3 | 392 | 6449 | 6007 | 442 |
| KKS 2019.4.9f1 | 1 | 366 | 7679 | 6846 | 833 |

Candidates include incompletely implemented handlers. Some unbound private
calls are covered at a higher managed layer. Neither column gives a count
of working or missing game behaviors. See the [earlier API survey](unity-dotnet-api-2026-12-06.md)
for the reference scope and the seven absent dev36 test inputs.

The resource harness releases preloaded manifests in its own test session,
then opens the specific base archive. The first loaded manifest can belong
to an expansion. The harness compares all hash strings with a separate
sequential decode of the serialized class 290 object. It also tests animation
clip identity and null, plus TextAsset byte isolation and UTF-8 on 2018 and
2019. The graphics harness checks extracted vertex colors and ordering
after a masked sprite is excluded. It checks layer properties through the
original managed wrappers. The tests use installed assemblies with CrySirror
native bindings. No retail Unity executable was used as a rendering oracle.

Run for each player with UNITY_MONO_DATA set to the installed *_Data directory.
Set the extra compiler define only for 2018 and 2019.

```sh
qa=$(mktemp -d)
export UNITY_QA_PROBES="$qa" UNITY_QA_STATE="$qa/state"
export CRYSIRROR_UNITY_ICALL_MATRIX="$qa/bindings.tsv"
mkdir -p "$UNITY_QA_STATE"
src=crates/crysirror-unity/tests/fixtures
m="$UNITY_MONO_DATA/Managed"
define=
# For 2018 and 2019 use define=-define:TEXT_ASSET_STRING
mcs -out:"$qa/FormatterSequence.exe" "$src/FormatterSequence.cs"
mono "$qa/FormatterSequence.exe"
mcs -target:library -out:"$qa/Unity2D.dll" -r:"$m/UnityEngine.CoreModule.dll" \
  -r:"$m/UnityEngine.UIModule.dll" "$src/Unity2D.cs"
mcs $define -target:library -out:"$qa/UnityResources.dll" \
  -r:"$m/UnityEngine.CoreModule.dll" -r:"$m/UnityEngine.AssetBundleModule.dll" \
  -r:"$m/UnityEngine.AnimationModule.dll" "$src/UnityResources.cs"
cargo test --release --offline --locked -p crysirror-unity --features player --lib \
  installed_2d -- --ignored --test-threads=1 --nocapture
cargo test --release --offline --locked -p crysirror-runtime --test async_assets
```

The .NET 8 stream harness ran as the same DLL on CoreCLR, Runtime::new and
Runtime::with_game_config. It checks parameter names, partial output and
position on EOF, zero-fill and growth, array reversal, multidimensional
indices, and aliased and separate copies across 64 KiB. Custom Stream
subclasses and the Span overload are outside this check. FormatterSequence
has a separate stock Mono reference and does not exercise arbitrary graphs.

```sh
qa=$(mktemp -d)
dotnet new console --no-restore -n IO -f net8.0 -o "$qa"
cp crates/crysirror-dotnet/tests/fixtures/StreamReadExactly.cs "$qa/Program.cs"
dotnet run -c Release --project "$qa/IO.csproj"
export STREAM_READ_EXACTLY_DLL="$qa/bin/Release/net8.0/IO.dll"
cargo test --release --locked --offline -p crysirror-dotnet --features managed-runtime \
  --test stream_read_exactly -- --ignored
cargo test --release --locked --offline -p crysirror-clr --test array_buffer_profiles \
  --test packed_elements --test file_stream_mode --test serialized_array_types \
  --test buffer_memory --test base64_buffers --test binary_primitives --test managed_sequences \
  --test half_bit_converter --test mono_list_fields --test file_move
export CLR_REFERENCE_PROFILE="$UNITY_MONO_DATA/Managed"
cargo test --release --locked --offline -p crysirror-clr --test array_buffer_profiles \
  --test mono_list_fields --test managed_sequences --test serialized_array_types \
  --test buffer_memory -- --ignored
```

The selected CLR suites passed 15 ordinary tests plus six installed-profile
tests per player, 18 installed executions total. The stream harness is
additional. These results do not measure total BCL coverage.

## Sprite follow-up

Five existing Sprite registrations previously discarded changes or returned
zero. GetPhysicsShapeCount, Internal_GetPhysicsShapePointCount,
GetPhysicsShapeImpl, OverridePhysicsShapeCount and OverridePhysicsShape now
use the sprite's own m_PhysicsShape paths. The original public wrappers in
all three CoreModules check all input arrays before resizing, reject paths
shorter than three points and check indices on reads. The stored paths
remain independent of the visual mesh.

The added Unity2D.Render checks reproduced stage 11 on the earlier KKS
binding. All four installed_2d tests then passed on each of EC, AI and KKS
(12 executions). The shape test replaces two paths, mutates the source,
reads into a nonempty list twice, checks that an invalid replacement preserves
the prior quad, clears all paths and checks the managed bounds exception.
This covers the shape API. It does not establish automatic alpha-contour
generation or simulation of a 2D rigid body. FormatterSequence also checks a
65,539-byte payload, an empty string and an intentionally truncated record.

Additional installed checks covered collection memory, sprite atlas ownership,
mip edits and bilinear sampling, and reading an authored mip. All four passed
on each player. The KKS compressed-mip test also passed. EC read 256 of
5,460 bytes for mip 2, AI and KKS each read 4,096 of 87,408 bytes. The
streamed mip test compares decoded RGBA against the same data read in full.
These 13 installed checks and the shape follow-up used a test binary linked
with the existing release dependencies and thin LTO while Cargo was busy.

After the shape change, the desktop release with SHA-256
`4d2ca7572dfe7ecd2b51f3a110654b80cbb59c132e57bf930b3231bb6d52c111`
completed both 1,100-frame headless runs again. Both PNGs still matched
the baselines above. The concurrent build made these additional runs
unsuitable for a timing comparison.
