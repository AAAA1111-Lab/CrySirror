# Physical-device run: QLIE on SM-X710 — 2026-11-30

Device: SM-X710 (Galaxy Tab S9, `gts9wifi`, Android user 0), attached as
`R52Y90DWSMW`. Build: debug APK from this branch, arm64-v8a, `libcrysirror_mobile.so`
78,480,192 B. Installed with `adb install -r`, so `files/saves` survived.

## Implementation under test

- `qlie-android-fix` at `8ebb738` (the dispatch-slot change) plus `d91027e`
  (logcat bridge and VM sampling).
- No remote push; everything below is a local build.

## What the device run established

### The logcat bridge works and was needed

`android_logger` (tag `crysirror`) produced adapter records that were previously
invisible:

```
I crysirror: crysirror_launch::core: mounted GameData/data0.pack at
W crysirror: crysirror_qlie::adapter::resources: QLIE license.txt:
             undecodable non-catalog text skipped (QLIE CP932 source)
I crysirror: vm diagnostics {"frame":600,"sessions":[{"engine":"qlie",...}]}
```

### Two different faults, one of which the earlier note mis-read

Three QLIE titles, same APK, measured on the luminance channel of a screenshot
(`mean`, `mean of non-black`, standard deviation, distinct colours, peak):

| Title | mean | mean non-black | sd | colours | peak |
| --- | --- | --- | --- | --- | --- |
| Java library UI (reference) | 59.1 | 59.1 | — | — | 255 |
| 万华镜5 | 15.5 | 17.2 | 12.5 | 241 | 255 |
| 万华镜1 | 8.5 | 9.4 | 8.7 | 248 | 255 |
| 雪女 (`Bimanibun`) | 14.4 | 16.0 | **4.8** | **6** | **18** |

Rows two and three are the colour fault: they reach peak 255 and carry 240+
distinct colours, so their structure is intact but 98%+ of pixels sit in the
darkest octile. Magnifying 万华镜5's frame six stops shows a complete
full-screen illustration. The earlier note called these "renders" and was wrong.

Row four is different. 雪女 never exceeds 18 and never leaves the darkest
octile; magnifying it only shows a uniform field. **The colour fault darkens an
image, it cannot flatten one**, so the sRGB fix explains rows two and three but
does not by itself explain 雪女. Its reported visible objects (1–2) are not
nothing, yet the composed frame stays uniform, which remains an open question
(see below).

**Root cause of the darkening.** `attach_surface` built its configuration from
`Surface::get_default_config`, which takes whichever format the backend lists
first. GLES lists the non-sRGB `Rgba8Unorm` *ahead of* `Rgba8UnormSrgb`, so the
Android session rendered into a linear attachment. The shaders emit linear
colour and depend on the attachment doing the sRGB encode, exactly as the
windowed host assumes — it searches the capability list for `is_srgb()`
explicitly (`app.rs`), and `Renderer::capture` refuses any non-sRGB target
outright (`capture renderer must use RGBA8 or BGRA8 sRGB`).

The arithmetic of that mistake: a pixel whose correct sRGB byte is 59 holds the
linear value `srgb_to_linear(59/255) = 0.0448`. Written into a linear attachment
it is stored as byte `0.0448 * 255 = 11.4` and then displayed as if it were
sRGB. The reference UI reads 59.1 on this device; the two rendering titles read
15.5 and 8.5. Content differs between titles, so those are the same order rather
than the same number, which is why the check below matters more than the
arithmetic.

**Fix.** `surface_format` prefers the format already in use when the surface
still offers it, then the default when that is sRGB, then the first sRGB format,
and finally the default; a surface with no sRGB format logs a warning instead of
failing. Three unit tests cover the GLES-style ordering, a retained format, and a
backend with no sRGB format. Commit `a9a5d103`.

The whole renderer is self-consistently linear: uploaded textures are bound
through sRGB views so sampling decodes them, `geometry::tint` linearises vertex
colours, and `filtered()` returns linear colour. Nothing downstream encodes, so
the attachment doing the sRGB encode is the only correct configuration and a
linear attachment dims every opaque surface. The one deliberate exception is the
`use_raw` sampling path added by `0c1db390`, which exists specifically to sample
bytes on a linear target for opaque-output `StoredByte` blends; it does not apply
to the sRGB target this fix selects.

