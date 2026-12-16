# Unity Mono character selection, 16 December 2026

## What was measured

Apple M4 Max, Metal, desktop release, 1920 × 1080, uncapped offscreen,
silent, no user save writes. Separate empty QA profiles for every run.
The AI installation exposed 10,469 female and 591 male files. Results
depend on catalog contents. No texture, mip, resolution, input or gameplay
substitution. The [initial 1,430-frame comparison](unity-clr-baseline-2026-12-16.md)
used the same installation. Cold and warm refer to the CLR disk code cache.
System file caches were left alone.

The 1,970-frame control completed in 409.30 s with a 5,370,237,200-byte
peak physical footprint. On frames 1829 and 1914 the main-thread lifecycle
blocked for 161,217 and 156,415 ms. The callbacks were EventSystem.Update
(82,311 and 78,332 ms) and GameLoadCharaWindow.Start (78,852 and 77,979 ms).
The shipped ReCreateList and Start both call InitCharaList. Only Start
sets IsStartUp at its end. Removing either scan would change the script.
The read pipeline recorded 54,730 read hits and 353,794 document hits.
That cache does not remove managed constructors or callbacks.

Among 3,195 sampled main-thread stacks in the first stall, 1,326 included
MessagePack, 1,108 returned into the CLR from deserialization, 569 included
dictionary dispatch, 475 included the allocator and 12 included GC. These
sets overlap. The baseline counted 504,065,732 entries and resumptions
and zero missing native entries. Code coverage alone cannot address this cost.

A separate instrumented allocation census on the intermediate build used
Darwin MallocStackLogging=lite and malloc_history -callTree -ignoreThreads.
At the frame 700 checkpoint it reported 1,867 MiB of live allocations.
Generated model and texture registration accounted for 540 MiB in 667
allocations. Managed assembly admission included 92.4 MiB in metadata
and 81.8 MiB in the baseline compiler path. The CLR logical heap report
counted 380,682 objects and 289,290,656 payload bytes. These overlap with
the allocator census. The earlier control showed about 1.8 GiB attributed
to graphics in vmmap after the first selection. The process footprint on
unified memory already includes charged graphics resources. Do not sum
these totals. A trial macOS allocator purge reported zero bytes released
and was discarded.

## Runtime changes

- Direct arm64 helpers for simple loads, stores and stack operations retain
  prefix, stack, GC, instruction budget, scheduler and optimized region guards.
  Unhandled cases go through the existing CLR operation.
- Freeze validated defaults and constant initialization images. Write access
  detaches fields, including nested structs. Only a resolved call to the
  fieldless Object constructor and a verified pure initializer can be folded
  into the delegated constructor path. Binding changes revoke that plan.
- Reuse immutable zero-capacity dictionary storage for the same closed type.
  The cache is bounded, holds no GC roots, checks generations and detaches on
  mutation. Initial growth replaces the arrays. Explicit comparer, interface,
  serialization and generic signature handling remain separate.
- Skip empty leaves in payload traversal after the containing slot is charged.
  Nested types, method arguments, byrefs and value types stay accounted.
- The intermediate run selected both characters, then stopped at frame 2134
  on List.GetEnumerator. A minimal List<Child> viewed as IEnumerable<Parent>
  reproduced the exact erased LINQ signature failure. Validate the closed
  covariant interface with the CLR type system. Keep the real source element
  type, enumerator state, identity and version checks.

## Reproduction

Use a fresh `out=$(mktemp -d)`, then generate `ai.json` and `ec.json` with
the input script in [character lists](unity-character-lists-2026-12-16.md).
Keep original installations read-only. Define GAME and EC as the two
installation directories. Machine code caching is per local profile.

