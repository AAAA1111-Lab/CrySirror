# Unity 2018.2.21f1 DLL preparation and Odin serialization

## Scope

This check uses the local Mono profile, its Unity modules and Sirenix
libraries. The only application code executed is from synthetic harnesses.
No game entry point, save directory, rendering or user interaction is tested.

## Type identity

The slot callback reaches LoadDialog and Object.Instantiate. The reported
failure occurs during the source component's OnBeforeSerialize callback.
In the installed Sirenix.Serialization DLL,
GuessIfUnityWillSerializePrivate at IL_0056 calls
MemberInfoExtensions.IsDefined with FixedBufferAttribute as the type argument.
The generic method requires System.Attribute. The runtime previously had
the correct parent in reflection metadata but did not consult it when
checking this constraint.

The CLR now uses the selected core library's declared base when it lacks a
special-case hierarchy, with the assembly-qualified catalog as a fallback.
It still rejects a non-attribute even if its name ends in Attribute.
The same OdinProbe assembly produced the reported TypeLoad failure on the
old CLR at IL_0056. Mono and the updated game-configured CLR both returned
7. This checks public and NonSerialized fields, positive and negative
fixed-buffer metadata, BaseType, assignability and OdinWillSerialize.

The Unity harness calls GameObject.AddComponent and Object.Instantiate
on a synthetic subclass of the installed SerializedMonoBehaviour. It
observed one source OnBeforeSerialize and one destination OnAfterDeserialize.
The clone retained the ordinary field (123), reset the NonSerialized field
(456 to 0), and was a distinct instance. This passed both with eager LLVM
and with LLVM disabled. The actual game dialog prefab was not exercised.

## Build and behavior results

The offline, locked desktop release build linked successfully on arm64
macOS. The four CLR tests passed (two constraint tests, enum comparer
serialization and the compiler test). The four Unity tests passed (the
managed graphic registry after reparenting, OdinClone, packed array
independence and skinned prefab reference remapping). These are filtered
release suites. The CLR tests used `--config profile.release.lto=false`
and `--config profile.release.package.crysirror-clr.codegen-units=16`.
The Unity test build used 16 codegen units for the runtime, siglus-vm,
unity, asset, scene and wgpu packages. The desktop build used the workspace
release defaults. The pre-existing build warnings are still present.

## DLL coverage

On macOS arm64, an isolated loader admitted all 108 DLLs found directly
in the local AI-Syoujyo Managed directory. It executed zero guest calls.
The directory has 192,858 MethodDefs, 175,668 with bodies. This inventory
includes libraries that a player session might never request.

| Measurement | Result |
| --- | ---: |
| LLVM candidates submitted | 39 |
| Accepted machine-code functions on a cold cache | 37 |
| Rejected, left to the CLR | 2 |
| Cache hits in the second process | 37 |
| Assembly-CSharp candidates / bodies | 2 / 50,474 |
| Sirenix.Serialization candidates / bodies | 0 / 1,705 |

These numbers measure native lowering coverage. They say nothing about
per-frame hotness. Loading and scanning the DLLs took 206 ms cold, 199 ms
warm and 178 ms with LLVM off in single samples during a desktop build.
These exclude waiting for asynchronous compilation. The read-only loader
peaked around 220 MiB of physical footprint in each configuration.
This cannot estimate the game's memory or latency during a white fade.

The independent compiler test generates 160 supported methods plus checked
arithmetic and a generic call. It checks for compiler completion before any
guest invocation, checks each method against wrapping i32 arithmetic and
executes both fallback paths. A second process must reuse cached code.
Changing the assembly's constants must yield new code and changed results.
The scheduler can use IL near a quantum boundary. Even a compiled method
need not use native code on every call. The release test completed
the 160 installations in 137.7 ms cold and 17.9 ms warm, and took
138.1 ms with changed input. All 160 ran natively at least once, with
305 of 320 calls native in each enabled case. Each run used 81,920
bytes of executable mappings.

