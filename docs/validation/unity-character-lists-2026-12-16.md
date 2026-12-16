# Unity character lists, 2026-12-16

## What the original players do

Emotion Creators (2017.4.24f1) ships 65 female, 14 male and one special
character PNG in DefaultData/chara on the tested installation. Assembly-CSharp
scans default and user resources separately. CustomFileInfo.LoadThumb and
LoadCharaFileSystem.CharaFileInfo.LoadThumb allocate a managed Thread for
a thumbnail and keep a reference to it. The original player directory
had only setup.xml in UserData. No copying of defaults to UserData is needed.

AI Shoujo (2018.2.21f1) accepts the default world name. In the title_load
scene, TitleLoadScene (path ID 1166) points to GameLoadCharaWindow instances
1054 (lcwFemale) and 1197 (lcwPlayer). Both serialize _useMyData=true.
_useDownload is false on 1054 and true on 1197. InitCharaList passes both
flags to CreateCharaFileInfoList. GameCharaFileInfoAssist.AddList calls
LoadCharaFile at IL_0356 **before** the owner check at IL_038f and the
download-category check at IL_03cb. The installed card headers have the
AIS_Chara marker and version 1.0.0. One of 10,469 female and one of 591
male cards have the built-in owner marker. The controller can scan the
catalog once in ReCreateList and again in Start on activation.

## Runtime changes

- Unity allows 4,096 retained managed Thread objects while independently
  limiting running guest Thread.Start workers to 32. The separate CLR policy
  defaults to unset for other hosts. The limit is checked before publishing
  a started thread. Pool and host threads retain their own admission policy.
- MessagePack reads packed byte arrays without expanding them to a Value
  per byte. Each deserialization roots its own children (including managed
  references inside structs) through nested callbacks. References are
  released on success and exceptions, without clearing the outer frame.
- Typed dictionary calls round CLI floating-point stack values to the
  declared key and value widths. Non-generic IDictionary still checks
  the boxed type. EC uses this operation in FBSBase.CalculateBlendShape
  at IL_0237.
- Normalize Transform rotations before composing hierarchy matrices. Reject
  non-finite assignments with diagnostics at the Transform boundary.
  Physics and skin validation stay enabled.

## Reproduction

From the project root, with mcs and Mono available:

```sh
out=$(mktemp -d)
t=crates/crysirror-dotnet/clr/tests/harness
export THREAD_ADMISSION_DLL="$out/ThreadAdmission.dll"
export DICTIONARY_FLOAT_DLL="$out/DictionaryFloat.exe"
export CRYSIRROR_MSGPACK_BORROW_FIXTURE="$out/MsgpackBorrowFixture.dll"
mcs -target:library -out:"$THREAD_ADMISSION_DLL" "$t/ThreadAdmission.cs"
mcs -out:"$DICTIONARY_FLOAT_DLL" "$t/DictionaryFloat.cs"
mono "$DICTIONARY_FLOAT_DLL"
mcs -target:library -out:"$CRYSIRROR_MSGPACK_BORROW_FIXTURE" crates/crysirror-unity/tests/fixtures/MsgpackBorrowFixture.cs
cargo test --release --locked -p crysirror-clr --test thread_admission --test dictionary_float -- --include-ignored
cargo test --release --locked -p crysirror-unity --features player --lib -- native::bind::msgpack transform_rotation_zero_and_scaled_inputs player_paths::tests --include-ignored
cargo build --release --locked -p crysirror-desktop --bin crysirror
```

Create mouse input tracks. Each row gives hover, press and release frames
followed by the pixel position. EC uses 1280×720 and AI uses 1920×1080.

