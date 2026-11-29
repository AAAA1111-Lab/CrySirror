# QLIE-only Android runtime — 2026-11-29

Branch: `qlie-android-fix`, merged with upstream `main` (`d6af354`,
`initial support for renpy`). Worktree used for this merge:
`D:\Tyranor-Next\wt-qlie-upstream`.

## Implementation

### Upstream merge

The fork base was `945f778` (228 upstream commits behind). The merge keeps both
sides wherever the two histories changed the same mechanism rather than picking
a winner:

| Area | Upstream change | Branch change kept |
| --- | --- | --- |
| `crysirror-launch` | per-engine adapters (minori, rscript, n2system, malie, cm3d2/com3d2, exhibit, renpy, amanatsu, naughty-dog, cmvs), KiriKiri launcher-overlay resolution | per-engine `cargo` features with optional dependencies |
| `crysirror-wgpu` | shared `DrawPipelines`, retained render targets, RGBA component mattes, per-destination passes | hardware-blend `StoredByte` on the frame's raw view, texture-cache pinning |
| `crysirror-audio` | reservation ceiling moved into `Charge::reserve` | 2048 MiB ceiling |
| `crysirror-desktop` | poll-then-reschedule snapshot extraction | `perf_log` slow-stage instrumentation |

Every upstream adapter now has its own optional feature, so a host that links
`crysirror-launch` with `default-features = false` still compiles only QLIE:

```
default         = ["engines-full"]        # unchanged: complete player
engines-full    = [ ...all engine-*... ]  # now lists the 11 new adapters too
engine-minori / engine-rscript / engine-n2system / engine-malie /
engine-cm3d2 / engine-com3d2 / engine-exhibit / engine-renpy /
engine-amanatsu / engine-naughty-dog / engine-cmvs
```

`engine-com3d2` shares `crysirror-cm3d2` with `engine-cm3d2`, matching upstream,
which implements COM3D2 detection inside that crate.

The merge also closes a latent feature-gate gap that the QLIE-only build
exposes: `detect::read_bounded` is used by the KiriKiri launcher-manifest probe
and Minori's PE probes in addition to NScripter/RFVP/Siglus/SugarPot, so all six
features are listed on its `cfg`. Previously an `engine-krkr`-only or
`engine-minori`-only build failed with `cannot find function read_bounded`.

### Renderer merge detail

`DrawPipelines` owns the immutable pipelines for one device/format, so this
branch's `stored_hw_pipelines` moved there and the renderer's duplicated
pipeline fields were removed. The ordered 2D pass loop keeps upstream's
`PassTarget` enum, extended with an `Output(String)` case for retained-bitmap
destinations; the sRGB/raw frame split is preserved so hardware `StoredByte`
blending still writes into the frame's non-sRGB view, and it is suppressed for
offscreen output targets (those use the software `fs_stored` path).

Pipeline selection order is now: hardware raw mode → RGBA component matte →
software `fs_stored` → plain or filtered quad. `quad_v2.wgsl` (upstream)
absorbed this branch's `quad.wgsl` work: the raw-sampling flag, the gamma-space
`filtered_gamma` split, and the three `fs_stored_hw_*` entries.

### QLIE-only Android packaging

`crysirror-mobile` depends on `crysirror-desktop` with `default-features =
false`, so `engines-full` (and therefore every non-QLIE adapter) is absent from
the cdylib. `platform/android/app/build.gradle.kts` now pins
`ndkVersion = "28.0.13004108"`; without an AGP-visible NDK the packaging step
silently skipped stripping and shipped the 78 MB unstripped library.

Library and APK sizes for arm64-v8a Release:

| Artifact | Before (unmerged fork) | After upstream merge |
| --- | --- | --- |
| `libcrysirror_mobile.so` (unstripped) | 78,412,160 B | 78,412,160 B |
| `libcrysirror_mobile.so` (packaged, stripped) | 78,412,160 B (not stripped) | 59,647,320 B |
| `app-release-unsigned.apk` | 90,348,712 B | 63,441,024 B |

