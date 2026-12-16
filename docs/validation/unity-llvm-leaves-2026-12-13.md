# Unity CLR integer recompilation and framework probes, 2026-12-13

## Execution contract

Apple Silicon macOS game domains enable LLVM by default. Both Unity
Mono and IL2CPP create these domains. The default private directory is
`$HOME/Library/Caches/CrySirror/llvm-v1`. Set `CRYSIRROR_CLR_LLVM_CACHE=0`
to disable tiering. An absolute path overrides the cache location for
both game and standalone CLR domains. Standalone CLR remains opt-in.
Relative and empty overrides do not enable the compiler. Keep the cache
outside all guest mounts. The host creates the directory with mode 0700
and rejects roots with permissions for other users. Set
`CRYSIRROR_CLR_LLVM_REPORT=1` to print counters at domain shutdown.
The worker checks for an active Xcode toolchain before invoking Clang.
The existing `CRYSIRROR_CLR_LEAF_JIT`
switch independently selects the comparison kernels. Neither backend builds
for iOS. Other host targets continue to interpret.

Mono loads the original CIL. For supported IL2CPP methods the Rust frontend
resolves a Windows i386 or AMD64 entry, lifts it to checked scalar CIL and
registers its original module, token and entry RVA in the CLR. Both routes
retain their normal method handles, metadata and IL bodies. All call resolution, GC, exception handling and guest data stay in the
existing runtime. The whole-method tier accepts pure static straight-line i32/u32 expressions with
one to four arguments, up to 32 i32/u32 locals, no exception regions and at most 64
pre-return instructions can enter this tier. Overflow-checking instructions,
calls, memory operations, branches, generic instantiations, unsupported
signatures and insufficient scheduler or step budget use normal execution.
A failed native lift still reports its original error.

In addition to these whole methods, admitted Mono assemblies can contribute
[integer expressions inside mixed methods](unity-llvm-regions-render-2026-12-13.md).
The CLR still executes the enclosing calls, branches and handlers. Disable
only this extra scan with `CRYSIRROR_CLR_LLVM_REGIONS=0`.

The CLR tracks up to 8,192 candidates. In game domains both initial
and dynamic DLL loads now submit eligible MethodDefs without waiting for
first invocation. The nonblocking queue has capacity for 2,048 eager
entries, 512 distinct expression shapes and 128 hot entries. Set `CRYSIRROR_CLR_LLVM_EAGER=0` to
retain hot-only admission after 64 calls. The same 64-call policy applies
to lifted IL. Rejected or unavailable entries continue through the CLR.
The module report counts MethodDefs queued, including compiler work
that may still fail. The shutdown counters measure installed code and
actual native calls. See [DLL and serialization checks](unity-odin-dll-2026-12-13.md).
The compiler worker lowers method bodies
and batches up to 32 pending expressions per Clang invocation. Each symbol
must have a relocation-free, independently validated arm64 body with a
fixed C ABI. An uninitialized local read rejects the plan. A ready leaf
can return directly after call-depth, arity and type-initializer checks.
It charges the entire CIL instruction count including ret and performs a
GC safepoint. Scheduling boundaries, small step budgets, profiling and GC
stress retain the frame path. The
compiler processes no guest symbols, paths, native code or raw LLVM IR.
The runtime checks the instruction subset and installs immutable anonymous
RX pages after writing them. A batch now shares one mapping
rounded to the host page size (16 KiB here), counted once in `rx_bytes`.
The 32 functions per batch at 512 bytes each fit one such page. In the
worst case of single-function batches, the eager domain cap of 2,176
successful installs bounds RX mappings at 34 MiB on this machine.

The SHA-256 key covers a schema and target ABI, Clang version, assembly
digest and token or native image and loaded metadata digests plus the
original module, MethodDef and RVA, argument count, CIL and emitted IR.
This is a local lookup key. Different binaries are accepted and compiled
independently. The cache stores only a fingerprint, native leaf and keyed
BLAKE3 tag, with no module data, object addresses, register state or guest
files. Each root has a host-only random key. The digest probes four ways among
4,096 replaceable slots (576 bytes maximum payload per file, excluding
filesystem overhead). Reads verify the full key and tag before mapping.
Writes publish via same-directory rename. Do not share the host key or
import third-party caches. The host, directory and compiler are trusted.
The compiler version query is still required on warm startup. A compiler
or mapping failure leaves the interpreter available.

## Default activation check

The two release harnesses below passed after enabling automatic tiering.
Child processes used isolated home directories and removed the cache override.
Each of the i386, AMD64 and .NET 8 inputs produced one fresh compilation on
first use, one disk hit and zero recompilations after restart. All three
executed native calls. With the override set to `0`, the game CLR reported
no tier and created no default directory. Standalone `Runtime::new()` also
reported no tier with the override unset. Explicit directory selection,
invalid roots, tampered entries and changed metadata were retested. These
checks do not launch a game.

