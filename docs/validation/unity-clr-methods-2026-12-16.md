# Unity Mono method compilation and renderer visibility, 2026-12-16

## Execution boundary

The game host folds a restricted sequence of CIL field initializations after
the first managed invocation has linked the callees. A direct call can
supply a constant, construct a scalar value type, or assign the receiver's
own field. A plan retains field identities and scalar/struct values only.
It writes into each new receiver through the usual byref store. A mutable
static, virtual dispatch, exception handler, unknown call, incompatible
receiver or unlinked site prevents this shortcut. Profiling, stress GC,
frame depth, instruction limits and scheduling boundaries retain ordinary
execution. This optimization is portable and separate from native codegen.

On Apple Silicon macOS the LLVM worker also accepts bounded forward
control flow, comparisons, single-precision inputs and non-trapping
arithmetic. It preserves the existing runtime's double intermediate
values. The typed entry uses four input words and returns either the
result plus actual path length or a full double with a fixed path length.
Forward branches only speculate pure operations. Calls, integer division,
checked arithmetic, pointers and back edges stay outside this tier.
A relocated function is rejected independently from other functions
compiled in the same object. The authenticated cache includes the IR.
No writable code page is invoked.

## Focused comparison

Use the original 2018.2.21f1 Managed directory, Apple clang, Mono and mcs.
The tests create their own temporary assembly and isolated cache.

```sh
UNITY_MODULES_2018="$GAME/AI-Syoujyo_Data/Managed" \
cargo test --release --locked --offline -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test llvm_dll --test llvm_regions --test method_compilation \
  --no-fail-fast -- --include-ignored --nocapture
```

Four top-level tests passed. MethodCompilation.cs returned 9408 on Mono,
the game CLR with both optimizations disabled, the optimized CLR and the
stress-GC CLR. The test compares per-invocation CIL costs, mutated structs,
a getter with side effects, float precision, NaN selection, signed zero,
integer overflow and a divide-by-zero trap. Its four eligible methods all
ran natively, with 17 native invocations out of 19 scalar probes. The
scheduler may use the interpreter close to a quantum boundary. The original
Unity vector hash, mixed regions and cold/warm authenticated page tests
ran separately.

In the local CoordinateCtorCpu harness, the installed Assembly-CSharp,
UnityEngine.CoreModule and MessagePack assemblies construct and validate
accessory and clothing records. With the same release CLR, LLVM enabled
and only CRYSIRROR_CLR_INITIALIZERS changing, 1,200 batches produced
51,435,608 charged instructions and 47,921 live objects every time.

| Initializers | Elapsed seconds | Median |
| --- | --- | --- |
| Off | 3.375631, 3.561931, 3.491698 | 3.491698 |
| On | 2.961536, 2.921276, 3.067342 | 2.961536 |

Run order was off, on, on, off, off, on. A desktop link ran concurrently.
The 15.18% lower median measures only this workload. A separate 600-batch
trace observed at least 65,536 and 16,384 folded executions of the two
MemberInit bodies. No whole-method LLVM calls occurred in this constructor
harness. The safety harness passed with normal and stress collection.

## Renderer changes

Renderer.isVisible uses the renderer instance ID recorded by the last
completed world or projected 2D pass. The world set includes retained
shadow submissions and particle renderer IDs. The 2D set collects
projected sprite, shape and TextMesh parts with emitted geometry. This
reports submission, including retained work. GPU occlusion, auxiliary
cameras and pixel-by-pixel visibility are outside this observation.

The particle program path now resolves billboard inputs before large mesh
uploads within the same frame budget and preserves command order. Velocity
cards use transformed velocity for orientation and authored length scale.
The streamed vertex path uses current world speed to add length and
reports unsupported camera-relative stretch separately. The earlier log recorded
fallback during loading. The older final scene JSON already contained
program draws for emitters 3129, 3135 and 3143. Only 3119 among the four
was still missing its program at that endpoint.

## Player comparison before the file handle change

Use the [character list input track](unity-character-lists-2026-12-16.md),
fresh QA storage and the 1,970-frame command in that note. Add the following
before invoking the release player.

```sh
export CRYSIRROR_CLR_LLVM_REPORT=1 CRYSIRROR_CLR_INIT_REPORT=1
export CRYSIRROR_UNITY_PREFETCH_REPORT=1 CRYSIRROR_UNITY_TRANSITION_REPORT=1
```

The 2018.2.21f1 player on Apple M4 Max ran muted and offscreen with
the default name through both character lists. Neither run was isolated
from other machine activity. An unrelated player was active in the older
run. Compilation was concurrent with the later run.