### Cross-checked against the windowed host

The same branch rendered 近月少女的礼仪 (QLIE) offscreen on Windows with
`play --headless --capture`: mean luminance 62/255 with a complete menu, versus
17/255 on the tablet for a different title's scene. Windows takes the Vulkan
path, whose first format is already sRGB, so it never had the fault. This
confirms a host-side format choice, not a renderer or adapter regression, and
rules out the rebase as the cause.

### 雪女 is a distinct, still-unexplained fault

VM samples for the flat title never advanced:

```
frame=600  line=33 pc=27 objects=8  visual_objects=1  error=null unavailable=[]
frame=1200 line=33 pc=27 objects=8  visual_objects=1  error=null unavailable=[]
```

versus the rendering title, which advanced:

```
frame=1800 line=24 pc=20 objects=19 visual_objects=4
frame=2400 line=32 pc=18 objects=22 visual_objects=7
```

Its packs mount (`data0..data7.pack`), audio decodes (symphonia Ogg/Vorbis
sessions open repeatedly) and frames keep presenting at ~33 fps, so the VM is
alive. But `visual_objects` counts 1–2 while the composed frame is uniform, and
the two titles otherwise differ only in script and art. No error and no
unavailable capability is reported, which is why this cannot be attributed
without more data; the layer tree and the VM pointer should be dumped for the
same frame instead of sampled twelve seconds apart.

**It is not caused by the dispatch-slot change.** An A/B build with
`dispatch_slot_open` reverted to the previous inclusive form produced the same
flat frame with the same session shape. That build was discarded; the committed
branch keeps the new dispatch rule. The A/B run could not have detected the
colour fault either, because both sides rendered through the same linear
attachment.

## Compilation

| Command | Result |
| --- | --- |
| `cargo check --release -p crysirror-desktop` | passes |
| `cargo check --release -p crysirror-mobile` | passes |
| `cargo ndk -t arm64-v8a -P 28 rustc -p crysirror-mobile --lib --crate-type cdylib` | passes |
| `harness/build_android.ps1` | `VERIFY: PASS`, JNI 7/7 present |
| `adb install -r` | `Success`, saves preserved |

## Behavior validation

Verified on device: app starts, library lists the six imported folders, three
titles launch, logcat carries adapter records, and VM samples reach the host.
`output_underrun` grows during startup (`+4473` at first report) and then
stabilises as playback settles.

**Not verified**: that any title presents at the correct brightness. Every
frame sampled in this run went through the linear attachment described above, so
the brightness numbers in this note are the fault's evidence, not a baseline.
The colour-space fix was built and installed afterwards but the tablet
disconnected before a frame could be sampled through it.

**Not verified**: the `sbtn` click fix. No title's screens were navigated to a
`Wait::Stop` + `eve:onframe` menu. The dispatch-slot change remains supported
only by its unit tests and by the A/B run showing it does not regress this title.

## Re-validation needed

The colour-space fix is compiled and unit-tested but **not yet confirmed on
device**: the tablet dropped off USB (absent from both `adb devices -l` and
Windows' present-device list) after the APK was installed, so no frame has been
sampled with it.

Re-run, once the tablet is reattached:

1. `adb install -r harness\artifacts\app-debug.apk`, then launch each title.
2. `adb logcat -s crysirror` must show `native surface <w>x<h> format
   Rgba8UnormSrgb (sRGB true)`. If it shows a non-sRGB format, the surface
   genuinely has none and the warning line names the list.
3. Re-sample the screenshots with
   `C:\Users\Gjy_2\AppData\Local\Temp\opencode\hist.py`: 万华镜5 and 万华镜1
   should move from means of 15.5 and 8.5 to the windowed host's range (about
   60). 雪女 is not expected to change if its fault is separate; that outcome
   distinguishes the two faults.
4. If 雪女 stays flat, dump its layer tree and VM frame for one and the same
   frame. The previous samples were 600 frames apart and cannot tell a stalled
   script from a script drawing something the compositor drops.

The `sbtn` dispatch fix is still unverified on device for the same reason it was
before: no title was navigated to a `Wait::Stop` + `eve:onframe` menu.