## Release measurements before changing the default

Apple M4 Max, macOS arm64, Apple Clang 21.0.0. Five repetitions of the
same release harness, under shared machine load. Each row reports medians
across the five repetitions. Per-call times are batch elapsed time divided
by 4,096 calls, including host invocation and result checks. Each process
measures 21 batches after readiness. Timings include calls where the
scheduler selected the interpreter. Ready time starts before 128 initial
calls and ends at the first observed install, sampled at 1 ms intervals.
It excludes assembly loading and initial image hashing. The worker is
asynchronous. This delay is not a measured frame stall.

| Input | CIL steps | Interpreter ns/call | Warm ns/call | Interpreter / warm batch P95 ns/call | Cold / warm ready ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Synthetic i386 method | 6 | 185 | 151 | 189 / 154 | 31.25 / 11.40 |
| Synthetic AMD64 method | 6 | 183 | 147 | 190 / 152 | 30.19 / 11.36 |
| .NET 8 Mix | 32 | 494 | 267 | 502 / 276 | 31.57 / 12.62 |

Both tests passed in fresh child processes with the tier off, cold,
warm, corrupted and with an invalid cache directory. Changing the
metadata independently forced recompilation for each lifted input.
The .NET 8 reference supplied 512 sets of signed inputs, including
negative and oversized shift counts. Checked overflow stayed on the
interpreter. All three methods retained their original step counts and
failed with one step too little. No proprietary application, game
startup, frame rate, process memory or rendering comparison was tested.
The two architecture probes exercise lift, install, origin registration
and invocation directly. A separate synthetic PE32 test runs the full
LoadedModule path with real registration and metadata tables. It alternates
a wrapper selected by name and its callee selected by token. The first load
compiled one function, the second reused one, and changing one unused DOS
header byte forced recompilation. Each domain reported 256 native calls.
17 additional decoder, registration and call tests passed. Building these
tests required correcting two test-only ObjectRef uses after the CLR array
accessor changed to return values by copy. An initial substring filter
also selected an installed-data test which exited on the missing
ROOM_GIRL_ROOT environment variable before any file reads. The exact
selection below excludes that test.

## Reproduction

From the repository root, with .NET 8 and Xcode command-line tools:

```sh
p="$(mktemp -d)"
dotnet new console -f net8.0 -o "$p" --no-restore -n Leaf
cp crates/crysirror-dotnet/tests/fixtures/LlvmLeaf.cs "$p/Program.cs"
dotnet build -c Release "$p/Leaf.csproj"
export LLVM_LEAF_DLL="$p/bin/Release/net8.0/Leaf.dll"
export LLVM_LEAF_REF="$p/reference"
dotnet "$LLVM_LEAF_DLL" > "$LLVM_LEAF_REF"
cargo test --offline --locked --release -p crysirror-il2cpp --features runtime \
  --test llvm_leaf -- --ignored --nocapture --test-threads=1
export CRYSIRROR_CLR_LLVM_CACHE="$(mktemp -d)"
for run in cold warm; do
  cargo test --offline --locked --release -p crysirror-il2cpp --features runtime \
    --test llvm_load -- --ignored --nocapture --test-threads=1
done
unset CRYSIRROR_CLR_LLVM_CACHE
cargo test --offline --locked --release -p crysirror-clr --test scalar_il
CRYSIRROR_CLR_LLVM_CACHE="$(mktemp -d)" cargo test --release --locked --offline \
  -p crysirror-il2cpp --features runtime --lib -- --ignored --exact \
  code::tests::llvm_pe32_domain_keeps_method_identity_across_reload --nocapture
cargo test --release --locked --offline -p crysirror-il2cpp --features runtime \
  --lib -- native_image::tests:: code::tests:: --skip vector_code::
```

All five scalar IL tests passed. The separate leaf_select regression ran
against the 2018 and 2019 framework mscorlib and CoreModule assemblies with
the comparison switch off and on (four successful invocations). The enabled
runs each reported two comparison kernels, 13 calls and zero LLVM calls.

## Unity framework behavior

The 2017.4.24f1 CoreModule passes BootConfigData handles to static calls.
2018.2.21f1 and 2019.4.9f1 use instance calls and indexed reads. State
belongs to a CLR binding context and a handle, with a 4 MiB accounting
limit. The probe calls the original wrappers to verify aliasing, handle
isolation, append order, replacing a list, valueless keys, Unicode and
missing entries. Handles begin empty. This does not load a boot.config
file or configure host devices.

