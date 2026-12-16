# Unity 2018.2.21f1 Mono expression compilation and texture transfers

## Behavior under test

A DLL is an admission and metadata boundary. On Apple Silicon macOS the
game CLR submits eligible entire scalar methods and scans for straight-line
integer expressions in other method bodies. It leaves the original DLL
intact. Branches, typed calls, exception handling, reference operations,
argument binding, GC and the instruction budget stay with the CLR.
The new path does not compile arbitrary CIL or provide an IL2CPP frontend.

Each site consumes up to four inputs from arguments, locals, constants and
existing evaluation-stack values. The site checks the actual I32 tags, stack
height, peak and available quantum before changing the frame. A jump into
the middle resumes at the original IL offset. Unsupported types, checked
arithmetic and unready kernels retain interpreter behavior. Normalizing the
operation sequence lets methods share code without sharing their constants,
handles or instruction pointers. Mappings use the existing authenticated
cache. Region maps are local to the admitted assembly and removed when it
unloads. Limits are 16 KiB per scanned method, 32,768 sites per domain
and 512 code shapes. The compiler can reject a candidate after lowering.

The managed render harness loads the installed UnityEngine.CoreModule
with an empty scene engine. The application has no entry point in this
test. It checks the adapter's pixel storage using known inputs and analytic
expected values. This is not a comparison against a running Unity player.

| Original 2018.2 MethodDefs | Previously observed behavior | New scope |
| --- | --- | --- |
| Graphics 06000a0e, 06000a8b | Nearest-neighbor stretch regardless of authored filter | 2D point and bilinear sampling, constant-gradient mip choice, trilinear interpolation, UV transforms and transfer functions |
| RenderTexture 0600047f–81, 06000488–89, 060004ab, 060004ad | Flag state disconnected from sampling and GenerateMips returned immediately | Descriptor bits 1, 2, 4 for useMipMap, autoGenerateMips and sRGB. Manual regeneration snapshots the base, automatic reads use the latest blit |
| Graphics 060009fe–06000a01 | Full copies shared a boolean conversion handler and slice copies lost mip indices | Void copies without rebinding the target, explicit source and destination mips, all levels and lower-left regions on 2D RGBA storage |

The adapter retains the transfer function of dynamically created textures
when mapping GraphicsFormat to TextureFormat. Scaling uses the shared
image sampler with only the selected mip or pair. Copying skips filtering
and does not publish an invalid rectangle halfway through a request.

## Three-class audit

The [CoreModule review](unity-render-core-2018-2026-12-13.tsv) covers
the 52 RenderTexture, 35 Graphics and 32 GL bodyless methods of this
exact 2018.2.21f1 module. The inventory column reports whether a host
binding was found. The finding column uses one category per MethodDef.

- 28 have scoped checks using the managed harnesses. These check specific
  input combinations, not every format, overload or device.
- 17 handlers return without work. This includes GPU synchronization and
  lifetime hints that may have no visible effect on a synchronous path,
  along with missing operations such as ResolveAATo, ConvertToEquirect,
  random-write targets, procedural drawing and ClearWithSkybox.
- 5 store draw requests without presenting them. The adapter appends
  four Graphics draw variants to draw_queue and GL.End to gl.primitives.
  native/render.rs clears both at the end of the frame. The ordinary
  MeshRenderer and SkinnedMeshRenderer paths are separate.
- 4 return constants. 7 have specific limitations in format conversion,
  shader execution, multiple targets or clearing. 58 are not rated in
  this pass. Untested methods cannot be counted as either successes or
  failures. No invocation of a host plugin callback was attempted.

## Reproduction

Run from the workspace root with mcs, Mono and the macOS toolchain.
ODIN_HARNESS and UNITY_ODIN_HARNESS are built as described in
[the earlier serialization check](unity-odin-dll-2026-12-13.md).
The two compiler tests build their own small programs in temporary
directories. They never invoke the game's startup scripts.

```sh
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
export UNITY_MODULES_2018="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data/Managed"
export UNITY_BLIT_HARNESS="$(mktemp -d)/BlitProbe.dll"
mcs -target:library -out:"$UNITY_BLIT_HARNESS" \
  -r:"$UNITY_MODULES_2018/UnityEngine.CoreModule.dll" \
  -r:"$UNITY_MODULES_2018/UnityEngine.dll" crates/crysirror-unity/tests/fixtures/BlitProbe.cs
mcs -target:library -out:"$(dirname "$UNITY_BLIT_HARNESS")/RenderTargetBinding.dll" \
  -r:"$UNITY_MODULES_2018/UnityEngine.CoreModule.dll" crates/crysirror-unity/tests/fixtures/RenderTargetBinding.cs
# Compare or regenerate the checked-in managed readback harness from that source.
cargo test --offline --locked --release -p crysirror-clr --test llvm_regions \
  --test llvm_dll -- --include-ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  graphics::weather installed_blit blit_matches_pixel_centres format_utility graphics_format \
  --include-ignored --test-threads=1 --nocapture
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
export CRYSIRROR_UNITY_TEST_PLAYER="$PWD/target/release/crysirror"
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  desktop_gpu_rasterizes_static_mesh desktop_secondary_uv_selects desktop_gpu_moves_pixels \
  --ignored --nocapture --test-threads=1
```

## Limits

The user requested no game runs. There was no save selection,
post-transition screenshot or FPS measurement in this check. Arbitrary material programs,
multi-tap shader passes, cube and array slices, compressed-block copies,
multisample resolves, HDR precision and nonlinear mip generation are
outside the tested set. The optional translated mesh path still depends on
CRYSIRROR_UNITY_PROGRAMS. See [camera and post-processing limits](unity-camera-render-2026-12-13.md).

