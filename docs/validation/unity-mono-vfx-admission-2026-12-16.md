# Unity Mono map loading and VFX admission, 16 December 2026

## Scope

Follow-up to the [character selection measurements](unity-clr-character-performance-2026-12-16.md).
Apple M4 Max, Metal, 1920 × 1080 offscreen and silent. No change to
resolution, mip choice, input through frame 2578, catalog or game files.
The control failed during map loading. It sent 242 independently placed
emitting systems with 242 emitters and 36,977 slots of authored capacity.

## Admission and memory

The [host world](../../crates/crysirror-runtime/src/vfx.rs) previously
constructed CpuWorld::default at startup and on reset. The first preflight
in [advance_seconds](../../crates/crysirror-vfx/src/simulation.rs)
therefore rejected more than 128 systems, before allocating their pools.
The 9.94 GB preflight peak already excludes new CPU pools for these
242 systems. SystemSpec validation requires at least one emitter per
system. The desktop host now allows one independently transformed system
per budgeted emitter, retaining the 256 emitter and 200,000 particle caps.
This applies to macOS, Windows and Linux. Standalone CpuWorld defaults,
custom budgets and embedded profiles retain the original policy.

Reservation still charges full authored capacity. CPU slots, birth data
and atlas streams now grow on demand in slot order. Growth reuses holes
before appending and only builds an oldest-ID index on actual replacement
pressure. Removing a system releases the allocated pool. Atlas scale
history survives template replacement. Identical specs avoid redundant
deep clones. On this build the inline system and emitter states measure
328 and 1,856 bytes respectively, excluding separately owned allocations.
An optional particle slot takes 96 bytes. The former 4-byte scale vector
was reserved even on non-atlas emitters. For 36,977 CPU slots the two
arrays alone would have taken 3,697,700 bytes. Only populated pools incur
slot backing now, with bounded geometric slack.

MessagePack caches field indices for wide records, checks known object
layouts before name formatting, and avoids redundant consecutive
registrations of a rooted object. Managed re-entry reuses the CLR's bounded
argument pool. Empty records, constructors, setters, callbacks, object
identity and reentry exceptions still follow the managed path.

## Reproduction

