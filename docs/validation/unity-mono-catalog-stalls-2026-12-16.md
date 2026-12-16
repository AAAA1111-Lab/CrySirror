# Unity Mono catalog stalls and map waits, 2026-12-16

## Scope and attribution

The [previous full replay](unity-mono-native-memory-2026-12-16.md#full-path)
on the M4 Max is the control. In both runs the release player processes the
same installed Mono player and the same role selections with isolated
storage, a populated native cache, Metal, no window and no audio. Catalog
directories contain 591 and 10,469 PNG files. No card data is part of the
harness.

Assembly-CSharp MethodDefs 06008ae8, 06008af2 and 06008af3 in the
installed 2018.2.21f1 build call GameLoadCharaWindow.ReCreateList.
06003787 calls InitCharaList. The window's Start (0600378a) also calls
InitCharaList at IL_000e if IsStartUp has not been set. InitCharaList
(06003782) calls CreateCharaFileInfoList at IL_0023 and IL_0050.
AddList (06003722) constructs ChaFileControl at IL_0333 and calls
LoadCharaFile at IL_0356 inside its file loop. Preserve both executions.
They read live registration, user and selection data and create mutable
objects. The upstream prefetcher already reads ahead and verifies exact
wire bytes before consuming a prepared document.

The two earlier selector samples contain 1,977 and 1,914 main thread
samples. 788 and 744 include MessagePack, 650 and 613 of those reenter
managed calls. Dictionary dispatch appears in 369 and 390 samples, file
stream calls in 18 and 22 and collection in 7 and 11. These inclusive
categories can overlap. The control's 65,442 prefetch read hits and
442,195 document hits still leave constructors, setters and collection
operations on the script thread. The first visible list and the second
list each spend almost all their stalled tick inside EventSystem.Update
and GameLoadCharaWindow.Start. The third list is initialized inside the map.

## Implementation

* In the CLR array intrinsic, rectangular Address/Get/Set and length
  queries no longer unpack every element. Copy snapshots only its source
  range, converts before writing, and preserves overlap semantics.
  The shipped accessory initializer uses Address on a two-by-three
  Vector3 array six times per part.
* Route exact ordinary game core types directly to the existing intrinsic
  handlers after host binding and modifier checks. Closed Dictionary
  indexer stores and Add with the exact Var(0), Var(1) signature avoid
  manufacturing unrelated interface types. A default Int32 key search
  checks the full hash without materializing pairs. Custom comparers,
  potential handoffs, long collision chains and budget boundaries still
  take the ordinary epoch-checked traversal.
* Physics query candidates retain registration order across collider
  classes, including negative runtime IDs. Only membership is cached.
  Layer, active hierarchy, trigger, enabled state and geometry remain live.
* The coroutine report follows nested enumerator fields, capped at four
  levels. CRYSIRROR_CLR_TRACE_THROWS=1 enables bounded first-throw type
  and stack output, including caught exceptions. The installed map
  subscribes through UniRx.FromCoroutine. Both error handlers in
  MapScene.Start (0600bfdd and 0600bfdf) immediately return. ShopUI and
  ChickenCoopUI resume at labels 7 and 3 until the scene singleton exists
  and get_isLoadEnd succeeds (IL_0581 and IL_0148). MapScene.Load
  sets the flag at IL_0b20. No flags or coroutine states were injected.

## Map continuation

The first optimized run exposed an exception at tick 2672. Outer UniRx
coroutine 716 wraps MapScene.Load. The inner iterator waited at label
13 on ApplyProfile and RefreshAsync, then at 16 on a one-second custom
wait. It reached state 19. At IL_0ac5 InitializeMinimap called
MiniMapControler.Init, then SetBasePointIcons. At IL_0101 the script
calls Component.GetComponentInChildren<Image>() on a cloned Canvas. The
receiver of Image.set_sprite at IL_011d was null. The script activates
the Canvas **after** this, at IL_01b9. The Rx error callback returns
without setting the completion flag.

Read-only inspection of scene/map/00.unity3d identified controller
1339663562871333154 and its BaseIcon PPtr at byte offset 180 in that
component. Its Canvas belongs to GameObject -8839168420384865744,
inactive, with child -7873382160319165829, locally active, containing
RectTransform, CanvasRenderer and Image. The prior traversal excluded
the child by evaluating activeInHierarchy through the root. The new
component traversal starts at the requested root and prunes disabled
descendant branches using activeSelf. It retains the original query
order, leaves lifecycle eligibility unchanged and never activates a
template during a query.

## Reproduction

Follow the [release build and per-game configuration](unity-clr-character-performance-2026-12-16.md#reproduction).
Compile CatalogAllocations.cs again before testing. Set UNITY_MODULES_2018
to the installed Managed directory. Run the CLR tests there and the Unity
tests with the installed data and an independent QA directory.

```sh
export UNITY_MONO_DATA="$GAME/AI-Syoujyo_Data"
export UNITY_MODULES_2018="$UNITY_MONO_DATA/Managed"
export UNITY_QA_STATE="$out/qa-components"
mkdir -p "$UNITY_QA_STATE"
export CRYSIRROR_MSGPACK_BORROW_FIXTURE="$out/MsgpackBorrowFixture.dll"
mcs -target:library -out:"$CRYSIRROR_MSGPACK_BORROW_FIXTURE" \
  crates/crysirror-unity/tests/fixtures/MsgpackBorrowFixture.cs
cargo test --release --locked --offline -p crysirror-unity --features player --lib \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' -- \
  inactive_template_component_search installed_physics_raycast_and_overlap \
  registered_components_and_pending_starts native_deserialize_packed borrowed_packed_wire \
  --include-ignored --test-threads=1
```

Use the [same 3650-tick map track and capture range](unity-mono-vfx-admission-2026-12-16.md#reproduction).
In addition to the heap, prefetch and transition reports set
CRYSIRROR_UNITY_COROUTINE_REPORT to a new file and
CRYSIRROR_CLR_TRACE_THROWS=1. The two-second samples during list loading
and at checkpoint 2770 are diagnostic overhead in the new run.

For the exact CLR set, use the two mcs outputs and environment variables
in the linked release instructions. The new test compares rectangular
struct array access, byref mutation, bounds errors, cloning, clearing and
overlapping copies against the harness run on Mono. It also runs with
collection stress in both CLR policies.

```sh
cargo test --release --offline --locked -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test catalog_allocations --test dictionary_float --test heap_generations \
  --test baseline --test llvm_dll --test llvm_regions --test method_compilation \
  --no-fail-fast -- --include-ignored
```

## Results with the original map wait

The CLR run passed 21 top-level tests in seven test binaries. Nested
LLVM subprocesses are counted once. Four Unity tests passed before the
component search change. All four plus the inactive template test passed
afterwards. That test exercises the installed GameObject binding through
the original engine assemblies. Both desktop release builds linked.

The middle run isolates the array, dispatch, dictionary and collider
changes with the same blocked map state as the control. Its local binary
SHA-256 is
`c8a7e1a8ee299e09d276f9e8122630d57464e91f8a41dce21a027ecc2b7b61a7`.
All 37 checkpoint PNGs and the last image were byte-identical to the
control. Both runs had 12,998 distinct baseline methods entered and zero
demand compiles, failed compilations or interpreter entries. Baseline
code still calls predecoded Rust operation helpers. The middle run used
144 cached LLVM leaves, with 28 rejected candidates, and 296 cached
regions. Rejection retains compiled baseline code.

| Same 3,650-tick replay | Control | CPU changes |
| --- | ---: | ---: |
| Wall seconds | 891.22 | 766.70 |
| Peak physical bytes | 8,534,858,400 | 8,528,616,144 |
| Tick 1829 lifecycle s | 138.679 | 113.285 |
| Tick 1914 lifecycle s | 137.627 | 114.683 |
| Tick 2095 lifecycle s | 76.602 | 67.561 |
| First list at 1860, elapsed s | 217.79 | 187.10 |
| Second list at 1969, elapsed s | 360.78 | 306.62 |
| Confirmation at 2060, elapsed s | 365.18 | 310.61 |
| 1040–2599 tick + submit P50 / P95 / P99 ms | 41.22 / 193.66 / 1353.20 | 38.98 / 80.91 / 1198.74 |
| 1040–2599 tick + submit worst ms | 138736.19 | 114729.21 |
| 2800–3649 lifecycle P50 / P95 / P99 ms | 240 / 288 / 345 | 217 / 234 / 242 |
| 2800–3649 lifecycle worst ms | 568 | 263 |

At 1829 the middle run spent 57.058 s in EventSystem.Update and 56.181 s
in the selector Start. At 1914 these costs were 57.490 s and 57.101 s.
Two new samples inside these ticks contained MessagePack on 38.3% and
38.2% of the main thread stacks, dictionary code on 16.2% and 18.2%,
and collection on 0.7% and 0.5%. The selector still blocks for minutes.
Only the installed scripts can decide to elide a list reconstruction.
Caching an entire list solely by file path would reuse mutable data.

Map loading also has distinct rendering costs. A sample while crossing
6.5 GB found image code on 59.8% of main thread stacks. The 8.2 GB
vmmap snapshot attributed 2.9 GiB resident to owned unmapped graphics
and 4.7 GiB resident to the default malloc zone. Those are approximate
region measurements. At checkpoint 2770, 77.5% of main thread samples
were in lifecycle, 61.7% in script callbacks and 2.1% in physics. These
categories overlap. Peak footprint was effectively unchanged. There is
no evidence here of a 3 GB working set. Timing includes diagnostics and
other work on the machine was uncontrolled. All percentiles use the
nearest rank. Lifecycle times exclude host submission and presentation.

## Map continuation and allocation diagnosis

The first build with the hierarchy correction
(`b9224c19fffeeba311b5ecd3ea4b404dadda7288b54117537f4eb41b3360c772`)
resumed the installed loader at state 21 after InitializeMinimap. At
checkpoint 2679 both UI waiters and the loader were present. At 2690
all three had completed their waits. The scene loading panel faded,
followed by the map blackout panel whose alpha fell from 0.984 at
checkpoint 2770 to 0.0267 at 3129. It was absent at 3145. The first
W hold overlaps this scripted fade. The image at 3461 shows severe
highlight clipping and a dark silhouette. This pass does not change
the rendering pipeline.

The run exited at lifecycle tick 3512 (3,511 frames completed) with
`Single conversion payload` during GameObject.SetActive. Wall time
749.26 s covers only the incomplete replay. The measured peak was
9,197,985,208 bytes. This later load stage was unreachable in both
earlier runs. The following storage changes came from heap reports
on opposite sides of the callback, without any quality override.

| Census | Tick 2600 | Tick 2700 |
| --- | ---: | ---: |
| Unity objects | 132,163 | 181,639 |
| CLR logical payload bytes | 1,497,512,319 | 1,515,243,406 |
| Serialized field capacity bytes | 182,253,223 | 1,240,559,678 |
| Particle CustomDataModule dynamic bytes | 8,626,335 | 170,129,190 |
| Particle TrailModule dynamic bytes | 6,786,564 | 135,726,384 |
| Unique RGBA bytes | 595,682,116 | 595,944,260 |

The new storage path validates every particle object at load and keeps
its exact object bytes and shared type tree. A cloned template shares
this source. Module reads expand once, and the first serialized property
write copies the complete tree into the individual component. The
original file need not remain open. Files containing reference type
registries use the existing full decoder. The heap report counts each
source once, including its cached expansion, without forcing a decode.

Before the CLR fix, standalone Mono accepted all three inputs below.
The old Rust CLR raised the same invalid program error for both
formatting calls and raised ArgumentException in the list call. The
installed RamSpline.CalculatePointParameters at IL_0043 also passes the
result of Mathf.Lerp to List<Single>.Add. Mono and both Rust policies
now agree on all three micro tests with x = 2f.

```cs
float n = x / 3f;
n.ToString("F2");
(x / 3f).ToString("F2");
new List<float>().Add(x / 3f);
```

Numeric conversion now rounds the CLI floating-point evaluation value
at the declared Single or Double boundary. Typed list operations apply
the same rule as typed dictionary operations while the non-generic IList
path still checks boxed identity. Rebuild DictionaryFloat.cs as in the
linked instructions. The final CLR release run adds
`--test array_buffer_profiles` to the command above. All 24 top-level
tests across the eight binaries passed.

## Comparison after entering the map

The first build with packed particles and floating-point corrections
(`9fe1c99cd8c0fdefec09802101be757a62c0c5462083dde34b11e727d83f54de`)
matched all 35 available captures of the previous run. It removed the
11 RamSpline argument exceptions and completed tick 3512. It stopped at
3513 on `System.Boolean::FalseString` at ADV.TextScenario.StartRun
IL_011d. No complete 3650-frame timing file was produced for either
failed attempt.

| Entered map | Before packing | First packed version |
| --- | ---: | ---: |
| Last completed frame | 3511 | 3512 |
| Physical peak bytes | 9,197,985,208 | 8,925,797,384 |
| Serialized field capacity bytes at 2700 | 1,240,559,678 | 732,591,235 |
| Tick 1829 / 1914 lifecycle s | 120.809 / 121.571 | 140.268 / 135.867 |
| 2800–3500 lifecycle P50 / P95 / P99 ms | 191 / 247 / 301 | 197 / 254 / 321 |

The slower selector overlapped other CPU-intensive jobs. That observation
cannot establish causality or make the middle-run improvement repeatable.
In the first packed version, 3,596 shared particle sources retained
26,281,644 encoded bytes and 526,668,612 bytes of decoded fields at 2700.
Header-only numeric playback queries and one-shot owned conversions now
avoid populating that cache. Borrowed module reads still have a stable
shared expansion. Mutations detach. Render quality and VFX admission
are unchanged.

The scenario also reads TrueString twice at IL_0125 and IL_012d. Both
readonly fields now use distinct keys, checked string signatures and
per-domain interned storage. The final CatalogAllocations harness ran
12 tests including distinct Boolean text, parse round trips, identity
after GC and the original string singleton. Recompile the harness with
mcs as above. An earlier reference run returned 14 from the existing
finalizer check when a new full collection ran before it. The Boolean
probe now runs after that check. Mono then passed with no assertion
removed.

## Final release replay

The release executable SHA-256 was
`e3c7f1e54d654c673e3afc6e198b872db897bc727ee7934669d9cf7af17806d8`.
The input JSON SHA-256 was
`7ff696f2665277fda384d3b0f58c197443922ff30359890c671c01745b2b672b`.
Use the map-track commands above with an empty QA data directory. The
final run used a populated code cache and these additional diagnostics.

```sh
export CRYSIRROR_CLR_BASELINE=1 CRYSIRROR_CLR_LLVM_REPORT=1
export CRYSIRROR_UNITY_TRANSITION_REPORT=1 CRYSIRROR_CLR_INIT_REPORT=1
export CRYSIRROR_UNITY_PREFETCH_REPORT=1 CRYSIRROR_CLR_TRACE_THROWS=1
export CRYSIRROR_CLR_HEAP_REPORT="$out/heap" CRYSIRROR_UNITY_DRAW_REPORT="$out/draw"
export CRYSIRROR_UNITY_COROUTINE_REPORT="$out/waits"
export CRYSIRROR_OFFSCREEN_TIMING_RANGE=1040:2599
export CRYSIRROR_HEADLESS_CAPTURE_AT=1340,1400,1800,1860,1908,1940,1969,2008,2060,2130,2150,2230,2290,2360,2410,2480,2560,2579,2600,2673,2675,2679,2690,2770,2850,2909,2971,3029,3045,3129,3145,3249,3300,3399,3461,3569,3590
mkdir -p "$out/qa-map"
/usr/bin/time -l target/release/crysirror play "$GAME/AI-Syoujyo.exe" \
  --headless --no-audio --frames 3650 --input-track "$out/map-track.json" \
  --data-dir "$out/qa-map" --capture "$out/screen.png" >"$out/run.json" 2>"$out/play.log"
```

The standalone Mono reference and 12 CatalogAllocations tests passed on
the last revision. The other seven CLR test binaries passed before adding
the Boolean statics. The desktop executable linked. All nine Unity tests
passed with the previous five filters plus `particle_payload_validates`,
`installed_particle_reads`, `installed_particle_motion` and
`installed_sub_emitter_list`. No commercial data is in this report.

| M4 Max, 1920×1080, no window or audio | Blocked control | Final |
| --- | ---: | ---: |
| Wall s | 891.22 | 829.98 |
| Peak physical GB | 8.535 | 8.648 |
| Tick 1829 lifecycle s | 138.679 | 143.489 |
| Tick 1914 lifecycle s | 137.627 | 138.662 |
| Tick 2095 lifecycle s | 76.602 | 76.073 |
| Confirmation at 2060, elapsed s | 365.18 | 383.74 |
| 1040–2599 tick + submit P50 / P95 / P99 ms | 41.22 / 193.66 / 1353.20 | 45.60 / 126.16 / 1238.03 |
| 1040–2599 tick + submit worst ms | 138736.19 | 143548.75 |
| 2800–3649 lifecycle P50 / P95 / P99 ms | 240 / 288 / 345 | 188 / 242 / 283 |
| 2800–3649 lifecycle worst ms | 568 | 1197 |

Both completed 3650 frames. Only the final build actually reached the
dialogue after loading. At tick 3514 the new scenario produced the 1197 ms
outlier. Compare the common map interval 2800–3500 with the first
unblocked build: P50 / P95 / P99 / worst changed from 191 / 247 / 301 /
346 ms to 186 / 200 / 204 / 217 ms. No windowed or Wine parity is inferred.

The two selector stalls remain. EventSystem.Update and the window Start
account for 71.103 + 72.329 s and 67.820 + 70.734 s respectively. Final
samples include MessagePack on 37.1% and 35.7% of stacks and GC on 0.5%
in each. The script made 65,781 prefetch read hits and 442,235 document
hits. All 50,474 Assembly-CSharp bodies were baseline compiled. The run
entered 14,822 distinct methods across assemblies and logged 1,044,440,496
entries including continuations, zero demand compiles, zero compilation
failures and zero interpreter entries. LLVM reported 144 cache hits, 28
rejected candidates, 3,252,037 leaf calls and 726,805 region calls. This
does not imply full LLVM optimization. Map sample 2770 included lifecycle
on 78.4% of stacks and script callbacks on 57.9%.

The peak of 8,648,202,840 bytes was already observed at checkpoint 2600.
The 8.2 GB threshold snapshot showed 2.8 GiB resident owned unmapped
graphics and 4.5 GiB resident default malloc regions. At 2700, 3,596
particle sources held 26,281,644 bytes plus 47,832,474 cached decoded
bytes. Total serialized field capacity fell from 1,240,559,678 to
253,755,097 bytes. The median sampled physical footprint between
checkpoints 2850 and 3461 fell from 7,811,653,072 to 6,801,283,696
bytes for the same visible sequence. This median uses 200 ms observer
samples. Peak remains above the blocked control and the 3 GB goal.

All 22 pre-divergence captures through 2679 matched the blocked control.
All 35 available checkpoint PNGs from the first unblocked run matched
byte for byte, including both W holds. The last published VFX count
was 19 in all three runs reaching this sequence. The earlier blocked
scene published 245. The camera and scene progression differ. The
emitter limit and render quality settings did not change.

The first W hold (2910–2969) left both camera and player root unchanged.
During the second hold (3400–3459) the camera moved while Player(Clone)
remained at (0, 0, 0). A scripted actor animation was still running.
The draw report includes ADVWindow before and after Escape at 3570.
The last frame contains a dialogue UI and the voice coroutine is present.
No accepted player movement or dialogue advance is proven. A pair of
caught ActorAnimation.OnUpdate null receiver exceptions at IL_0012
remain. Highlight clipping and the dark silhouette remain visible.