The 2019.4.9f1 LocalizationModule creates class 2083778819. Its
locale code, editor flag and first/second string pairs are stored on the
asset. The probe calls the constructor, writes and reads properties and
checks that replacing a translation leaves one pair. This covers runtime
assets. Deserializing arbitrary existing assets and the native player's
missing-key behavior remain unverified. The adapter returns the original
string when a translation is absent.

For these tests set `UNITY_MODULES_2017`, `UNITY_MODULES_2018` and
`UNITY_MODULES_2019` to framework directories for the three versions.
The inventory reads UnityEngine modules only. A name and arity binding
can still have incomplete semantics.

```sh
export UNITY_MATRIX_DIR="$(mktemp -d)"
cargo test --locked --offline --release -p crysirror-unity --features player --lib \
  -- framework_configuration nav_settings::agent::sample:: framework_icall_inventory \
  --include-ignored --test-threads=1 --nocapture
```

NavMeshAgent.SamplePathPosition consumes the agent's next position,
remaining corners, transformed polygons, portal adjacency and active link
areas. It writes position, normal, distance, mask and stop flag through
the managed NavMeshHit reference. Two synthetic route tests exercise
a turn, an excluded strip, distance truncation, path end, a disabled mask
and a link crossing. Each of the three AIModule assemblies was also
invoked with an agent lacking a path to check the stop result and the
managed hit and position getters. Overlapping surfaces, detailed slope
distances and native no-path and missing-key defaults have no retail
player differential evidence.

The release selection passed 19 tests, including the four new framework
and route tests plus the inventory and existing media, animation, VFX and
legacy GUI regressions. The inventory delta removes exactly these 19
versioned entries and adds no new unbound entries.

| Unity framework | Unbound before | Unbound after | Total internal calls |
| --- | ---: | ---: | ---: |
| 2017.4.24f1 | 350 | 346 | 6118 |
| 2018.2.21f1 | 268 | 264 | 6449 |
| 2019.4.9f1 | 556 | 545 | 7679 |


## Hot method admission and call cost

Release on Apple Silicon macOS, measured using the synthetic llvm_load
harness. The old tier installed zero of 32 hot expressions after 192
single-use definitions and 4,000 batches. With LLVM_LOAD_PREFIX=0 the
old tier admitted all 32 in 488.83 ms. The new tier's independent cold
run without the prefix took 36.71 ms.

The table uses medians of five process pairs, each pair sharing a fresh
private directory. One batch invokes 32 functions 32 times each and checks
all 1,024 returned values. The steady segment begins with the first full
batch after all 32 are ready and runs for 301 batches. A warm process still
starts in the interpreter. Time to ready includes hotness counters,
toolchain detection and cache validation. Max is the worst sample of all
five processes in each row. Only the cold-prefix baseline used one process.

| 192 earlier definitions | Ready ms | All P50 / P95 / P99 µs | Steady P50 / P95 / P99 µs | All max µs |
| --- | ---: | --- | --- | ---: |
| Previous cold | never | 168.13 / 177.38 / 190.00 | unavailable | 227.42 |
| New cold | 37.63 | 75.83 / 173.88 / 176.04 | 74.33 / 76.25 / 78.08 | 410.17 |
| New warm | 14.48 | 75.04 / 174.08 / 184.54 | 75.00 / 77.71 / 80.33 | 367.58 |

These five pairs ran after the desktop link completed. All five second
processes hit 32/32 entries. A separate cold run during concurrent release
compilation took 141.19 ms to ready, with one 2.84 ms batch and a steady
maximum of 86.21 µs. This observed difference does not establish causality.
Cold-process outliers remain. The 32 mappings occupied 524,288 bytes.
The separate .NET 8 reference test checked 512 vectors and checked
overflow fallback. Its 32-step expression took 492 ns/call interpreted
and 187 ns/call warm. The lifted i386 and AMD64 probes preserved step
counts, cache invalidation and return values. The locals test independently
verified 4,096 machine-code calls with zero initialization, snapshot loads
and overwrites. These probes exclude game code, rendering, asset work,
device scheduling and presentation. They cannot establish frame pacing.

## Unity 2018.2 player APIs

Only Unity framework modules and purpose-built input and media were loaded.
No title, scene playback, customer assembly, network service, physical XR
device, game save, or player installation was exercised. The inventory uses
the module MVID and method token for each row. The CLR's name, arity and
static/instance match is a candidate. A registration cannot establish
equivalent semantics, overload resolution or native rendering. Windows
constant-return functions and native missing-method exceptions are covered
separately by the existing player_stubs implementation.