```sh
python3 - "$out" <<'PY'
import json, pathlib, sys
out = pathlib.Path(sys.argv[1])
def write_track(name, rows):
    events = []
    for hover, press, release, x, y in rows:
        for f in (hover, press, release):
            keys = ["mouse_left"] if f == press else []
            events.append(dict(frame=f, pointer=[x,y], down=keys, pressed=keys))
    (out/(name+".json")).write_text(json.dumps(events))
write_track("ec", [
    (1102,1105,1108,233,548), (1347,1350,1353,160,550),
    (1517,1520,1523,312,24), (1543,1546,1549,414,195),
    (1567,1570,1573,388,688)])
write_track("ai", [
    (1102,1105,1106,960,540), (1267,1270,1271,1590,755),
    (1418,1430,1435,1710,758), (1598,1610,1615,960,458),
    (1760,1770,1773,819,495), (1812,1825,1828,1130,505),
    (1862,1870,1873,800,385), (1895,1910,1913,1122,957)])
PY
export CRYSIRROR_UNITY_TRANSITION_REPORT=1
run_player() {
    mkdir -p "$out/$1-qa"
    CRYSIRROR_UNITY_DRAW_REPORT="$out/$1.draw" CRYSIRROR_HEADLESS_CAPTURE_AT="$4" \
        target/release/crysirror play "$2" --headless --no-audio \
        --data-dir "$out/$1-qa" --input-track "$out/$1.json" --frames "$3" \
        --capture "$out/$1.png" >"$out/$1.run" 2>"$out/$1.log"
}
run_player ec "$HOME/Downloads/game-illusion-Emotion-Creators/EmotionCreators.exe" 1600 1540,1560,1585
run_player ai "$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo.exe" 1970 1800,1860,1908,1940
```

## Results

The two targeted CLR tests and nine Unity tests passed in release mode
including the externally compiled C# harnesses. The thread harness retains 80
joined workers under a one-running-worker quota and retries a denied start.
The numeric harness also ran under Mono and rejects boxed double assignment
to an IDictionary storing Single. The MessagePack test forces collection in
nested managed calls, checks malformed data and throwing callbacks, and
verifies the outer frame's sentinel survives.

Apple M4 Max, Metal, headless, muted, separate QA state. No original save
writes or changes to installation folders. The linked player and tests
used release builds with per-package codegen overrides. Other local work
was present during these builds. Timings include concurrent compilation.

- EC previously stopped on frame 1426 with guest Thread object 33 exceeding
  the 32-object policy. After splitting the quotas it got past that point
  and stopped on frame 1427 with an invalid physics pose. Skin validation
  also rejected the same bone in multiple renderers. After the rotation
  and dictionary changes, a fresh run through frame 1455 produced a
  CustomScene editor frame without either exception. This check does
  not prove which transform writer initially produced the invalid pose.
- AI diagnostic subset (16 male and 16 female cards, unchanged code and
  bundles) reached the female selector, enabled confirmation after a click,
  and drew nine thumbnail entries in the player selector by frame 1970.
  The two heavy lifecycle frames took 1.050 s and 1.495 s respectively.
- The installed-file overlay now indexes case-folded names while preserving
  spelling, shadowing and final sort order. In an isolated optimized Rust
  comparison with 10,469 synthetic filenames and one case collision, the
  original merge took 53.44 ms and the indexed merge 0.60 ms with identical
  output. This comparison excludes file I/O and managed deserialization.
  The player timings above were measured before the directory change.

- AI original installation, release player with scoped roots, packed byte
  input and separate thread quotas. No input text was sent. Frame 1800 showed
  the default name, frame 1860 showed one card, frame 1908 showed a highlighted
  selection and enabled confirmation, and frame 1970 showed nine separate
  player thumbnails in a 3×3 grid. Lifecycle frame 1829 took 254,953 ms
  (111,020 ms in EventSystem.Update and 143,877 ms in GameLoadCharaWindow.Start).
  Frame 1914 took 258,241 ms (128,456 ms and 129,670 ms respectively).
  The run finished in 580.67 s with a peak physical footprint of 6,107,222,624
  bytes from /usr/bin/time -l. The two list rebuilds still block game input.
  This replay predates the dictionary, rotation and directory changes. No
  subsequent player selection, world entry, hardware audio or window test.
