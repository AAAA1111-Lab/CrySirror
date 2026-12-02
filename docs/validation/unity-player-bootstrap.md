# Standalone Unity player bootstrap on macOS arm64

Validated on 2026-12-02 using the desktop release executable. The game
installations and synthetic player fixture remained outside the repository.
Each headless run used its own scratch state directory.

    cargo build --release --locked -p crysirror-desktop --bin crysirror
    ./target/release/crysirror play ~/Downloads/game-illusion-Room-Girl \
      --headless --no-audio --frames 3 --data-dir /tmp/crysirror-room-qa

## Mono execution

A locally generated Windows Unity-format fixture contains an ordered scene
list, two static initialization callbacks and one active component. Its C#
script checks the following sequence through the desktop entry point.

1. The BeforeSceneLoad callback initializes the phase.
2. The component constructor defaults Speed to 1. Awake sees the serialized
   value 7.5 and the product name from app.info.
3. OnEnable executes before the AfterSceneLoad callback.
4. Start runs once. Updates on the same instance observe frame numbers 1 and 2.
   The final desktop diagnostics report frame 3.

The fixture has no renderer. The headless run verifies script state and frame
scheduling. Installed CoreModule calls independently verified Application and
Time in Unity 2017.4, 2018.2 and 2019.4. SceneUtility recovered the original
ordered build paths for AI-Syoujyo (10), EmotionCreators (30) and
KoikatsuSunshine (17), including out-of-range and missing-name returns.
All game reads used the client asset capability. This run used local storage.

## Room Girl, Unity 2020.3.33f1, IL2CPP v27

The desktop player reads Assets/Illusion/Scene/Init.unity with four
GameObjects and five MonoBehaviours. The initialization manifest includes
28 entries. Eighteen bind to MethodDefs with file-backed executable RVAs.
The ten remaining declarations refer to three Sirenix assemblies absent from
the shipped metadata. In startup order the first retained callback is
Unity.Collections.xxHash3.Initialize, MethodDef 0x060000be, GameAssembly.dll
RVA 0x2792a50. The release player completed this callback. Its first call at RVA
0x2792a64 enters the v27 metadata resolver. The initializer references ten
usage slots covering four TypeInfo, two method definitions and four closed
generic methods. Tests found the original Hash64 and Hash128 targets
(0x060000bf and 0x060000c0) in the two corresponding static fields
(0x040001f8 and 0x040001f9). Repeated initialization preserved both bindings.
This executes the portable Burst managed fallback with native compilation
disabled. The initializer registers the hash functions. These assertions do
not exercise their hash bodies.

The next phase-2 callback, `$BurstDirectCallInitializer.Initialize` (token
0x060000ee, RVA 0x2790680), invoked five static constructors. Each passed its
two original method handles and its delegate type to `CompileILPPMethod`.
With compilation disabled, this path assigns `IntPtr.Zero` to each of the
five deferred-compilation fields. The release test distinguished a written
zero from an uninitialized field, checked the neighboring fields and repeated
the callback. Changing the final constructor's target in a test copy caused
the plan to be rejected before field publication.

A separate conditional-call regression substitutes a test caller in an
in-memory copy of the HDRP image. The first call skipped publication, the
second resolved the original TypeInfo and the third retained its identity.
The ordinary native call translator also recognizes the v27 metadata resolver
outside the Burst sequences. The desktop player completed HDRP's
`XRSystem.XRSystemInit`, including its six metadata references and
`GraphicsSettings.get_currentRenderPipeline` (CoreModule RVA 0x1a23d60).
The original Windows quality level 0 and the graphics default reference
`globalgamemanagers.assets` object 3878, named `RoomGirl HDRenderPipelineAsset`.
Its MonoScript at path ID 454 identifies its HDRP type. The desktop host had
zero XR displays. An installed-code regression registered two test displays,
checked disableLegacyRenderer, sRGB and texture layout on both, and checked
the list after removing a display. Redirecting one setter to a different
setter in a test copy rejected the initializer before publication.

The next retained callback is `Assembly-CSharp!RG.Setup.Initialize`
(MethodDef 0x06001e08). Its seven metadata usages include
`MessagePack.IFormatterResolver[]`. At RVA 0xd30a28 the translator resolves
the class of `RG.Setup`, reads its one-byte static field
`_registeredSerializer` (FieldDef 0x0400267d) at offset zero and links the
original class constructor. Its static storage belongs to the loaded domain.

Installed-code tests called the original `TriangleNet.Behavior.NoExact`
setter and getter and observed independent Boolean values in two domains.
The original `ADV.BackLog` class constructor initialized its two Int32
fields to 100 and 2, including when the second getter ran first. The
managed CLI also invoked Unity CoreModule's
`UnityEngine.Rendering.OnDemandRendering.get_renderFrameInterval` and
returned the constructor's original value of 1.

