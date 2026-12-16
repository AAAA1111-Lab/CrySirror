# Unity Mono native execution and residency, 2026-12-16

## Execution policy

The previous [AI replay](unity-mono-vfx-admission-2026-12-16.md#final-release-replay)
recorded 1,145,731,809 baseline entries and zero interpreter fallbacks.
Entries include continuations. A call into a typed Rust helper from a
generated basic block is part of that block. Counters for baseline entry
cannot measure the fraction of execution time spent in optimized LLVM
expressions. The runtime still manages object allocation, metadata,
exceptions, dispatch, safepoints, native Unity calls and asset decoding.

The ARM64 template generator now works independently of the Darwin LLVM
worker and its disk cache. The x86-64 generator uses the same operand table
and scheduler, with separate System V and Win64 call sequences. Game
domains on these architectures on macOS, Linux, Windows and Android
compile eagerly and compile a missing method on first use. An unsupported
body or executable mapping failure is a visible error. A 16 MiB bounded
cache of individual methods sits inside the 256 MiB baseline budget.
An active native frame pins its mapping. Unloading an assembly retires
its code. Only ARM64 macOS has persistent baseline caching and LLVM here.
iOS and other architectures retain the portable path. A diagnostic
opt-out can still select that path explicitly.

## Resource and CPU changes

* Class 187 inline image bytes use an image-bounded source span. Meshes
  with a verified leading name retain the source, then materialize their
  geometry on use. Script-created meshes and layouts with no readable
  leading name retain their existing behavior.
* A host-published model image retains only a URI lease in Unity. The
  last model dropping its lease invalidates the weak lookup. Embedded
  GLBs continue to use the encoded image cache. Large, identical pixel
  buffers can share storage with independent revisions and copy on write.
* Reference-free default struct field tables share immutable backing.
  Explicit logical payload budgets still use their prior accounting.
  The host decoder can populate fresh integer dictionaries in packed
  storage. It preserves bucket order, duplicate-key replacement, version
  and scheduling ticks. Other comparers and key types use normal dispatch.
* The native helper can finish a simple instruction inside its unwind
  guard. Script order and per-message receiver lists use a script
  generation separate from texture and model registration. Activation,
  destruction and hierarchy visibility are checked at delivery.

## Focused verification

The ARM64 CLR release suite ran 26 tests. The x86-64 subset under
Rosetta ran 14 tests including native frame comparison against Mono,
instruction limits, exceptions, GC stress, diskless and on-demand
execution, the installed DLL inventory and integer dictionary collision
and replacement behavior. Both inventories found 108 modules, 192,858
definitions and 175,668 CIL bodies. All bodies produced baseline code.
These scans do not execute every method.

The Unity release harness ran 18 tests including original AI camera and
skinned mesh API calls, EC legacy particles, image range and unload
behavior, pixel ownership, published image leases, registration order,
MessagePack borrow checks and geometry. The initial camera run lacked
UNITY_AI_DATA and the first bundle lacked inverse bind matrices. Both
passed after supplying the installed data directory and a clothing mesh.
The CLR demand test was rerun after an earlier in-flight build used the
pre-demand library.

Release cargo check of the CLR library passed for x86_64-pc-windows-msvc,
x86_64-unknown-linux-musl, aarch64-unknown-linux-musl, aarch64-linux-android
and aarch64-apple-ios. These checks do not link or execute target binaries.

## Reproduction

Use the [previous input and release build](unity-mono-vfx-admission-2026-12-16.md#reproduction)
with independent QA data directories, no native window and no output audio.
Use the same populated host code cache for both measurements. Set
CRYSIRROR_UNITY_COROUTINE_REPORT to a new path for the map run. The
local input tracks and all results remain outside version control.

The installed API checks use the following environment in addition to the
paths in the preceding note. Build the Unity player library harness in
release mode. The mesh test reads serialized asset data from the original
bundle and creates a transient managed instance.

```sh
export UNITY_AI_DATA="$GAME/AI-Syoujyo_Data"
export UNITY_MONO_DATA="$UNITY_AI_DATA" UNITY_SKIN_DATA="$UNITY_AI_DATA"
export UNITY_SKIN_BUNDLE=abdata/chara/00/fo_bot_00.unity3d
export UNITY_DATA="$EC/EmotionCreators_Data" UNITY_QA_STATE="$out/qa"
mkdir -p "$UNITY_QA_STATE"
export CRYSIRROR_MSGPACK_BORROW_FIXTURE="$out/MsgpackBorrowFixture.dll"
mcs -target:library -out:"$CRYSIRROR_MSGPACK_BORROW_FIXTURE" \
  crates/crysirror-unity/tests/fixtures/MsgpackBorrowFixture.cs
cargo test --locked --offline --release -p crysirror-unity --features player --lib \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' -- \
  native::assets::memory_tests texture_array_slices live_large_surfaces \
  blit_matches_pixel_centres registered_components_and_pending_starts \
  installed_ec_legacy_particles installed_ai_camera_render_clears_offscreen_rgba \
  inline_range_excludes installed_skin_channels_round published_texture_identity \
  model_texture_conversion serialized_mesh_uses serialized_2017_mesh \
  native_deserialize_packed borrowed_packed_wire --include-ignored --test-threads=1
```

## Measurement

The first 2,700-frame diagnostic build reached 9,378,618,832 bytes.
Its 23 checkpoint PNGs matched the previous build. Background compilation
overlapped this diagnostic, so its timings are excluded. It identified
six distinct 4096-square RGBA render-target allocations at frame 2600.
The final release uses the same capture schedule as the previous 3,650
frame replay on the M4 Max with Metal, isolated storage and the same
Game Start and character input sequence. No resolution or quality override
was enabled. The local executable SHA-256 was
`8850b6abc678045333250b3af58f095b5cccb8d552f812d27e3e45c6935a3be6`.

At frame 2600 both runs reported 132,155 Unity objects, 1,763,771 managed
objects and 1,497,488,319 logical CLR payload bytes. The latter counts
shared structures logically. Unique pixel buffers changed from 191 to
151. Distinct 4096-square render-target buffers went from six to three.
All 245 admitted particle systems were emitting after map initialization.

| Unity storage at frame 2600 | Previous bytes | Final bytes |
| --- | ---: | ---: |
| Serialized fields | 684,229,210 | 182,253,223 |
| Unique RGBA backing | 1,218,512,708 | 599,876,420 |
| Adapter model PNG staging | 228,891,882 | 0 |

The host still owns published images. These counters overlap process
memory and cannot be added to physical footprint. A later vmmap sample
during loading recorded 2.2 GiB resident owned unmapped graphics and
3.4 GiB resident small malloc regions. The top managed payloads included
325 MB logical UIVertex arrays and 156 MB of integer dictionary instances.
The snapshot cannot establish a leak or attribute all allocator residency
to managed objects.

### Full path

| Milestone | Previous s | Final s | Previous GB | Final GB |
| --- | ---: | ---: | ---: | ---: |
| 1400, menu | 65.90 | 60.48 | 4.405 | 4.592 |
| 1860, first list | 223.44 | 217.79 | 4.536 | 4.109 |
| 1969, player list | 369.45 | 360.78 | 4.926 | 4.501 |
| 2060, confirmed | 374.25 | 365.18 | 4.980 | 4.527 |
| 2560, before map draw | 495.50 | 486.46 | 4.879 | 3.945 |
| 2579, first map draw | 527.53 | 520.28 | 9.229 | 7.783 |
| 2600, loading | 557.14 | 549.80 | 10.251 | 8.471 |
| 2675 | 581.45 | 577.42 | 10.499 | 7.979 |
| 2971, after input | 683.02 | 670.88 | 9.653 | 8.028 |
| 3590, overlay | 900.83 | 872.27 | 9.763 | 8.113 |

Elapsed times are cumulative and current physical footprint is in decimal
GB. Whole-run wall time fell from 922.79 to 891.22 s. Peak footprint fell
from 10,542,981,256 to 8,534,858,400 bytes. Both list stalls remain severe
at 138,679 and 137,627 ms. The frame 2095 lifecycle phase took 76,602 ms.
The 2560 to 2579 interval increased from 32.03 to 33.82 s.

| Timing range and metric | Previous ms | Final ms |
| --- | ---: | ---: |
| 1040–2599 tick and submit median | 41.42 | 41.22 |
| 1040–2599 tick and submit P95 | 165.83 | 193.66 |
| 1040–2599 tick and submit P99 | 1248.74 | 1353.20 |
| 1040–2599 tick and submit worst | 140508.86 | 138736.19 |
| 2800–3649 lifecycle only median | 262 | 240 |
| 2800–3649 lifecycle only P95 | 275 | 288 |
| 2800–3649 lifecycle only worst | 464 | 568 |

In the last range each run reported 13 increases of the minor GC count
across 849 adjacent pairs. None coincided with the 50 final lifecycle
samples of at least 280 ms. This cannot exclude major GC or allocator
costs. The full run entered 12,998 distinct baseline methods with
1,145,838,930 entries, zero demand compiles, zero compilation failures
and zero interpreter fallbacks. LLVM reported 144 cached leaves, 28
rejected candidates, 3,272,356 leaf calls and 751,258 region calls.
Rejection by that optimizer leaves baseline code available.

All 37 captured checkpoints and the last frame matched byte for byte.
The report confirms 3650 frames, no window and no audio output. The map
remained behind an overlay. ShopUI.BindingUI and ChickenCoopUI.BindingUI
were still at states 7 and 3 respectively at checkpoint 3590. Input
delivery does not prove player control, and the images do not establish
rendering parity behind the overlay. Playability remains unverified.

### Separate 1,430-frame hot-cache runs

| Run | Wall s | Peak GB | P50 ms | P95 ms | P99 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Previous A | 58.45 | 4.973 | 46.44 | 48.70 | 50.47 |
| Previous B | 57.99 | 5.256 | 46.09 | 48.21 | 49.23 |
| Final A | 69.35 | 4.632 | 46.32 | 47.97 | 48.86 |
| Final B | 59.76 | 4.778 | 44.07 | 49.86 | 50.89 |

The steady-title sample covers ticks 1250–1429. Run A reached frame
1180 at 57.15 s versus 46.13 s previously. This accounts for the wall
time regression before the steady range. Run B followed the map run and
verified the same executable hash. All runs used the same populated
code cache. Other jobs on this machine were not controlled. The two
final runs do not establish faster startup. No cold-cache claim is made.