- EC in the second desktop build reached the System tab at (312,24) on
  frame 1520. The 1570 capture and draw list show 20 imgThumb entries in
  the character file panel. A click at 1470 was too early during the fade.
- EC second build with the full input track above reached frame 1600.
  Selecting column three in row one changed the selected name in the file
  panel and enabled Load. After Load, the current name at the bottom changed
  from 古橋 みゆき to 苗木野 佳奈. No dictionary, invalid pose or thread
  errors recurred. The room appeared without the expected character preview.
  The default renderer reported 31 program draws and no program errors at
  frame 1600. Graphics.Blit still reported source copies for the create_body
  and create_head shader passes. That log alone does not establish the cause
  of the missing preview.
- Repeating the EC track with CRYSIRROR_UNITY_PROGRAMS=0 reached frame
  1600 with zero program draws. The same room without a character was
  visible on frame 1510 and the same name changed after loading. Disabling
  program draws does not restore the preview. The default remains unchanged.

The final release build including the indexed directory merge repeated the
EC track from fresh QA state in 91.26 s. It finished frame 1600 with 20
thumbnail draws, the updated name, 31 program draws, no program errors,
window_created=false and audio_emitted=false. The preview was still absent.
The AI full-library timings above are from the earlier build.

## Where the long waits occur

AI's heavy callbacks took 513.194 seconds in total across two lifecycle
frames. The small-library control reached the same menus. The loader reads
the managed card contents before deciding which entries to display, so
showing one eligible card does not mean it read just one. Indexing filenames
does not remove that work. An earlier independent, instrumented CPU sample
of the same installation attributed approximately 73% of managed MessagePack
reconstruction time to ChaFileCoordinate.LoadBytes. In its separate warm
constructor samples, the constructors accounted for 75% of accessory and
73% of clothes reconstruction time, including the original nested MemberInit
calls. These are sample proportions within reconstruction, not proportions
of the 513 seconds. No constructor or eligibility check was bypassed.

## Character catalog performance follow-up

The desktop macOS Unity program renderer now attempts full-size BC1, BC3
and BC7 uploads by default. It retains the authored mip chain and original
resolution. Mutable, aliased, sparse, unsupported and incomplete images keep
the existing pixel path. Device sampling capability and orientation still
gate native upload. Set CRYSIRROR_UNITY_FULL_AUTHORED_BC=0 to compare with
the previous default. The separate low-memory profile remains opt-in.
Other desktop platforms keep their previous default.

BinaryReader passes an owned byte buffer to packed arrays. It caps each
intrinsic stream request at 1 MiB, accumulating short reads through EOF.
Guest streams still receive a managed buffer through virtual Read. The CLR
caches up to 256 validated zero-field layouts per domain, restricted to
non-generic direct System.Object subclasses with small reference-free
defaults and no finalizer. Cached allocation still checks admission and
clones nested value storage before the original constructor runs. Context
retirement clears the cache. MessagePack reads primitive scalars directly
by CLI element type.

### Reproducing the focused checks

On this Mac the desktop build used Xcode libclang for bindgen. Use the
same tracks and capture frames above with separate clean data directories.
Wrap the player command with /usr/bin/time -l for the process footprint.
The per-frame lifecycle times are in the transition report. The optional
draw report and captures are enabled for both players.

```sh
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
export CATALOG_ALLOCATIONS_DLL="$out/CatalogAllocations.exe"
mcs -out:"$CATALOG_ALLOCATIONS_DLL" "$t/CatalogAllocations.cs"
mono "$CATALOG_ALLOCATIONS_DLL"
cargo test --locked --offline --release -p crysirror-clr --test catalog_allocations -- --include-ignored
cargo test --locked --offline --release -p crysirror-scene --lib -- program::native_bc program::program_bc
cargo build --locked --offline --release -p crysirror-desktop --bin crysirror \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-clr.codegen-units=16' \
  --config 'profile.release.package.crysirror-desktop.codegen-units=16'
```