```sh
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --config 'profile.release.package.crysirror-desktop.codegen-units=16'
export UNITY_MODULES_2018="$GAME/AI-Syoujyo_Data/Managed"
export CATALOG_ALLOCATIONS_DLL="$out/CatalogAllocations.exe"
export DICTIONARY_FLOAT_DLL="$out/DictionaryFloat.exe"
mcs -optimize+ -out:"$CATALOG_ALLOCATIONS_DLL" crates/crysirror-dotnet/clr/tests/harness/CatalogAllocations.cs
mcs -optimize+ -out:"$DICTIONARY_FLOAT_DLL" crates/crysirror-dotnet/clr/tests/harness/DictionaryFloat.cs
mono "$CATALOG_ALLOCATIONS_DLL"
mono "$DICTIONARY_FLOAT_DLL"
cargo test --offline --locked --release -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test catalog_allocations --test dictionary_float --test heap_generations \
  --test baseline --test llvm_dll --test llvm_regions --test method_compilation \
  --no-fail-fast -- --include-ignored --nocapture

python3 - "$out" <<'PY'
import pathlib,sys,json
out=pathlib.Path(sys.argv[1])
data=json.loads((out/'ai.json').read_text())
for f,x,y in [(1980,947,579),(2020,1122,957)]:
    for dt in [-6,0,3]:
        keys=['mouse_left'] if not dt else []
        data.append(dict(frame=f+dt,pointer=[x,y],down=keys,pressed=keys))
for frame,key,end in [(2250,'enter',2253),(2340,'enter',2343),(2420,'w',2475),(2510,'escape',2513)]:
    data.extend([dict(frame=frame,down=[key],pressed=[key]),dict(frame=end,down=[],pressed=[])])
(out/'gameplay.json').write_text(json.dumps(data))
PY
export CRYSIRROR_CLR_BASELINE=1 CRYSIRROR_CLR_LLVM_REPORT=1
export CRYSIRROR_UNITY_TRANSITION_REPORT=1
run_mono() {
  mkdir "$out/$1-qa"
  CRYSIRROR_UNITY_DRAW_REPORT="$out/$1.draw" CRYSIRROR_HEADLESS_CAPTURE_AT="$4" \
    CRYSIRROR_OFFSCREEN_TIMING_RANGE="$5" /usr/bin/time -l \
    target/release/crysirror play "$2" --headless --no-audio --frames "$3" \
    --input-track "$out/$6.json" --data-dir "$out/$1-qa" --capture "$out/$1.png" \
    >"$out/$1-result.json" 2>"$out/$1.log"
}
export CRYSIRROR_CLR_LLVM_CACHE="$out/ec-code"
run_mono ec-test "$EC/EmotionCreators.exe" 1600 1510,1560,1585 1400:1599 ec
export CRYSIRROR_CLR_LLVM_CACHE="$out/ai-code" CRYSIRROR_CLR_INIT_REPORT=1
run_mono cold "$GAME/AI-Syoujyo.exe" 1430 1180,1210,1250,1340,1400 1040:1429 ai
run_mono warm "$GAME/AI-Syoujyo.exe" 1430 1180,1210,1250,1340,1400 1040:1429 ai
export CRYSIRROR_UNITY_PREFETCH_REPORT=1
run_mono pick "$GAME/AI-Syoujyo.exe" 2600 \
  1340,1400,1800,1860,1908,1940,1969,2008,2060,2130,2150,2230,2290,2360,2410,2480,2560 \
  1040:2599 gameplay
```

The recorded extended runs used an already populated authenticated cache
with the same DLLs. The cold and warm pair used a separate new cache.
Compare tick_and_submit_ms over ticks 1250 through 1429 with nearest-rank
quantiles. Use peak memory footprint from time -l rather than maximum RSS.
The extended route includes monitoring overhead and is compared by lifecycle
frame, not by whole-run time against the shorter control.

## Measured results

One run per configuration with other processes on this Mac. Decimal GB
for process results, MiB/GiB for the OS categories above. The first two
rows are prior measurements. Recompile includes calls to CLR helpers.

| AI, 1,430 frames | Wall s | Median ms | P95 ms | P99 ms | Max ms | Peak bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Previous baseline disabled | 66.91 | 49.33 | 80.34 | 270.93 | 287.05 | 5,201,105,000 |
| Previous warm | 72.36 | 50.19 | 60.38 | 69.93 | 70.57 | 5,175,726,184 |
| Updated cold | 56.27 | 43.49 | 45.38 | 47.74 | 48.31 | 5,313,204,448 |
| Updated warm | 56.36 | 43.71 | 45.18 | 46.52 | 46.83 | 5,253,452,024 |

Updated cold and warm each compiled or admitted 173,632 of 173,632 loaded
CIL bodies and entered 4,055 distinct methods with zero missing baseline
lookups. Warm cache hits were 84/84 DLLs with bodies. The separate LLVM tier
accepted 144 leaf methods and rejected 28, which still had baseline code.
The five checkpoints (1180, 1210, 1250, 1340, 1400) matched the previous
warm RGBA images exactly in both runs. Both ended with 349 program draws
and no program errors. The initial submission remains expensive. The maximum
in ticks 1040–1249 was 2,660.06 ms cold and 2,673.85 ms warm. Cold and warm
wall times were very similar. No repeatable improvement in title peak
memory is established. Two overlapping development runs were discarded.

EC completed 1,600 frames in 97.34 s, 5,609,149,048 bytes peak. All PNGs
(1510, 1560, 1585, final) matched the previous character editor run. There
were 31 program draws, no program errors, 6,027 distinct baseline entries
and no missed lookups. Previous run 100.58 s and 5,342,728,824 bytes peak.
The previous EC run was a behavior reference with different instrumentation.

## Selection and transition

The same track entered the female selector, selected a card, confirmed
and reached the male selector. PNGs matched the control byte for byte at
1340, 1400, 1800, 1860, 1908, 1940 and 1969. In the longer route the click
at 1980 changed the selected player, the frame 2008 PNG matched the
intermediate run and the click at 2020 began the scene transition.

