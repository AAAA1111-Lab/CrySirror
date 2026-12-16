# Unity Mono selector allocations, 2026-12-17

## Scope

The [catalog call sites](unity-mono-catalog-stalls-2026-12-16.md) run
twice per window. Both EventSystem.Update and GameLoadCharaWindow.Start
must see the current registration and card contents. The measured
installation has 10,469 and 591 PNGs. Managed objects, constructors,
setters, callbacks and both list initializations remain independent.

* Each MessagePack deserialize uses a single field buffer. Nested records
  drain their suffix before the parent appends the result. Managed reentry
  gets independent storage and every retained child remains rooted.
* Dictionary views and pairs share immutable generic arguments. Numeric
  entries initialize their packed storage directly. Capacity overloads
  still check signature and range. Custom comparers, referenced types and
  byte-limited heaps retain their normal storage policy.
* Builtin names use a bounded direct index and sparse overflow per domain.
  Binary readers and writers borrow the dispatcher's resolved signature.
  Heap replacements still validate shape, references, dimensions and pins.
  Nested payload accounting runs only under a byte limit or measurement.

## Reproduction

Use the [installed-data and compile settings](unity-mono-catalog-stalls-2026-12-16.md#reproduction).
Build the desktop release with the same profile as the prior control.
Recompile the C# harness after changes.

```sh
export CATALOG_ALLOCATIONS_DLL="$out/CatalogAllocations.exe"
mcs -optimize+ -out:"$CATALOG_ALLOCATIONS_DLL" crates/crysirror-dotnet/clr/tests/harness/CatalogAllocations.cs
mono "$CATALOG_ALLOCATIONS_DLL"
cargo test --offline --release --locked -p crysirror-clr \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --test catalog_allocations --test dictionary_float --test heap_generations \
  --no-fail-fast -- --include-ignored
```

On the M4 Max, use a separate QA directory and the same input track and
warm cache as the prior selector replay. Restrict continuous draws to the
two selector events. The render history before frame 1800 differs from
the previous longer run. Report the blocking ticks and callback times
separately from GPU waits. Compare PNGs at the same checkpoints.

```sh
export CRYSIRROR_CLR_BASELINE=1 CRYSIRROR_CLR_LLVM_REPORT=1
export CRYSIRROR_CLR_LLVM_CACHE="$cache" CRYSIRROR_CLR_INIT_REPORT=1
export CRYSIRROR_UNITY_TRANSITION_REPORT=1 CRYSIRROR_UNITY_PREFETCH_REPORT=1
export CRYSIRROR_CLR_HEAP_REPORT="$out/heap" CRYSIRROR_CLR_TRACE_THROWS=1
export CRYSIRROR_UNITY_COROUTINE_REPORT="$out/waits" CRYSIRROR_UNITY_DRAW_REPORT="$out/draw"
export CRYSIRROR_OFFSCREEN_TIMING_RANGE=1800:1940
export CRYSIRROR_HEADLESS_CAPTURE_AT=1340,1400,1800,1860,1908,1940
target/release/crysirror play "$GAME/AI-Syoujyo.exe" --headless --no-audio \
  --frames 1942 --input-track "$route" --data-dir "$out/qa" --capture "$out/screen.png"
```

## Release checks

The desktop release built. The CLR runs passed 17 catalog tests, one
dictionary-float test, four heap tests and the native frame comparison.
The Unity player run passed 21 selected tests, including 4,096 iterations
of nested MessagePack deserialization with managed callbacks and periodic
collection. No full-suite result is implied. The internal name-table test
ran separately with rustc on the module and its production type definitions
because assembly resource test binaries were absent locally.

In a local CLR harness, 6,000 iterations each allocated a capacity-three
Int32/Single dictionary, added two entries, copied and mutated it, then
inserted into an empty Int32/Int32 dictionary. The Mono and embedded
checksums were all 48,000. Median managed invocation times from 14
interleaved runs per binary were 81.89 and 74.96 ms. In a separate set of
10 pairs the median process instruction counts reported by macOS time -l
were 1.646 and 1.435 billion. These measurements isolate collection work.

## Installed selector replay

All runs use the same 1,942-tick track. P95 covers 141 continuously drawn
ticks (1800–1940). Memory is macOS peak physical footprint for the
player alone. The first candidate run overlapped another player and
background compilation. It is retained to show the extent of variation.

| Binary / run | Total s | Tick 1828 s | Tick 1913 s | P95 ms | P99 ms | GPU wait P95 ms | Peak GB | Retired instructions (trillions) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| control | 308.31 | 108.64 | 114.93 | 62.21 | 108640.40 | 0.00 | 4.777 | 5.211 |
| selector | 340.85 | 115.84 | 112.65 | 2101.10 | 112650.61 | 1639.67 | 4.807 | 5.071 |
| quiet | 282.18 | 104.75 | 109.30 | 48.63 | 104748.07 | 0.00 | 4.780 | 5.064 |

The control uses the prior release. Both selector and quiet use the
same new binary. The quiet replay was started after other observed
player and compiler processes finished. Each run has a fresh QA store.

| Run | First Update / Start (s) | Second Update / Start (s) | Heap at frame 1900 (bytes) |
|---|---:|---:|---:|
| control | 54.619 / 53.913 | 54.605 / 60.11 | 340,006,346 |
| selector | 58.839 / 56.885 | 54.579 / 57.843 | 340,007,626 |
| quiet | 51.817 / 52.825 | 53.303 / 55.841 | 340,006,346 |

All six checkpoint PNG files matched byte for byte across the three
replays. Each entered 5,324 distinct baseline methods and logged zero
demand compiles, compilation failures or interpreter fallback entries.
The quiet run still took 214 seconds combined on the two selector ticks.
Both had zero GPU wait. Repeated list population still dominates the
latency. The peak footprint was effectively unchanged. Neither this short
run nor the separate CLR measurement establishes a sustained frame rate,
a map memory improvement or playable character control. With one prior
control and differing machine load, the wall-time differences include
run-to-run variation.