The new C# harness passed under Mono. All three Rust integration tests
linked to the release CLR passed. The two behavior checks ran in standalone
and game-host configurations with normal and stress collection. The third
check warmed an instance layout, lowered the host's object limit, verified
the next allocation failed without consuming a slot and retried successfully
after restoring the policy. Checks include byte identity across the
1 MiB boundary, zero count, short reads, EOF, exceptions, independent fields
and arrays, constructor effects and three distinct finalizer registrations.

A separate local CPU comparison ran 1,800 repetitions of the installed
accessory and clothes constructors with the same field and alias checks.
Both versions executed 77,153,408 managed instructions with 40,068 objects
live on return. Across runs in old/new/new/old order the process retired
89.18, 75.55, 75.87 and 89.48 billion machine instructions respectively.
These are isolated measurements, including harness startup, not frame times.

Three scene BC transport tests and nine Unity tests passed. The MessagePack
subset was rerun with the new harness checking bool, int, uint, long, float
and double against hand-authored wire bytes. That subset is included in the
nine, not counted twice.

### Installed catalog comparison

Apple M4 Max, Metal. Independent QA directories, identical original
installation, input events, output dimensions, report flags and captures.
Each AI run ended on frame 1970, headless and muted. Neither entered the
world. The original controller loaded the initial card, accepted the click
and confirmation, then exposed a 3×3 player picker. Both runs recorded
347 program draws and zero program errors on the last frame.

| AI, 11,060 character files | Before | After |
| --- | ---: | ---: |
| Frame 1829 lifecycle | 225.729 s | 210.094 s |
| Frame 1914 lifecycle | 346.872 s | 192.751 s |
| Process wall time | 634.61 s | 465.53 s |
| Process user CPU time | 565.75 s | 461.64 s |
| Process machine instructions | 8,479,472,673,863 | 7,186,985,371,592 |
| Peak physical footprint | 6,053,040,808 B | 4,881,027,560 B |
| Live CLR objects at end of second lifecycle | 1,011,813 | 1,011,813 |

The process footprint fell by 1.09 GiB (19.4%) on this pair, counting
unified memory once. The 26.6% wall-time reduction is an observation with
different concurrent build loads, especially during the second control
scan. The machine instruction count decreased by 15.2%. This is one
comparison, not a steady-state FPS estimate. An earlier run of the same
track before the last directory change took 580.67 s. Both callbacks are
still synchronous. On the new build EventSystem.Update and the picker
Start callback took 92.429 and 117.614 seconds for the first selector,
98.452 and 94.188 seconds for the second.

At frames 1800, 1860, 1908, 1940 and 1970 the full-image mean absolute RGB
difference ranged from 0.77 to 1.17 per 8-bit channel. Some individual
channels differed by as much as 224. Authored BC sampling and mip levels
can change cutout edges and background detail. These images verify the
same UI states, not pixel identity or visual parity with the original player.

### EC regression

Both new 1,600-frame runs drew 20 thumbnail entries and the same selected
and loaded names. All four RGB captures at 1510, 1560, 1585 and 1600 matched
the earlier final build exactly. Both runs ended with 31 program draws and
zero program errors. The missing 3D preview remains. The earlier 91.26 s,
5,431,333,400 B run compares with 109.41 s, 5,421,388,288 B and 100.58 s,
5,342,728,824 B. Machine instructions changed from 1.383 to 1.365 trillion.
Both new runs took longer. Another player and compiler were active during
the measurements, so a controlled performance regression remains possible.
No EC speedup or material peak memory reduction was established.

## Menu particles and synchronous catalog load

### Implementation and reference evidence