| Metric | Earlier run | With compiled methods and velocity cards |
| --- | ---: | ---: |
| Title tick + submit median, frames 1250–1429 | 54.88 ms | 49.83 ms |
| Title P95 / P99 / maximum | 64.99 / 74.65 / 79.28 ms | 53.77 / 54.68 / 55.05 ms |
| First picker lifecycle, frame 1829 | 226.607 s | 216.850 s |
| Second picker lifecycle, frame 1914 | 210.490 s | 204.207 s |
| Both picker stalls | 437.097 s | 421.057 s |
| Whole run | 531.45 s | 547.64 s |
| Process peak physical footprint | 7,734,253,688 B | 4,951,282,128 B |

The whole run took longer. This is not evidence of a general FPS or memory
improvement. The first picker dispatched 92.490 s of EventSystem.Update and
124.304 s of GameLoadCharaWindow.Start. The second took 105.017 s and
99.076 s respectively. Both paths still repeatedly scan and deserialize
the catalog. On the first window after selection, frames 1830–1908 had
P95 200.40 ms and maximum 505.84 ms. These are offscreen CPU submission
timings, not display frame times.

The same 85 modules (190,759 methods) had 172 whole-method candidates,
up from 39. 144 installed from cache, 28 rejected. 2,520 methods had
compiled regions. 188,067 had neither kind of candidate. For
Assembly-CSharp alone the counts were 41 whole candidates, 433 mixed
and 50,789 neither. The 1,970-frame run recorded 144,261 whole calls and
165,503 region calls, with 262,144 bytes of unique executable mappings.
This is not a count of all managed invocations or full DLL recompilation.

There were 349 program draws, three sky passes and zero reported program
errors. All four reported emitters had live program entities. #3119 used
the velocity basis with length factor 2 and speed factor 0.12. No serialized
isVisible or KriptoFX conversion warning was emitted. Normalized image RMSE
against the earlier renderer was 0.00665 at frame 1400, 0.00595 at 1860 and
0.00653 at 1940. These are comparisons to the prior CrySirror run, not Wine.

Four Unity tests (installed getter dispatch, two vertex signature cases and
particle conversion) and the offscreen wgpu billboard program test passed.
The latter sampled four frames including a moving, stretched velocity card
and checked both the long and short axes against rendered pixels.

```sh
UNITY_DATA="$GAME/AI-Syoujyo_Data" UNITY_QA_STATE="$out/renderer-qa" \
cargo test --release --offline --locked --features crysirror-unity/player \
  -p crysirror-unity -p crysirror-wgpu --lib --test billboard_program -- \
  --include-ignored --nocapture installed_renderer_visibility \
  particle_program_preserves_raw_color billboard_samples_scene billboard_signature
```

## AssetBundle descriptor pressure

A retained CAB or .resS reader used to own the underlying open file through
the UnityFS archive, even after Unload(false) removed the lookup entry.
Each player now shares 16 independent source lanes for disk-backed bundles,
patches and player files. Each lane closes the previous reader before
opening another, serializes access only to that lane, and reopens the
original client-scoped path on demand. File length and available modification
time are checked on reopen. Same-size replacement with indistinguishable
timestamps cannot be detected. This bound excludes other host file users.
No system limit or game file was changed.

The earlier release failed under a soft descriptor limit of 64 during
the first scene, in LoadFromFile_Internal for list/characustom/03.unity3d.
The rebuilt desktop player completed 1,430 frames under that same limit
with 349 program draws, no reported program errors, no window, no emitted
audio and zero changed pixels at frame 1400 relative to the previous
unrestricted run. The full 1,970-frame run above predates this I/O change.

The new release tests used 128 concurrent/reopened synthetic readers and
all 282 original abdata/list bundles. One archive (loading/00.unity3d)
was already live at startup and a duplicate request correctly returned
null. The test invoked the installed 3-argument LoadFromFile_Internal
for each path, required a new non-null result for the last archive
(list/actor/animation/action/agent/05.unity3d), then checked the bytes
of the first object again. All six selected Unity tests passed at
the reduced soft limit. This is a direct loader test, not a playthrough
to the later action scene.

```sh
mkdir -p "$out/fd-qa" "$out/managed-qa"
(ulimit -n 64
 CRYSIRROR_HEADLESS_CAPTURE_AT=1400 target/release/crysirror play \
   "$GAME/AI-Syoujyo.exe" --headless --no-audio --frames 1430 \
   --data-dir "$out/fd-qa" --input-track "$out/ai.json" --capture "$out/fd.png")
cargo test --release --offline --locked -p crysirror-unity --features player --lib --no-run
# Use the test executable printed by the previous command as UNITY_TEST.
(ulimit -n 64
 UNITY_MONO_DATA="$GAME/AI-Syoujyo_Data" UNITY_DATA="$GAME/AI-Syoujyo_Data" \
 UNITY_QA_STATE="$out/managed-qa" "$UNITY_TEST" --include-ignored \
 --test-threads=1 --nocapture retained_reads_survive installed_bundle_descriptor_pressure \
 installed_renderer_visibility particle_program_preserves_raw_color billboard_signature)
```