Two direct calls in the original installation ran the complete static
constructors of `MessagePack.Resolvers.GeneratedResolver` (Assembly-CSharp)
and `MessagePack.Resolvers.StaticCompositeResolver` (MessagePack). The
first published its concrete object into its interface-typed static field.
The second assigned its `formatters` and `resolvers` fields to zero-length
arrays of `IMessagePackFormatter` and `IFormatterResolver` respectively,
then published the instance. Calling the constructor explicitly a second
time replaced the object and preserved each closed array's identity. A
separate in-memory fixture shortened this constructor to isolate allocation,
default field values and same-thread initialization reentry. No files in
the installation were changed.

The final unmodified desktop run completed XR startup and stopped while
translating `RG.Setup.Initialize` at RVA 0xd30aaa (method offset 0xea).
The original caller supplies the class of `IFormatterResolver[]` and
length 2 to the generated allocator thunk at RVA 0x384520. The frontend
does not yet link this general array allocation. `RG.Setup.Initialize`
therefore did not execute and the retail player did not produce a frame.

The local release managed CLI and the installed-data domain test resolved
`System.Array.CombineHashCodes` from mscorlib (MethodDef 0x0600039c, RVA
0x1863790) and translated its multiply, XOR and return to CIL. Inputs (7, 11)
and (-1, 0) produced 236 and -33. A third invocation tested 32-bit overflow.
The test checked that all three calls shared one compiled method.
`Unity.Collections.CollectionHelper.AssumePositive(41)` returned 41 and added
one entry to that same domain. The two scalar calls and the
initializer each have one cached entry. No retail frame was rendered.

## Independent IL2CPP loader

The desktop adapter and managed-method CLI both use the owned Rust
`crysirror_il2cpp::LoadedModule` API. The release tests use local originals:

```sh
export ROOM_GIRL_ROOT="$HOME/Downloads/game-illusion-Room-Girl"
export ROOM_GIRL_DATA="$ROOM_GIRL_ROOT/RoomGirl_Data"
export AMANATSU_ROOT="$HOME/Downloads/game-甘夏ろけーしょん"
cargo test --release --locked --offline -p crysirror-il2cpp --features runtime --lib -- --include-ignored
```

The i386 regression loads a generated Windows PE32 image with v27 metadata
through the same owned module API. A cdecl wrapper pushes two arguments,
invokes a second MethodDef by `E8`, cleans up the stack and adds seven to the
result. Tests check reversed inputs, signed overflow and two separately cached
methods. Additional instruction fixtures execute a fifth stack argument on
i386 and AMD64, signed and unsigned comparisons, and narrow boolean arguments.
A generated standalone player fixture then ran through the desktop
`crysirror play` entry point. Its startup callback in PE32 called a second
translated MethodDef. At frame 3 the player reported one startup callback,
two compiled native methods and zero scene scripts. The available installed
IL2CPP game images used for these runs are AMD64.

An additional PE32 regression uses equal MethodDef tokens in two different
assemblies and confirms that the call reaches the callee in the other image.
Giving two callees the same native address makes the call ambiguous and the
loader rejects it.

The release IL2CPP suite passed all 58 tests with the installed-data
tests enabled. Both installed Burst initializers also returned successfully
when invoked individually through the managed-method CLI.

AmanatsuLocation's Unity 6000.0.65f1 v31 metadata and native image resolve
the hash method as token 0x06000d03, RVA 0x22e1760. Its own Assembly-CSharp
accessory visibility method resolves as token 0x06001d6a, RVA 0x8c0a70.
Inputs (1, 4), (12, 8) and (0, -1) produced 5, 12 and -1. These are
method executions through the generic loader. The Amanatsu-specific game
adapter has a separate startup path. Samabake Scramble's metadata lacks
the standard IL2CPP header and has no verified execution here.

## Installed Mono player runs

Each row is the first error from the same final release executable, before
completion of the first frame.

| Installed player | Initialization callback | First unavailable operation |
| --- | --- | --- |
| AI-Syoujyo, 2018.2.21f1 | Sirenix.Utilities.UnityVersion.EnsureLoaded | System.String.Split |
| EmotionCreators, 2017.4.24f1 | Sirenix.Serialization.UnitySerializationInitializer.InitializeRuntime | System.String.Equals |
| KoikatsuSunshine, 2019.4.9f1 | AssetBundleManager.InitializeBeforeSceneLoad | System.String.IsNullOrEmpty |

AI-Syoujyo and StudioNEOV2 share an installation. The AI-Syoujyo run selected
AI-Syoujyo.exe explicitly. No retail title screen was reached.