The 2018.2.21f1 title's GameObject 60 has ParticleSystem 113, renderer 114,
CanvasRenderer 149 and managed components 283 and 284. SpriteToParticles
samples a menu image. UIParticleRenderer disables the world renderer,
simulates and queries particles, and builds the Canvas mesh in managed code.
The inactive renderer previously prevented the regular world extraction path
from publishing a system. The script-visible simulation now reuses shared
VFX spawning, motion and lifetime modules for explicit EmitParams without
requiring a world draw. GetParticles preserves birth size and color while
the current-value queries read the simulated attributes. The Canvas pass
uses additive blending for UI/Particles/Additive.

The original sharedassets3 material 7 references texture 55 (NoiseAndGrain)
on _MainTex. There is no extra outline drawn by the adapter. In the pointer
replay, the green strip and different arrangements of translucent, textured
squares appeared first on Game Start, then on Character Creation, then on
Game Start. The earlier frame at the same camera only had the green strip.
The new draw report includes both Image - StP and Particles - StP. This
is evidence for moving squares, not exact agreement on color, timing,
outline shape or size with a recording of the original application.
Active 3D renderer overrides, arbitrary module combinations, SetParticles
animation and the full particle shader language remain outside this check.

Separately, the title level's EnviroSky 236 serializes cloudsMode=2,
EnviroCloudsMode.Volume in this build. The inspected camera binds the
stars and galaxy, with no _CloudMap. EnviroSkyRendering.OnRenderImage
uses separate volumetric render textures, previous-frame reprojection
and a final composite. The camera callbacks and the two sky passes do
not execute this chain. A flat texture or a different clear color would
not reproduce the reference. The sky still lacks the volume layer.

The CLR changes pool newobj arguments, move an owned setter argument into
the field, and avoid redundant initialization lookups only for ready types
or beforefieldinit methods whose module has already initialized. Static
field access retains its own initialization checks. Unity numeric layouts
share resolved component types, avoid cloning unmodified structures on
read and reuse default field slots. The MessagePack path uses a stack
array for the two- to four-component Unity values. Neither decoder nor
VM skips constructor bodies, callbacks, files or directory entries.

### Reproduction

Use the AI track and run_player function above with a fresh QA output
directory. Enable rendering on each timed tick. The timing includes CPU
tick and command submission, excludes display presentation and is not a
window FPS measurement. The first timed frame includes graphics setup.

```sh
export CRYSIRROR_OFFSCREEN_TIMING_RANGE=1040:1969
run_player ai "$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo.exe" 1970 1340,1400,1800,1860,1908,1940
unset CRYSIRROR_OFFSCREEN_TIMING_RANGE
python3 - "$out" <<'PY'
from pathlib import Path
import sys, json
out = Path(sys.argv[1])
events = json.loads((out / 'ai.json').read_text())[:3]
for frame in range(1210, 1431):
    y = 806 if 1320 <= frame < 1400 else 756
    events.append(dict(frame=frame, pointer=[1590,y], down=[], pressed=[]))
(out / 'hover.json').write_text(json.dumps(events))
PY
run_player hover "$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo.exe" 1430 1276,1297,1340,1360,1390,1410,1420
```

The local macOS runs used /usr/bin/time -l on the player process,
vmmap -summary on that same PID and the offscreen timing JSON. The
physical footprint includes shared GPU memory accounted to the process.
Do not add RSS or graphics categories to that footprint.

### Behavior and checks

The two 1,430-frame hover runs each recorded 347 program draws, zero
program errors, no window and no audio. RGB changes were confined to
the selection strip and its particle fringe. The half-open pixel bounds
of changed samples at frame 1297 were (1721,746)–(1915,782), at 1360
(1491,779)–(1920,845) and at the end (1489,724)–(1905,786).

Mono returned 0 for the updated CatalogAllocations harness. The release
CLR harness passed four tests, including the new constructor order, lazy
initializer and struct setter check with standalone and game policies,
with and without GC stress. A separate original managed constructor
workload ran 1,800 batches both ways, each returning 77,153,408 guest
instructions and 40,068 live objects. On A/B/B/A the machine instruction
counts were 75.47/68.64/68.14/75.80 billion. Elapsed times were
5.47/5.58/5.32/5.27 s during a build. This establishes reduced instruction
work and does not establish a wall-time gain.