Use the build, paths, isolated data and run_mono shell function from the
[previous run](unity-clr-character-performance-2026-12-16.md#reproduction).
Reuse a populated code cache for the same DLLs. The title uses the five
original checkpoints. For the transition extend gameplay.json as follows.

```sh
python3 - "$out" <<'PY'
import pathlib, sys, json
out = pathlib.Path(sys.argv[1])
track = json.loads((out/'gameplay.json').read_text())
for f,k,d in [(2680,'enter',3),(2790,'enter',3),(2910,'w',60),(3030,'escape',3),
              (3130,'escape',3),(3250,'enter',3),(3400,'w',60),(3570,'escape',3)]:
    track.extend([dict(frame=f,down=[k],pressed=[k]),dict(frame=f+d,down=[],pressed=[])])
(out/'map-track.json').write_text(json.dumps(track))
PY
unset CRYSIRROR_UNITY_PREFETCH_REPORT CRYSIRROR_CLR_HEAP_REPORT
run_mono title-a "$GAME/AI-Syoujyo.exe" 1430 1180,1210,1250,1340,1400 1040:1429 ai
export CRYSIRROR_UNITY_PREFETCH_REPORT=1 CRYSIRROR_CLR_HEAP_REPORT="$out/heap"
run_mono map-test "$GAME/AI-Syoujyo.exe" 3650 \
  1340,1400,1800,1860,1908,1940,1969,2008,2060,2130,2150,2230,2290,2360,2410,2480,2560,2579,2600,2673,2675,2679,2690,2770,2850,2909,2971,3029,3045,3129,3145,3249,3300,3399,3461,3569,3590 \
  1040:2599 map-track
unset CRYSIRROR_UNITY_PREFETCH_REPORT CRYSIRROR_CLR_HEAP_REPORT
run_mono title-b "$GAME/AI-Syoujyo.exe" 1430 1180,1210,1250,1340,1400 1040:1429 ai
```

The long replay adds a CLR heap census every 100 ticks. A separate observer
sampled proc_pid_rusage at approximately 200 ms intervals and recorded
the most recent completed capture. Lifetime high-water marks and sampled
current footprint have different meanings. Heap payload is a logical
size and overlaps process accounting. Apple unified memory graphics
charges must not be added to process footprint a second time.

## First replay with the new VFX policy

Desktop release built. All 69 VFX tests and the host startup/reset test
passed. The latter also checks that 242 distinct transforms survive and
that both excess emitters and excess capacity fail before changing the
published frame. The Unity particle and MessagePack filter passed 18 tests
including installed modules and nested managed callbacks with forced GC.

| AI warm cache, 1,430 frames | Wall s | P95 ms | P99 ms | Peak GB |
| --- | ---: | ---: | ---: | ---: |
| Previous | 56.36 | 45.18 | 46.52 | 5.253 |
| First | 61.28 | 45.65 | 47.09 | 5.283 |
| Repeat | 55.93 | 44.98 | 46.43 | 5.188 |

Type tree discovery took 3.0 s on the first run and 1.2 s on repeat.
Both hit 84 code caches with zero missing baseline entries. The five
checkpoint PNGs and the final PNG were byte-identical to the previous
version. These runs do not show a consistent improvement on the title.

| Extended replay milestone | Approx. wall s | Current GB | Lifetime peak GB |
| --- | ---: | ---: | ---: |
| 1400, menu | 57.98 | 4.846 | 5.203 |
| 1860, first selector | 210.43 | 4.509 | 5.203 |
| 1969, player list | 353.64 | 5.073 | 5.203 |
| 2060, after confirmation | 358.89 | 5.157 | 5.203 |
| 2130, map initialization | 445.59 | 4.805 | 5.456 |
| 2560, before map draw | 487.37 | 4.822 | 5.768 |
| 2579, first map draw | 613.00 | 15.909 | 21.780 |
| 2600, loading | 644.65 | 17.162 | 21.780 |

The two selection stalls took 134,653 and 137,742 ms, down from 140,675
and 142,567 ms on the earlier CLR run. The catalog is still scanned from
both original callbacks. The previous 17 captures through 2560 matched.
The map admitted 242 systems and then 245. At 2674 the merchant behavior
tree failed loading a JSON asset due to Convert.ToChar(Int32). The player
exited at 668.22 s with a peak of 21,780,134,888 bytes. This includes work
after the control aborted. The loading panel was still on screen.

In the first map allocation burst, 2,057 main thread samples included
static_world::model::build and 758 included hashing generated images.
Later 2,242 of 2,254 main thread samples were waiting in Assets::model_for
while a worker decoded PBR images. At a 9.4 GiB process snapshot, large
malloc regions had 4.9 GiB dirty and small allocations 3.7 GiB dirty.
The snapshot at peak reported 6.3 GiB resident owned unmapped graphics.
At 2600 the CLR reported 1,776,568,743 logical payload bytes including
325 MB in UIVertex arrays. Unity counted 1,218,512,708 bytes of unique
RGBA buffers, 245,895,114 bytes of PNG staging and 684,229,210 bytes of
serialized fields. The census and process numbers overlap and refer to
different points in loading. This is insufficient evidence of a leak.

## Follow-up changes

The CLR now handles typed Convert.ToChar integer inputs as UTF-16 units
and checks range, converts single-unit strings without scalar replacement,
and handles ToInt32(Char) and base-specific ToInt32(String, Int32).
The same compiled C# harness exited successfully in Mono and returned zero
in both CLR policies. The installed BehaviorDesigner.Runtime.dll parser
handled literal and escaped Unicode, including a surrogate pair, and a
nested JSON object with numbers, an array and a boolean.

Static batch visibility uses only the vertex indices of the renderer's
own submesh range, with the existing conservative plane margin. Invalid
bounds fall through to the ordinary geometry checks. Offscreen casters
keep depth and alpha coverage while avoiding irrelevant lighting maps.
Texture publication reuses a URI within a single host submission by
texture, usage and revision. This allows bounded PNG staging during the
first map draw without depending on the address of an evictable buffer.

## Focused checks

Use the same local environment and temporary output directory as above.
The CLR tests also use the catalog, dictionary and Managed paths exported
in the earlier character selection report. Recompile the catalog harness
after editing its source. Only the explicitly named tests were selected.

```sh
cargo test --release --offline --locked -p crysirror-vfx
cargo test --release --offline --locked -p crysirror-runtime --lib desktop_admission
cargo test --release --offline --locked -p crysirror-runtime --test vfx_runtime
export UNITY_MONO_DATA="$GAME/AI-Syoujyo_Data"
export UNITY_DATA="$HOME/Downloads/game-illusion-Emotion-Creators/EmotionCreators_Data"
export UNITY_QA_STATE="$out/isolated-tests"
mkdir -p "$UNITY_QA_STATE"
export CRYSIRROR_MSGPACK_BORROW_FIXTURE="$out/MsgpackBorrowFixture.dll"
mcs -target:library -out:"$CRYSIRROR_MSGPACK_BORROW_FIXTURE" crates/crysirror-unity/tests/fixtures/MsgpackBorrowFixture.cs
export CHAR_CONVERSION_DLL="$out/CharConversion.exe"
export BEHAVIOR_DESIGNER_DLL="$UNITY_MONO_DATA/Managed/BehaviorDesigner.Runtime.dll"
mcs -out:"$CHAR_CONVERSION_DLL" crates/crysirror-dotnet/clr/tests/harness/CharConversion.cs
mono "$CHAR_CONVERSION_DLL"
cargo test --release --locked --offline -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test char_conversion -- --include-ignored --nocapture
cargo test --release --locked --offline -p crysirror-unity --features player --lib \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  -- msgpack particle external_texture_identity static_batch shadow_proxy \
  clip_preserves model_texture_conversion --include-ignored --test-threads=1
```

## Replay with scoped image staging and character conversion

The same track with the second build first submitted 8 title systems,
then 242 and 245 emitting systems. No emitter or particle capacity reduction.
Of 2,859 retained models, 2,769 were shadow only at first map submission.
42 static batch ranges were outside the camera. The reduced shadow inputs
and image publication changes were measured together. The separate effect
of each change was not isolated.

| Extended replay milestone | Approx. wall s | Current GB | Lifetime peak GB |
| --- | ---: | ---: | ---: |
| 1400, menu | 58.77 | 4.234 | 5.246 |
| 1860, first selector | 213.62 | 4.349 | 5.246 |
| 1969, player list | 362.37 | 4.965 | 5.246 |
| 2008, selected | 364.68 | 4.988 | 5.246 |
| 2060, confirmed | 366.97 | 5.004 | 5.246 |
| 2130, map initialization | 449.78 | 4.896 | 5.246 |
| 2560, before map draw | 488.55 | 4.812 | 5.686 |
| 2579, first map draw | 519.74 | 9.404 | 9.905 |
| 2600, loading | 550.12 | 10.348 | 10.413 |
| 2675, past the former conversion failure | 575.31 | 10.568 | 10.600 |
| 2971, after movement input | 676.55 | 10.592 | 10.626 |
| 3300, loading overlay | 788.85 | 9.779 | 10.648 |

The frame 2560–2579 interval fell from 125.63 to 31.19 s. The 17 PNGs
through 2560 matched the control. At 2579 and 2600 they matched the first
VFX build. The map is obscured by the loading overlay at both checkpoints.
This comparison cannot establish scene parity behind the overlay.
Frame 2600 still had 1,218,512,708 unique RGBA bytes and 684,229,210 bytes
of serialized field data. Staged PNGs fell to 228,891,882 bytes.

The two lifecycle stalls were 137,329 and 143,018 ms. In separate
three-second main thread samples during these stalls, 788/1,977 and
744/1,914 stacks included MessagePack, 650 and 613 included managed
re-entry from the decoder, 369 and 390 included dictionary dispatch,
18 and 22 included file stream calls and 7 and 11 included GC. These
overlap. Frame 2095 blocked another 78,999 ms. Caching deserialized
instances across scans would expose mutable objects across callbacks.

The second replay finished 3,650 frames in 908.47 s with 10,647,675,256
peak physical bytes and 9.807 GB sampled at 3590. The map renderer and HUD
were underneath the loading overlay. The managed behavior loader logged
a null receiver at JSONDeserialization.DeserializeTask IL_008d, the
IBehavior.GetObject call following BehaviorSource.get_Owner. The
Wait behavior was disabled. ActorAnimation.OnUpdate also encountered
a null Animator at IL_0012. Finishing the track did not prove playability.
The standalone 1,430-frame warm replay took 56.92 s, P95 45.06 ms,
P99 46.28 ms, peak 4,760,948,672 bytes. All six title PNGs matched.

## Backlinks and integer dictionary storage

The Behavior constructor passes itself to the BehaviorSource constructor.
Restoring a freshly allocated child discarded this constructor-created
owner. Restore inline serializable children in place when the exact
destination type holds a backlink to this parent. Exclude registered
Unity objects and SerializeReference. Ordinary serialized interface fields
are not value-copied. The installed behavior harness checks that the two
constructed children are distinct, keep their own owner through restoration
and cloning, and both receive the serialized name.

The 2600 census attributed 295,201,952 logical bytes to 66,430 integer
pair arrays. The game CLR now packs the synthetic Dictionary<int,int>
data array in its own key and value field order. It leaves other pair
types, guest arrays and explicit payload-limited heaps on the original
path. The same capacity-1024 harness requested 564,912 bytes in standalone
entry storage and 9,000 bytes with the game policy. The measurement is
logical array payload. It does not include all dictionary allocations.
The harness checks growth, signed values, removal, re-insertion, updates,
enumeration, clear, managed reference retention, full GC and host reads.

```sh
export UNITY_MODULES_2018="$UNITY_MONO_DATA/Managed"
export UNITY_OWNED_BEHAVIOR_HARNESS="$out/OwnedBehavior.dll"
mcs -target:library -out:"$UNITY_OWNED_BEHAVIOR_HARNESS" \
  -r:"$UNITY_MODULES_2018/UnityEngine.dll" \
  -r:"$UNITY_MODULES_2018/UnityEngine.CoreModule.dll" \
  -r:"$UNITY_MODULES_2018/BehaviorDesigner.Runtime.dll" \
  crates/crysirror-unity/tests/fixtures/OwnedBehavior.cs
cargo test --release --locked --offline -p crysirror-unity --features player --lib \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  -- installed_inline_behavior prefab_restores --include-ignored --test-threads=1
```

Release tests passed in the following groups. VFX 69, runtime admission 1,
runtime VFX integration 17, Unity 25 plus 2 restore/clone tests, CLR 19
top-level tests plus 2 character conversion and installed parser tests.
The harness programs were compiled with mcs and also run under Mono
where standalone Main methods were provided. The installed behavior
subclass depends on Unity. Its check ran under the embedded CLR.
The last extended replay also enables CRYSIRROR_UNITY_COROUTINE_REPORT
with a separate local path and reports compiler-generated resume labels.

## Final release replay

The complete path uses the same QA input and the installed Managed files.
The observer also saved the current coroutine report on detecting each PNG.
Reports can trail a capture by a few ticks. They describe live enumerators,
not every nested iterator wrapped in UniRx.

| Extended replay milestone | Approx. wall s | Current GB | Lifetime peak GB |
| --- | ---: | ---: | ---: |
| 1400, menu | 65.90 | 4.405 | 4.754 |
| 1860, first selector | 223.44 | 4.536 | 4.754 |
| 1969, player list | 369.45 | 4.926 | 4.945 |
| 2008, selected | 371.95 | 4.946 | 4.958 |
| 2060, confirmed | 374.25 | 4.980 | 4.994 |
| 2130, map initialization | 456.91 | 4.714 | 5.171 |
| 2560, before map draw | 495.50 | 4.879 | 5.294 |
| 2579, first map draw | 527.53 | 9.229 | 9.731 |
| 2600, loading | 557.14 | 10.251 | 10.313 |
| 2675, after behavior initialization | 581.45 | 10.499 | 10.530 |

The two list stalls took 139,187 and 140,463 ms. Frame 2095 took another
78,916 ms. The wall time to the second list remains within the older
366–386 s range. The baseline preflight abort at 9.94 GB did not include
the subsequent map. The matching 2560–2579 interval fell by 74.5% to
32.03 s compared with the first successful VFX admission in this report.
All 242 and then 245 emitting systems were admitted with 36,977 and 37,037
reserved slots respectively.

At 2600, with 1,763,771 live objects in both runs, integer pair arrays
fell from 295,201,952 to 16,121,528 bytes for the same 66,430 arrays.
Total logical heap payload fell from 1,776,568,743 to 1,497,488,319
bytes. UIVertex arrays still consume 325,369,936 logical bytes. The
physical footprint is also affected by residency, render resources,
other allocations and caching. A one-to-one physical saving cannot be
inferred from the logical saving.

The final run completed all 3,650 offscreen frames with no output audio
and no native window. Wall time was 922.79 s (previous build 908.47 s).
Peak physical footprint was 10,542,981,256 bytes and the sample at 3590
was 9.763 GB. The median lifecycle phase alone over frames 2800–3649 was
262 ms, up from 258 ms. This build included additional coroutine reporting.
The CLR reported 12,998 executed methods, 1,145,731,809 baseline entries
and zero fallback entries. This counter concerns compiled entry points.
It does not exclude helper execution, resource decoding or callbacks.
The catalog recorded 65,796 file hits and 442,235 document hits.
All 38 PNGs including the final capture matched the previous build and
the 17 available earlier control checkpoints also matched.

The behavior deserialization exception and disabled Wait root from the
preceding replay were absent. ActorAnimation.PlayState moved from state 1
to 4 and was gone by the 2971 checkpoint. It was not a permanent wait.
The full-screen LoadingPanel persisted to the final draw. ShopUI.BindingUI
state 7 and ChickenCoopUI.BindingUI state 3 were still waiting. In the
installed Assembly-CSharp.dll their MoveNext methods check MapScene
existence and isLoadEnd at IL_0572–0586 and IL_0139–014d respectively.
MapScene.Load sets isLoadEnd at IL_0b20. The outer UniRx wrappers do
not expose the precise inner load iterator position in this report.
RamSpline.Start list type and index exceptions, a null Animator in
ActorAnimation.OnUpdate, a null receiver in CraftItemInfoUI.Start and
unconverted class 95 animation bindings 7–13 remain. Their causal link
to the incomplete load has not been demonstrated. Enter, movement and
Escape events in the input track cannot be counted as accepted gameplay
input. No movement or control handoff was verified. Neither a 3 GB peak
nor interactive gameplay performance was achieved.

The final binary was also measured twice in the separate 1,430-frame
title run. Both had 84 code cache hits, zero baseline fallback entries
and six byte-identical captures. Neither showed a speed win. Process
footprint varies enough that these results cannot establish a consistent
title memory reduction.

| Warm title run | Wall s | P95 ms | P99 ms | Peak GB |
| --- | ---: | ---: | ---: | ---: |
| Prior baseline | 56.36 | 45.18 | — | 5.25 |
| Final A | 58.45 | 48.70 | 50.47 | 4.973 |
| Final B | 57.99 | 48.21 | 49.23 | 5.256 |