- RenderPassAttachment uses asset fields. The real managed constructor,
  BindSurface, BindResolveSurface and Clear ran. Tests read back store
  transitions, mip, depth slice, opaque buffer pointer, color, depth and
  stencil. RenderBuffer aliases share load/store state per surface.
  Color and depth stay independent. No full scriptable render pipeline,
  hardware pass, multisample resolve or GPU synchronization was tested.
  Visibility lookups and shader pass IDs lack a rendering differential.
- UnityConnect and UnityAds local settings share serialized class 310.
  Harness checks include separate flags, URL strings and per-platform IDs.
  No advertising or telemetry traffic is generated.
- Legacy VideoPlaybackMgr owns its streams and callback roots per domain.
  Opening reads from client storage on a worker. Update dispatches
  callbacks outside the manager lock. A five-picture WebM checks status
  for missing input, readiness, dimensions, FPS, duration, ordinal output,
  texture bytes against the shared decoder, repeated pulls, single steps,
  skipped and retained pictures, pause, speed, looping and release.
  Duration and count use available container timing until the decoded end.
  Variable-rate totals, anamorphic pixels, decoder error callbacks,
  synchronization with hardware audio and native-player comparisons
  remain unverified. The software output uses square pixels and RGBA.
- The explicit VR test provider drives XR tracking and the legacy input
  state. Tests check six tracked poses, a hardware tracker, recentering,
  axis selection across two controllers, names, a shared button held by
  two controllers and reset. This does not enable physical XR.
- The 2018.2 InputModule callback ABI uses a 20-byte event header and a
  transient guest buffer. The synthetic C# listener observes update
  ordering, copied payloads, sequential IDs and one-shot consumption.
  The 2019 callback ABI, hardware polling and device-specific IOCTLs
  are outside this implementation.

Repeat the focused tests with the framework directories from above:

```sh
p="$(mktemp -d)"
export UNITY_MATRIX_DIR="$p/matrix"
export UNITY_EVENT_PROBE="$p/NativeEvents2018.dll"
export UNITY_VP8_PROBE="$p/frames.webm"
mcs -target:library -r:"$UNITY_MODULES_2018/UnityEngine.InputModule.dll" \
  -out:"$UNITY_EVENT_PROBE" crates/crysirror-unity/tools/NativeEvents2018.cs
ffmpeg -loglevel error -f lavfi -i 'testsrc2=size=64x48:rate=5:duration=1' \
  -c:v libvpx -g 1 -threads 1 "$UNITY_VP8_PROBE"
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  framework18:: video::legacy:: xr::tracking:: native_events:: host_edges_match \
  framework_icall_inventory --include-ignored --test-threads=1 --nocapture
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```

The release Unity selection passed 25 tests with 241 others filtered.
The new audio test checks listener selection across activation changes,
a copied low-pass curve evaluated at its midpoint and two identical
Unicode writes to the log. It does not assert audible filter output.
The event test also rejects a short header without consuming a queue
slot and observes the mock device discovery callback.

| Framework | MethodDefs | Unbound before | New candidates | Unbound after |
| --- | ---: | ---: | ---: | ---: |
| 2017.4.24f1 | 6118 | 346 | 43 | 303 |
| 2018.2.21f1 | 6449 | 264 | 94 | 170 |
| 2019.4.9f1 | 7679 | 545 | 49 | 496 |

The before/after identity sets are equal and no candidate became
unbound. For 2018.2 the 94 changes comprise 26 rendering descriptors,
IDs and object lookups, 18 service settings, 27 video, 12 VR test
provider, 7 event-system, 3 audio and 1 logging calls. The seven input
entries exclude IOCTL and SetPollingFrequency. The framework is still
missing 170 registrations, including ScriptableRenderContext (15),
CullResults (10), the two sprite data extension classes (17), DynamicGI
and GIDebugVisualisation (19), MovieTexture (9), StylePainter (8) and
NetworkTransport (7). The framework inventory test writes every
remaining name and arity to the .missing files. The per-module .tsv
also retains the exact token even if names collide. Neither matrix
measures semantic completeness or the coverage of CLR APIs.

An additional synthetic PE32 reload test initially failed when an
ineligible wrapper with a call instruction consumed queue space and
incremented the rejection counter. The CLR now checks its validated
instruction boundaries before admission, so operand bytes do not cause
false positives. The unchanged reload test passed with opposite method
resolution orders, reuse of cached code and changed-image invalidation.
The four compiler tests ran again after this filter change. The Unity
selection and standalone scalar suite preceded the final admission filter.
The final desktop release build includes that filter. No game was started.

The scalar IL suite separately passed five release tests for rejection,
managed dispatch, branches, field isolation and nested argument order.
