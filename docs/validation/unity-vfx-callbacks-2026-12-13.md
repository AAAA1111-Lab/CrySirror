# Unity 2019.4 VFX callback ABI and CLR follow-up

The Windows 2019.4.9f1 UnityEngine.VFXModule metadata declares
VFXSystemType.Spawner as zero and VFXTaskType.CustomCallbackSpawner as
0x10000004. The serialized task carries a processor PPtr and local name
to expression-index mappings. Event descriptions refer to system indices.
The managed Play and Stop overloads use Shader.PropertyToID for OnPlay
and OnStop. The public wrappers perform the event asset check themselves.

The three virtual calls on VFXSpawnerCallbacks take VFXSpawnerState,
VFXExpressionValues and VisualEffect in that order. State wrappers use
m_Ptr and m_Owner. The managed playing getter compares loopState to 2
and its setter selects 2 or 0. Expression wrappers carry an m_Ptr. All
three borrowed native payloads must expire after dispatch. Explicitly
copied events own independent storage. No host pointer enters the CLR.
Manager data comes from release class 937362698. No new persistent save
record or shared public API is involved.

## Unity CPU callback scope

The new 2019.4 registrations comprise 22 VFXSpawnerState, 12
VFXExpressionValues, five VFXManager and eight VisualEffect declarations.
The managed callback harness uses one synthetic serialized CPU system, a
real ScriptableObject callback class and two named events. It drives the
framework wrappers with custom task input mappings. The callback reads
scalar, vector, matrix, gradient, curve, texture and mesh properties.
It writes state and the event payload, then reads them back on an update.
The test disposes the original event after sending it and checks the
queued value at OnPlay. Both captured borrowed wrappers fail after return.
A paused frame does not advance the clock. A manual step advances by
0.125 seconds. Resuming at half rate with 0.75 seconds of frame time and
a 0.25 second cap advances the clock by 0.125 seconds. The test also
covers stop and reinitialization. The first run exposed a float64
evaluation-stack result being rejected by a float32 setter.

Two Rust tests cover loop phases, residual time across boundaries,
loop completion, degenerate durations and bounded large steps. These
are tests of the implemented scheduler. Timing at exact boundaries
has no native player differential. The manager settings asset path
and the owning state construction/destruction pair have no independent
asset test. Unsupported task and system types fail explicitly. Built-in
spawners, the full expression VM, particle simulation on GPU, camera
buffers and rendering remain outside this callback implementation.

## .NET 8 civil time

The release harness uses the same net8.0 DLL on CoreCLR 8.0.5, the
standalone Rust runtime and its embedded game policy. Each Rust policy
matched 1,350 rows (135 probes with ten inputs each). The DLL references
60 of 63 declared public DateOnly methods and constructors directly,
and 71 of 74 for TimeOnly. The other three per type are object overrides
of Equals(object), GetHashCode() and ToString(), exercised through
constrained or boxed dispatch. Counts use resolved MethodBase identities
for MemberRefs on the two types. They exclude inherited members and
private methods. The 1,198-row Utf8Extended regression also matched
under both policies.

The harness checks date and tick conversion, signed day wraps, subtraction,
half-open intervals across midnight, calendar and leap-year boundaries,
subsecond components, hash and comparison, deconstruction, exact and
general parsing, provider overloads, string and span input, UTF-16 and
UTF-8 output with guard regions, generic dispatch and exception classes.
General parsing rejects mixed date and clock input. Exact custom patterns
can consume both, after which the caller gets the requested component.
The arithmetic probes include both TimeSpan extremes and the arm64
conversion of non-finite floating-point values. The reference uses
invariant globalization and UTC. Other cultures, malformed input outside
the probes, exception messages, raw struct layout, JSON and exhaustive
runtime version parity are unverified.