## Observations on arm64 macOS

The scan admitted all 108 DLLs (192,858 MethodDefs, 175,668 CIL bodies)
without invoking any game method. A second run used the same private
cache in a new process. Times cover module admission and submission.
Background work can continue after admission. They are single measurements
under build load, not a title startup benchmark.

| Mode | Admission | Entire methods ready | Mixed methods with a ready site | Unique RX bytes at shutdown |
| --- | ---: | ---: | ---: | ---: |
| LLVM disabled | 147 ms | 0 | 0 | 0 |
| Only whole methods, warm | 220 ms | 37 | 0 | 180,224 |
| Both, cold | 450 ms | 37 | 2,704 | 262,144 |
| Both, warm | 395 ms | 37 | 2,704 | 1,818,624 |

Two whole-method submissions were rejected. The 8,251 expression sites
shared 302 code shapes. All 302 and all 37 whole methods hit the second
process's cache. Faster cache reads produced smaller batches and more
partially occupied pages. The RX column counts each mapping once.
A ready expression may still encounter noninteger values and fall back.
In particular these counts do not imply 2,704 fully native methods.
Assembly-CSharp had 433 mixed candidates with 1,134 sites, CoreModule
70 with 196 sites, and Sirenix.Serialization 14 with 29 sites.

Six release CLR tests passed across attribute_constraints, llvm_dll,
enum_comparer_serialization and llvm_regions, counting parent tests only.
The synthetic mixed-method test counted 2,936 native expression invocations
on each of the cold and warm runs. Int64 and floating-point cases recorded
zero. Checked overflow still raised an exception. The independent
Vector3Int test ran 48 cases through the original CoreModule GetHashCode
under Mono and both CLR configurations. All agreed on the signed shifts
and XOR. Handling only one existing stack input produced zero region calls.
After accepting multiple prior call results the test recorded 94 calls
across the 48 hashes. The harness entry contains no arithmetic itself.

The local MixLoop benchmark times a 50,000-iteration integer recurrence,
discards one warm-up and reports the median of eleven invocations per
process. Off/on/on/off gave 8.000, 4.367, 4.366 and 8.048 ms. This is
a synthetic arithmetic result. No game frame-time improvement follows
from these timings alone.

### Pixel checks

- For a red/blue 2-to-4 stretch the red values were 255/255/0/0 for
  point and 255/191/64/0 for bilinear. Negative X scale reversed the
  latter. After a blue overwrite the prior manual mip retained red
  223/32. Automatic and explicitly regenerated versions produced 0/0.
- Descriptor flags survived construction and readback. Two simultaneous
  temporary leases were distinct. A global shader texture resolved to
  the bound target. A 4x4 texture's level one copied to a separate 2x2
  texture, including an independent top-left to bottom-right region test.
- Explicit level copies gave 255/0, a one-texel region gave 223/255,
  and both all-level forms retained the manual chain and active target.
- In linear project mode, gray byte 128 yielded RGB 55, 128 or 188
  depending on source and target transfer, with alpha fixed at 128.
  Authored red, blue and green levels gave blue for 4-to-2 minification,
  0/128/128 with +0.5 trilinear bias, and green for 4-to-1.
- The previous RenderTargetBinding harness assumed a point sample on
  resize despite not choosing a filter. The new check explicitly requests
  point (red 220) and also tests bilinear repeat (red 129 from four taps).
- The existing Unity binding inventory matched the saved 2018 TSV byte for
  byte. It found 6,449 declarations and zero unbound names. The same scan
  found 233 unbound of 6,118 for 2017.4.24f1 and 415 of 7,679 for
  2019.4.9f1. This inventory cannot identify stubs or wrong shader behavior.

### Performance attribution

A read-only one-second sample of the already running player showed
WeatherMap and ShadowCookie work on the hot path. A process snapshot
reported 11.0 GiB physical footprint and 17.8 GiB peak. The malloc zone
had about 46.8 million live allocations. These are overlapping accounting
views. The data do not identify the owner of the peak or establish a leak.
No new game was launched. LLVM mappings in the isolated scan cannot be
used as an estimate of the original process's entire memory use.

The CPU ShadowCookie pass now reuses the 256 possible point results and
horizontal coordinates across rows. It retains red-only linear filtering
and rounds after applying intensity. A standalone old/new comparison
verified identical output across five dimension pairs, two filter modes
and five intensities. In a 40-call sample, 512-to-1024 bilinear cost
3.199 ms before and 1.543 ms after. Equal-size 1024 cost 0.765 and
0.279 ms. These numbers exclude weather noise generation and presentation.

## Final build and execution

The offline locked desktop release linked on arm64 macOS. The final
release Unity harness passed 21 selected tests with zero ignored. This
includes the installed modules, the 16 BlitProbe cases, the revised
readback harness, serialization callbacks via OdinClone,
descriptor and offscreen depth checks, weather sampling and three
real desktop render invocations on synthetic scenes. Running the texture
harness with LLVM disabled passed too. An overlapping test filter passed
39 tests and skipped 12. These counts are not additive.

The new desktop executable rendered the test mesh against a blue clear,
sampled secondary UV lighting at RGB 37, 227, 47 and changed the covered
pixels between two bone poses. The prebuilt release gpu_smoke and
mesh_programs test binaries passed six additional Metal checks covering
fog, grading, focus, atlas selection, glyph edges and depth. No retail
game executable or startup script was launched. The local logs, harness
sources and synthetic PNGs are under
`target/unity-validation/regions-render-2018-20261213/`.
