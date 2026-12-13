# Unity Mono picking and CLR stream APIs, 2026-12-12

## API boundaries

The original managed wrappers were inspected in EC 2017.4.24f1, AI
2018.2.21f1 and KKS 2019.4.9f1. A new binding is counted by its declaring
type, member and signature. Existing bindings with behavior changes are
listed separately. This is a focused harness, not a total API inventory.

| Profile | New Unity entry points | Behavior exercised |
| --- | --- | --- |
| EC | None | Static Camera internal calls and Physics2D with a by-reference Ray |
| AI | Physics2D.LinecastAll_Internal_Injected with three references | No leading scene, original line from managed wrapper and depth filter |
| KKS | CameraRaycastHelper.RaycastTry_Injected and RaycastTry2D_Injected | Static helper in InputLegacyModule with an explicit camera argument |
| KKS | PhysicsSceneExtensions2D.GetPhysicsScene_Internal_Injected | Ordinary loaded scenes share the default world. The managed default getter uses initobj |

A Ray contains two Vector3 fields. The previous camera path attempted to
read six scalar fields, and the 2D path discarded Z. The harness places
two colliders on the same line of sight at different depths, farther one
first. It checks owner identity, mask exclusion, near cutoff, toggling the
trigger policy, distance from GetRayIntersection and a line query with a
depth interval selecting just one box. The 2017 intersection calls and the
terrain collider also use the corrected Ray reader. Terrain itself lacks
a heightfield regression in this batch. The harness constructs objects in
memory and calls the installed managed methods. It does not simulate a
hardware mouse, run title screens or compare with a Windows Unity player.

The .NET 8 harness runs unchanged IL on CoreCLR, standalone Rust CLR and
the embedded policy. Before the changes the two successive failures were
unsupported ReadAtLeast and TryGetBuffer. The added methods are
`Read(Span<byte>)`, `Write(ReadOnlySpan<byte>)`, `ReadExactly(Span<byte>)`,
`ReadAtLeast(Span<byte>, int, bool)` and
`MemoryStream.TryGetBuffer(out ArraySegment<byte>)`. The earlier byte-array
ReadExactly is excluded from the count.

Checks cover offset slices and sentinels, invalid minimum parameter names,
zero minimum, returning more than the minimum, short EOF with both policies,
partially filled destinations, positions, disposal, read-only output,
overlapping transfers over 64 KiB, visibility after Close, backing array
identity and clearing stale out data. The byte-span harness uses arrays
and sliced stackalloc storage with MemoryStream. CoreCLR and the standalone
Rust CLR also ran FileTransfers against separate new temporary files. Both
produced bytes 03 00 fd 11. The harness checked file length, offset reads,
partial reads at EOF, destination sentinels and the position after an
EndOfStreamException. Embedded disk access, arbitrary custom Stream
overrides and async overloads were outside this run.
The Mono variant only exercises the segment cases exposed by those BCLs.
It compiles separately against each installed mscorlib. Its external
reference is the local Mono host, not the original Unity Mono executable.

## Observations

On macOS, 128 Unity library tests passed in release, with 109 ignored by
default. The installed physics query and fixed-step tests passed on each
of the three players. KKS also checked default PhysicsScene2D identity,
nonempty status and rejection of a nonexistent physics handle. The three
Mono segment executables returned 0 on stock Mono and passed the embedded
Unity harness separately. The .NET 8 build returned 0 on CoreCLR 8 and in
both Rust CLR policies. The selected CLR array, buffer and file tests
passed three regular cases and three more per installed BCL.

The method matrix retained identical module name, MVID and token keys
against the local pre-change snapshots. For each build the denominator
is the loaded Unity internal-call MethodDefs, including unused modules.
A candidate matches the binder lookup only. It may still be an incomplete
handler or an overload with the same arity. The counts must not be added
across releases or treated as a game call trace.

| Profile | MethodDefs | Unbound before → after | Changed tokens |
| --- | ---: | ---: | --- |
| EC | 6,118 | 500 → 500 | Existing camera behavior fixed |
| AI | 6,449 | 442 → 441 | Physics2DModule 06000130 |
| KKS | 7,679 | 833 → 830 | Physics2DModule 0600008A, InputLegacyModule 0600005C and 0600005D |

The CLR does not have a corresponding full BCL count in this run. The
Mono players expose TryGetBuffer. The four span overloads were tested
against .NET 8, not counted as four extra native Unity entries.

The standard macOS release desktop build linked successfully in 4m 37s
with warnings. The local binary SHA-256 was
`4d3e302e1ade89c01bc24026afe6f7a8e01c3ed7d4058628900e8b4c690bcec5`.
The installed-data tests used the Unity library test runner. No full game
was launched for this API pass.

## Reproduction

```sh
set -e
qa=$(mktemp -d)
src=crates/crysirror-dotnet/tests/fixtures/StreamReadExactly.cs
dotnet new console --no-restore -n IO -f net8.0 -o "$qa/net"
cp "$src" "$qa/net/Program.cs"
dotnet build -c Release -p:NuGetAudit=false "$qa/net/IO.csproj"
export STREAM_READ_EXACTLY_DLL="$qa/net/bin/Release/net8.0/IO.dll"
dotnet "$STREAM_READ_EXACTLY_DLL" "$qa/disk.bin"
cargo test --offline --locked --release -p crysirror-dotnet --features managed-runtime --test stream_read_exactly -- --ignored
cargo test --offline --locked --release -p crysirror-clr --test array_buffer_profiles --test file_stream_mode --test buffer_memory
cargo test --config 'profile.release.package.crysirror-unity.codegen-units=16' --offline --locked --release -p crysirror-unity --features player --lib
for profile in Emotion-Creators/EmotionCreators AI-Syoujyo/AI-Syoujyo Koikatsu-Sunshine/KoikatsuSunshine; do
  export UNITY_MONO_DATA="$HOME/Downloads/game-illusion-${profile}_Data"
  export UNITY_QA_PROBES="$qa/$profile" UNITY_QA_STATE="$qa/state/$profile"
  mkdir -p "$UNITY_QA_PROBES" "$UNITY_QA_STATE"
  mcs -define:MONO_PROFILE -nostdlib -r:"$UNITY_MONO_DATA/Managed/mscorlib.dll" \
    -out:"$UNITY_QA_PROBES/StreamReadExactly.exe" "$src"
  mono "$UNITY_QA_PROBES/StreamReadExactly.exe"
  cargo test --config 'profile.release.package.crysirror-unity.codegen-units=16' --offline --locked --release -p crysirror-unity --features player --lib -- --ignored --test-threads=1 installed_physics_tests:: installed_stream_buffer_visibility
  CRYSIRROR_UNITY_ICALL_MATRIX="$UNITY_QA_PROBES/matrix.tsv" \
    cargo test --config 'profile.release.package.crysirror-unity.codegen-units=16' --offline --locked --release -p crysirror-unity --features player --lib -- --ignored installed_physics_raycast_and_overlap
  cargo test --offline --locked --release -p crysirror-clr --test array_buffer_profiles --test buffer_memory -- --ignored
done
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```