### Thread and memory sample

Apple sample on the muted, offscreen process during the first scan
(599 stack samples per thread, 17 threads) found all four crysirror-cpu
and both crysirror-assets workers in semaphore_wait_trap for 599/599
samples each. The LLVM worker was also waiting. Only the main thread
had the Unity adapter's MessagePack frames. Of its 599 stacks, 229
included that adapter and 192 of those reentered managed execution.
98 stacks included the CLR dictionary dispatch and 60 included FileStream
dispatch. These are inclusive per-stack counts with nested occurrences
collapsed, not additive time shares. An earlier scan independently showed
1,132/2,528 main stacks in MessagePack including 943 with CLR reentry.
This is one synchronous workload. It says nothing about physical core
affinity, total game engine parallelism or the original Wine process.

The controller calls InitCharaList at ReCreateList IL_0002 and also at
Start IL_000e when IsStartUp is false. Both routes are still executed.
There is no simple worker-count change that schedules those calls in
parallel. Managed object identity, static state and callback order would
need protection before any cross-record parallelism. I/O prefetch alone
would leave the synchronous managed work in place.

The recorded vmmap physical footprints were 4.2 GiB at title, 3.3 and
3.2 GiB in the first pair of scans, then 3.4 and 3.6 GiB in the second.
The 17.8 GiB windowed-process peak reported in
[the earlier snapshot](unity-llvm-regions-render-2026-12-13.md)
was not reproduced in these offscreen samples. No window or audio device
was used and no conclusion about a window-only leak follows.

The 1,970-frame release run on Apple M4 Max with 1920×1080 output took
542.37 s, peak footprint 4,931,080,128 bytes (4.59 GiB), 347 program draws
and no program errors. There was concurrent compilation, especially during
the second selector. This replay rendered ticks 1040–1969 individually.
The earlier 465.53 s run had sparse captures. They are not controlled
speed comparisons.

| Segment | Median tick and submit | P95 | Worst |
|---|---:|---:|---:|
| Title, ticks 1250–1429 | 39.55 ms | 42.36 ms | 43.99 ms |
| Before default name confirmation, 1660–1823 | 31.74 ms | 33.65 ms | 91.02 ms |
| First selector after the scan, 1830–1908 | 35.53 ms | 42.67 ms | 245.15 ms |
| Second selector after the scan, 1915–1969 | 31.98 ms | 33.13 ms | 34.49 ms |

The slowest two ticks were 1828 and 1913 (Unity frames 1829 and 1914).
Lifecycle alone took 209.225 s (99.707 + 109.466 s in the two callbacks)
and 259.287 s (127.815 + 131.331 s). This is still a severe stall. No
user-visible reduction of the two waits was established. RGB captures
1800, 1860, 1908 and 1970 matched the previous optimized run exactly.
At 1940 differences were confined to (1274,651)–(1291,663). The final
selector was reached without typing a name. No gameplay after this
selection was tested.

A subsequent lifetime change removes a destroyed component's script
simulation, published state, mirror, explicit particles, module property
roots and playback counters. Twelve focused release Unity tests passed,
including expiration, motion, readback and idempotent cleanup of one of
two systems. The desktop release build passed with warnings. The long
timing run above preceded that last lifetime change.
The final binary repeated the 1,430-frame hover replay with all eight PNGs byte-identical to the first particle-enabled build.

### Installed catalog prefetch and camera volumes

Unity's file service now speculates only within a listed asset directory
after observing adjacent reads. Each client lazily owns two workers, at
most four pending files (1 MiB each), and a single active directory index
(up to 32,768 names and 4 MiB of path text before indexing). It re-resolves
the save overlay at open. A late, failed or mispredicted job leaves the
ordinary stream path available. A worker can prepare MessagePack trees
from indexed blocks within a 64 KiB input budget per file. The caller must
match the entire byte range to consume a tree. No CLR references, script
constructors, callbacks or save writes move to worker threads. These
limits apply to the speculative pipeline, not the total game heap.