Dependency graph reached by the QLIE-only cdylib (`cargo tree -p
crysirror-mobile -e normal`): `crysirror-{core,tasks,resource,compat,io,image,
text,scene,vfx,audio,acoustics,physics,asset,engine,runtime,network,shaders,
wgpu,launch,library,qlie,siglus,siglus-vm,capfs,vita-io,puppet,raytrace,video,
crysirror-formats-arc,crysirror-formats-blackcyc}` plus the codec crates. No
`crysirror-{krkr,rfvp,siglus-integrated,bgi-integrated,softpal,circus,
catsystem2,majiro,system4,system-nnn,sugarpot,malie,minori,renpy,…}` crate is
present.

CI (`.github/workflows/build.yml`) gained two compile-only jobs:

- `engine-features`: `cargo check --release` for `crysirror-launch` with
  `--no-default-features` and then each `engine-*` feature alone, so a shared
  helper left behind an unrelated `cfg` fails the build.
- `android`: cargo-ndk arm64-v8a cdylib, JNI export check, Gradle
  `:app:assembleRelease`, SHA-256 and artifact upload. Compilation and
  packaging only; nothing is installed, signed for distribution or run.

## Compilation and artifact checks

All local commands used `cargo ... --release`.

| Command | Result |
| --- | --- |
| `cargo check -p crysirror-launch` (default) | ✅ |
| `cargo check -p crysirror-launch --no-default-features` | ✅ |
| `cargo check -p crysirror-launch --no-default-features --features <each of the 27 engine-*>` | ✅ all 27 |
| `cargo check -p crysirror-wgpu` | ✅ |
| `cargo check -p crysirror-desktop` | ✅ |
| `cargo ndk -t arm64-v8a -P 28 rustc -p crysirror-mobile --lib --crate-type cdylib` | ✅ |
| `cargo test -p crysirror-wgpu --lib` | ✅ 38 passed, 6 ignored |
| `cargo test -p crysirror-wgpu --no-run` | ✅ all integration tests compile |
| `cargo test -p crysirror-shaders` | ✅ |
| `cargo test -p crysirror-qlie --features runtime` | ✅ 24 passed |
| `cargo test -p crysirror-formats-arc --test archives_f` | ✅ 16 passed, 1 ignored |
| `cargo test -p crysirror-audio --test output` | ✅ 11 passed |
| `cargo test -p crysirror-video` | ✅ |
| `cargo test -p crysirror-launch` | ⚠️ 21 passed / 1 failed, see below |
| `harness/build_android.ps1` (debug + release APK, JNI symbol check) | ✅ `VERIFY: PASS` |

The one launch failure is
`detect::tests::circus_recognition_selects_only_the_available_native_profile`,
which asserts that an unrecognised Circus MES header yields `no supported game
engine`. It fails identically on the unmerged fork at `ebcc560` and is not
caused by this merge; the detection path itself is unchanged by the merge.

`cargo test -p crysirror-wgpu --no-run` needed two call sites updated for
upstream signature changes (`VfxRenderer::new` gained the pipeline cache
argument, `PbrRenderer::new` the raster quality). The Windows-only
`FilePolicy::new` initializer also had the branch's `network` field added twice
after the merge; that was removed.

## Behavior validation

Nothing here establishes game compatibility, rendering output or audio output.
The QLIE samples (`game1` junction, snow sample) were **not** launched: no
desktop session and no device install were performed for this change. The
hardware `StoredByte` path is the one place where the merge combined two
implementations by hand, and it is only covered by compilation plus the ignored
GPU tests; a visual comparison against the pre-merge fork on a real adapter is
still outstanding.

Android: the APK was not installed, and the Java shell, IME bridge, SAF paths
and immersive orientation were not exercised. The release APK is unsigned.