| AI route | Control | CLR update |
| --- | ---: | ---: |
| Time through frame 1969, seconds | 409.30 | ~365.82 |
| Peak through frame 1969, bytes | 5,370,237,200 | 5,055,828,528 |
| Frame 1829 lifecycle, ms | 161,217 | 140,675 |
| Frame 1914 lifecycle, ms | 156,415 | 142,567 |
| Both stalls, ms | 317,632 | 283,242 |

The control ended at 1970 frames. For the longer replay, a watcher
sampled Darwin proc_pid_rusage every 250 ms. Elapsed time starts with
the first process observation and ends when the 1969 capture appears.
The high-water mark is the lifetime maximum at that observation.
One measured decrease of 314 MB in this segment does not establish a
steady-state reduction. Both vmmap snapshots after the first confirmation
reported a 4.2 GiB footprint. The samples in the updated stall still included
775 MessagePack stacks, 650 CLR reentries, 376 dictionary stacks, 286
allocator stacks and 9 GC stacks of 1,968. The two callbacks at frame 1829
took 70,052 and 70,571 ms. At 1914 they took 72,285 and 70,179 ms.
Input remains blocked while those calls run.

The CLR update passed the former frame 2134 error. The frame 2095 lifecycle
took 79,603 ms including another 73,306 ms in GameLoadCharaWindow.Start.
The loading screen advanced through frame 2560. The final lifecycle
record at 2578 reported 108,410 Unity objects and 1,620,753 CLR objects
before a VFX global system budget error. This run took 516.51 s and peaked
at 9,869,782,032 bytes. It executed 11,238 distinct baseline methods
with 629,155,358 entries or resumptions and zero missing baseline entries.
These counts include calls into runtime helpers. The high-water mark
includes the map load, which the shorter control never reached.

The two harnesses exited successfully on Mono. The release CLR test run
passed 18 top-level tests across seven targets including the explicit
ignored tests. Nested child runs of the cache test are counted once.

## Particle admission follow-up

A ParticleSystem with an enabled renderer could consume a VFX slot even
before it had played. The adapter now keeps its published coordinate frame
for subsequent script calls and defers the simulation slot until there is
work. A paused system, explicit particles, manual emissions and a draining
previous submission of the same epoch still qualify. Clearing changes the
epoch. Destroyed components also lose their cached conversion. No shared
simulation budgets, particle counts or game data were changed.

The release desktop build succeeded. The release particle filter passed
11 tests with three installed-data tests excluded from that invocation.
Use fresh scratch directories with the same GAME and EC values as above.

```sh
export UNITY_MONO_DATA="$GAME/AI-Syoujyo_Data" UNITY_DATA="$EC/EmotionCreators_Data"
export UNITY_QA_STATE="$out/particle-state"
mkdir -p "$UNITY_QA_STATE"
cargo test --release --locked --offline -p crysirror-unity --features player --lib \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  particle -- --include-ignored --test-threads=1
run_mono map "$GAME/AI-Syoujyo.exe" 3300 \
  1340,1400,1800,1860,1908,1940,1969,2008,2060,2130,2150,2230,2290,2360,2410,2480,2560,2600,2700,2850,3000,3200 \
  1040:2599 gameplay
```

The timing collector rejected a first attempt using the longer sampling
range 1040–3299 before gameplay. The command above keeps the earlier
timing range and extends only the frame limit and checkpoints.

All three installed tests passed in a second invocation of the same
release test binary with the ignored filter and one test thread. The two
AI module tests exercised motion curves, reads and scripted particles.
The EC test exercised legacy emission, simulation and animation.

The follow-up reached frame 1969 in about 385.94 s with a 5,280,075,928-byte
peak at that checkpoint. Lifecycle stalls were 150,409 and 147,751 ms.
The third scan in GameLoadCharaWindow.Start took 79,774 ms at 2095.
All 17 captured PNGs through 2560 matched the preceding extended replay
byte for byte. Frame 2578 again recorded 108,410 Unity objects and
1,620,753 CLR objects. The route exited with the same VFX budget error
at 546.57 s and a 9,936,628,824-byte peak. A vmmap snapshot after the 2480
capture showed a 5.4 GiB physical footprint, with 2.9 GiB of small malloc
regions and 1.0 GiB of owned unmapped graphics. The later peak has no
matching allocation census. It cannot be attributed solely to particles.

The title submitted all 8 emitting systems. For the map, 245 candidates
after sub-emitter removal yielded 242 submitted systems, all emitting,
with 242 emitters and 36,977 particles of configured capacity. Candidate
counts precede layer filtering and conversion. The exact reason for
excluding each of the other three was not measured. The shared
[CPU world](../../crates/crysirror-vfx/src/simulation.rs) admits 128
systems, 256 emitters and 200,000 particles by default. Its first count
check fails. Each instance owns its transform and timeline. Dropping
active effects or indiscriminately merging their transforms would change
the output. Configurable shared-world admission is outside the Unity/CLR
change. The original loading panel was still present. The scripted Enter,
W and Escape inputs during loading establish no gameplay, movement or
menu response. No windowed, hardware audio or other platform measurements.