## Memory

Serialized byte arrays now go directly into packed CLR storage. Other
collections borrow serialized elements and evaluate defaults only as needed.
Packed prefab arrays are reference-free and can be copied with their shape
intact. Arrays with references still undergo remapping. Closed generic
methods reuse validated boundaries and decoded instructions by module and
token. Type arguments, local values, initialization and dispatch stay local
to each instantiation.

For a 1 MiB byte array the old serialized and CLR temporary element widths
were 32 and 80 bytes respectively on this Mac. A separate two-process
comparison isolated just the CLR clone step. Both copies matched the source
and could be mutated independently. The expanded clone reached 91,668,960
bytes of peak process footprint and the packed clone reached 7,700,888
bytes, using /usr/bin/time -l. This does not include the rest of a prefab
or any scene textures.

A separate stress harness closes the same deliberately long method
(1,024 integer updates) over 128 distinct reference types, checking
every return value. LLVM was disabled. The median peak process footprint
in bytes over three runs was as follows.

| Closed types | Before sharing | With sharing |
| ---: | ---: | ---: |
| 1 | 70,222,304 | 70,304,224 |
| 128 | 115,048,952 | 70,959,584 |

Both are release builds. The earlier binary used workspace defaults and
the new CLR test used 16 codegen units and no LTO. The one-type control
checks the baseline difference. This is an allocation stress test, not
a measure of actual game usage.

Set `CRYSIRROR_UNITY_TRANSITION_REPORT=1` to log phases taking at least
50 ms, changing the live object count by at least 4,096, or failing.
The object counts are not bytes. The restore and callback phases can nest
inside the frame phases, so their timings must not be summed. The separate
`CRYSIRROR_CLR_HEAP_REPORT` path still records a periodic heap census.
`CRYSIRROR_CLR_LLVM_REPORT=1` prints queue counts per DLL and final native
install, rejection, hit and invocation totals.

## Reproduction

Run from the repository root with Mono and Apple developer tools installed.

```sh
q="$(mktemp -d)"
export UNITY_MODULES_2018="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data/Managed"
m="$UNITY_MODULES_2018"
export ODIN_HARNESS="$q/OdinProbe.dll" UNITY_ODIN_HARNESS="$q/OdinClone.dll"
export CRYSIRROR_CLR_LLVM_CACHE="$q/cache" CRYSIRROR_CLR_LLVM_REPORT=1
mkdir "$q/ref"
for a in Sirenix.Utilities Sirenix.Serialization.Config Sirenix.Serialization \
    Sirenix.OdinInspector.Attributes UnityEngine UnityEngine.CoreModule
do
    ln -s "$m/$a.dll" "$q/ref/"
done
mcs -unsafe -target:exe -out:"$ODIN_HARNESS" -r:"$m/Sirenix.Serialization.dll" \
    -r:"$m/UnityEngine.CoreModule.dll" crates/crysirror-dotnet/tests/fixtures/OdinProbe.cs
MONO_PATH="$q/ref" mono "$ODIN_HARNESS"
mcs -target:library -out:"$UNITY_ODIN_HARNESS" -r:"$m/Sirenix.Serialization.dll" \
    -r:"$m/Sirenix.OdinInspector.Attributes.dll" -r:"$m/UnityEngine.CoreModule.dll" \
    -r:"$m/UnityEngine.dll" crates/crysirror-unity/tests/fixtures/OdinClone.cs
cargo test --offline --locked --release -p crysirror-clr --test attribute_constraints \
    --test enum_comparer_serialization --test llvm_dll -- --include-ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
    odin_instantiates skin_clone_tests --include-ignored --test-threads=1 --nocapture
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```

The [canvas regression](unity-slot-focus-2026-12-13.md) uses a separate
harness. Local raw logs and the standalone array/metadata measurement
sources are kept under `target/unity-validation/odin-dll-2018-20261213`.