```sh
set -eu
export TZ=UTC DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1
f="$(mktemp -d)"
dotnet new console --no-restore -n Civil -f net8.0 -o "$f"
cp crates/crysirror-dotnet/tests/fixtures/CivilTime.cs "$f/Program.cs"
dotnet build "$f/Civil.csproj" -c Release -p:NuGetAudit=false
export CIVIL_DLL="$f/bin/Release/net8.0/Civil.dll"
export CIVIL_REFERENCE="$f/expected"
dotnet "$CIVIL_DLL" >"$CIVIL_REFERENCE"
cargo test --offline --locked --release -p crysirror-dotnet --features managed-runtime \
  --test civil_time -- --ignored --nocapture
```

## Runtime AnimationClip editing

All three AnimationModule versions declare SetCurve with relative path,
System.Type, property name and AnimationCurve. The 2017 sample call
is an instance internal call. The two later versions route through a
static four-argument sample call. All three two-argument AddClip
wrappers send Int32.MinValue and Int32.MaxValue for the full range.

Script-created legacy clips copy scalar key values and tangents into
the same track format used by the sampler. Matching uses path, component
class and property. Null removes that track. Editing and clearing
invalidate decoded data. Live states retain the requested time range
independently of the current clip extent. Aligned four-channel rotation
keys use the hemisphere of their preceding key and flip slopes together.
The code rejects incomplete rotation channels during sampling and
misaligned key times during continuity correction. Supported mappings
are local position, local scale and local quaternion rotation, UI
anchored position, size delta, group alpha and GameObject activation.
Arbitrary script, material and editor bindings are outside this set.
Imported packed quaternion rewriting has no coverage.

## Unity reproduction

Use the environment and LegacyGuiHarness and VfxValues build commands in
[the preceding validation](unity-legacy-gui-2026-12-13.md#reproduction).
Use only the framework modules and the harness DLLs. No installed game
code, saved data, scene bundles or player executable are needed.

```sh
for year in 2017 2018 2019; do
  case "$year" in
    2017) dir="$UNITY_MODULES_2017" ;;
    2018) dir="$UNITY_MODULES_2018" ;;
    2019) dir="$UNITY_MODULES_2019" ;;
  esac
  mcs -target:library -nostdlib -r:"$dir/mscorlib.dll" -r:"$dir/System.Core.dll" \
    -r:"$dir/UnityEngine.CoreModule.dll" -r:"$dir/UnityEngine.AnimationModule.dll" \
    -out:"$LEGACY_GUI_PROBES/RuntimeCurves$year.dll" \
    crates/crysirror-unity/tests/fixtures/RuntimeCurves.cs
done
export UNITY_MATRIX_DIR="$(mktemp -d)"
cargo test --config 'profile.release.package.crysirror-unity.codegen-units=16' \
  --offline --locked --release -p crysirror-unity --features player --lib -- \
  runtime_curves legacy_clip_takes_extent_of_every_curve framework_icall_inventory \
  legacy_gui:: native::bind::vfx:: --include-ignored --test-threads=1 --nocapture
```

| Framework | MethodDefs | Previously unbound | Newly matched | Still unbound |
| --- | ---: | ---: | ---: | ---: |
| 2017.4.24f1 | 6,118 | 359 | 1 | 358 |
| 2018.2.21f1 | 6,449 | 296 | 1 | 295 |
| 2019.4.9f1 | 7,679 | 635 | 48 | 587 |

Each row uses the same module names, MVIDs and tokens before and after.
No previous candidate became unbound. The three profiles overlap. A
candidate records a matching registration. The scan cannot establish
semantic completeness, native rendering quality or player performance.

The first RuntimeCurves run returned 9 on 2017.4 because previously
attached AnimationState objects kept their old length after ClearCurves.
After retaining the requested frame interval, all three module sets
passed. The script checks independent source-curve ownership, path-based
position and child scale, replacement, null removal, antipodal quaternion
correction and clearing followed by sampling. It checks both full and
15–45 frame states at 60 fps. Their lengths change from 1 and 0.5 seconds
to zero, then recover after re-adding a track. UI-specific mappings have
no direct sampling test here.

The final release run passed all nine selected tests, including the
inventory. A second run of the same test binary passed 15 additional
tests for animator clocks, curve weights, constraints, masking, event
ordering, graph blending, gradients and CPU skinning. One GPU pose
test remained ignored. No player, game assembly or installed scene ran.