The camera adapter recognizes the active EnviroSkyRendering component
and asks the installed code to populate its cloud material. It translates
the Enviro/RaymarchClouds pass and submits the weather field, curl map
and three noise volumes as shader inputs. The shared program interface
carries RGBA8 3D mip chains, including independent shrinking z extents.
Unity can supply published volumes and serialized RGBA32/ARGB32 volumes.
Depth is the far background in this implementation. Full-resolution
background composition omits the source image effect's temporal
reprojection, geometry-depth interaction and subsequent atmospheric fog.
This is not a general OnRenderImage implementation.

Reproduce on the same installation after building the release player and
creating the input track from the first section above. Use an empty QA
directory per run. The two diagnostic switches
`CRYSIRROR_UNITY_VOLUME_CLOUDS=0` and
`CRYSIRROR_UNITY_CATALOG_PREFETCH=0` disable the respective paths.

```sh
export CRYSIRROR_UNITY_PREFETCH_REPORT=1 CRYSIRROR_UNITY_TRANSITION_REPORT=1
export CRYSIRROR_OFFSCREEN_TIMING_RANGE=1040:1969
export CRYSIRROR_HEADLESS_CAPTURE_AT=1340,1400,1800,1860,1908,1940
export CRYSIRROR_UNITY_DRAW_REPORT="$out/draw"
mkdir -p "$out/catalog-qa"
/usr/bin/time -l target/release/crysirror play "$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo.exe" \
  --headless --no-audio --data-dir "$out/catalog-qa" --frames 1970 \
  --capture "$out/screen.png" --input-track "$out/ai.json" >"$out/run.json" 2>"$out/play.log"
cargo test --release --locked -p crysirror-scene --lib -- program::volume
cargo test --release --locked -p crysirror-wgpu --test program_volume -- --ignored --nocapture
UNITY_DATA="$HOME/Downloads/game-illusion-Emotion-Creators/EmotionCreators_Data" \
  cargo test --release --locked -p crysirror-unity --lib --features player -- \
  native::bind::msgpack native::bind::particles particles::tests player_paths:: --include-ignored
```

The original 1024×1024 weather RenderTexture has m_MipMap disabled and
m_GenerateMips enabled. The latter does not create a mip chain when
useMipMap is false. A four-second sample during a prior implementation's
title animation found 265 of 2,245 main stacks in LZ4 and 164 in mip
construction. For single-level render targets the program transport now
uses checked raw RGBA8 with a base-only policy. Other inputs retain the
existing compressed or authored chain path. Desktop camera volumes have a
separate 16 MiB admission window in addition to the scene's 24 MiB.
As on the existing scene path, a first oversized upload can make progress.
These are staging admission rules, not caps on total process memory.

During development a shared budget admitted only 225 draws when the weather
pass ran first. Deferring the entire sky instead gave 345 draws, no sky
passes and a green clear. Neither result counts as validation. A separate
release regression exercises simultaneous recurring weather and a large
mip chain. The installed sky camera and weather tests use original
assemblies. The synthetic GPU test reads exact front and rear slice colors
and the independent second mip on Metal.

```sh
export UNITY_AI_DATA="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data"
export UNITY_QA_STATE="$out/skyqa" CAMERA_PASS_HARNESS="$out/UnityEngine.CoreModule.dll"
mkdir -p "$UNITY_QA_STATE"
mcs -target:library -out:"$CAMERA_PASS_HARNESS" crates/crysirror-unity/tests/fixtures/CameraPass.cs
cargo test --release --locked -p crysirror-unity --lib --features player -- \
  recurring_weather_upload_does_not_starve_a_large_mip_chain \
  native::render::static_world::programs::sky:: native::bind::graphics::weather:: \
  native::bind::material::volume:: native::render::skybox::geometry:: \
  installed_ai_sky_camera_resolves_both_original_passes_and_cube_bindings \
  installed_ai_shader_find_resolves_the_original_weather_program --include-ignored --test-threads=1
cargo test --release --locked -p crysirror-scene --lib -- dynamic_base_texture program_rgba_transport
```

### Measurements and scope

The desktop release build succeeded with warnings. The targeted runs
covered 23 Unity file/serialization/particle tests, seven sky and admission
tests, eight weather, camera and volume tests, three scene transport tests,
and one offscreen Metal volume test (42 distinct tests). The Unity group
and GPU volume test ran before the last single-level texture transport
change. The three scene tests, desktop link and final player replay ran
after it. Two previously failing installed-data checks also failed on the
earlier binary. Their assertions now verify the read-only seed, isolated
overrides and original bytes rather than expecting the seed to be invisible.

Apple M4 Max, Metal, 1920×1080, muted and headless. With clouds on, two
1,430-frame replays using the track above and captures at 1180, 1210,
1250, 1340 and 1400 gave identical decoded pixels at all five frames.
Tick and submit median / P95 for ticks 1250–1429 changed from 53.66 /
56.51 ms to 47.45 / 49.59 ms with base-only transport. Both had three
sky passes, 348 program draws and zero reported program errors. A prior
clear-sky baseline was faster (39.55 / 42.36 ms). These are observations
from separate runs under different load.

| 1,970 ticks | First selector lifecycle | Second selector lifecycle | Wall | Peak physical footprint |
|---|---:|---:|---:|---:|
| Earlier clear sky | 209.225 s | 259.287 s | 542.37 s | 4,931,080,128 B |
| Volumes, concurrent compilation | 250.255 s | 239.216 s | 580.76 s | 4,912,009,584 B |
| Final single-level transport | 226.607 s | 210.490 s | 531.45 s | 7,734,253,688 B |

Another player process was active during the final replay. It was left
alone. Final title median / P95 was 54.88 / 64.99 ms, with 54,716
prefetched opens from 54,767 submissions and 353,794 consumed documents
over the full replay. These counts include repeated scans. The last
draw report contains nine imgThumb entries. The default name and selection
reached the second picker. No claim of consistent load acceleration,
memory reduction, gameplay past the second picker, windowed performance,
or matching the entire original post-process chain follows from this test.

In a 5 s sample during the second picker, 15/2767 main stacks contained
collection functions, 438 contained allocator symbols, 1147 contained
MessagePack, 924 reentered managed execution under MessagePack, 525
contained dictionary dispatch, 197 contained Value cloning and 26
contained file stream dispatch. Categories overlap. Sampling cannot
exclude GC pauses outside this interval. In a separate run, both worker
threads had indexed document parsing in their samples.

### Baseline before scalar LLVM and particle changes

See the [follow-up validation](unity-clr-methods-2026-12-16.md) for the
subsequent method compiler, initialization and renderer changes.

With CRYSIRROR_CLR_LLVM_REPORT=1 on the same muted player at two frames,
the 85 module reports covered 190,759 methods. 39 whole methods were
queued, 2,545 methods had candidate regions, and 188,175 had neither.
Assembly-CSharp had 51,263 methods with 2 whole candidates and 433 mixed
candidates. The overall report had 37 cache hits, two rejections, zero
whole-method calls and 158 region calls in those two frames. This
diagnostic is not a count of dynamic calls in the selector, nor does
eligibility measure how many methods have native service implementations.
The CLR handles calls, field access, branches and exceptions around
compiled arithmetic regions. Renderer.isVisible used serialized
state. Three KriptoFX/ME/Particle systems reported a material fallback,
and the distortion pass was unavailable during loading. The retained
scene at the end of this run did include two of those material programs
and the distortion pass. A clean submitted-program error list does not
count omitted or approximated passes.
