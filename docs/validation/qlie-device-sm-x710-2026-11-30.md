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

### Rendering was not broken — the surface was linear

Three QLIE titles, same APK, sampled from screenshots (distinct colours in a
coarse sample; a solid fill yields very few):

| Title | Distinct colours | Mean luminance | Verdict then | Verdict now |
| --- | --- | --- | --- | --- |
| 万华镜5 | 1823 | 17/255 | "renders" | **too dark** |
| 万华镜1 | 212 | 9/255 | "renders" | **too dark** |
| 雪女 (`Bimanibun`) | 5 | 17/255 | "solid grey" | **too dark, structure crushed** |

The first two rows were wrongly read as healthy because they carried many
distinct colours. The histogram says otherwise: 98.4% and 99.7% of their pixels
sat in the darkest octile, and their non-black mean was 17 and 9 against a mean
of 59 for the Java library UI on the same device.

**Root cause.** `attach_surface` built its configuration from
`Surface::get_default_config`, which takes whichever format the backend lists
first. GLES lists the non-sRGB `Rgba8Unorm` *ahead of* `Rgba8UnormSrgb`, so the
Android session rendered into a linear attachment. The shaders emit linear
colour and depend on the attachment doing the sRGB encode, exactly as the
windowed host assumes — it searches the capability list for `is_srgb()`
explicitly (`app.rs`). Writing linear values into a linear attachment and
presenting them is the `x^2.2` crush: 62/255 becomes about 9/255, which is the
number the tablet reported.

The crush is multiplicative, so dark art loses all structure. 雪女's single
visible layer is a full-screen sprite — magnifying the frame six stops reveals an
intact full-screen illustration — but its pixels landed in the bottom of the
range and read as one flat colour. The earlier conclusion that "no image was
drawn" was wrong, and so was the conclusion that the title had a VM stall on
that evidence alone.

**Fix.** `surface_format` prefers the format already in use when the surface
still offers it, then the default when that is sRGB, then the first sRGB format,
and finally the default; a surface with no sRGB format logs a warning instead of
failing. Three unit tests cover the GLES-style ordering, a retained format, and a
backend with no sRGB format. Commit `a9a5d103`.

### Cross-checked against the windowed host

The same branch rendered 近月少女的礼仪 (QLIE) offscreen on Windows with
`play --headless --capture`: mean luminance 62/255 with a complete menu, versus
17/255 on the tablet for a different title's scene. Windows takes the Vulkan
path, whose first format is already sRGB, so it never had the fault. This
confirms a host-side format choice, not a renderer or adapter regression, and
rules out the rebase as the cause.

### 雪女 is a distinct, pre-existing fault

VM samples for the blank title never advanced:

```
frame=600  line=33 pc=27 objects=8  visual_objects=1  error=null unavailable=[]
frame=1200 line=33 pc=27 objects=8  visual_objects=1  error=null unavailable=[]
```

versus the rendering title, which advanced:

```
frame=1800 line=24 pc=20 objects=19 visual_objects=4
frame=2400 line=32 pc=18 objects=22 visual_objects=7
```

The blank title sat at one source line with one visible object and no error.
Its packs mount (`data0..data7.pack`), audio decodes (symphonia Ogg/Vorbis
sessions open repeatedly) and frames keep presenting at ~33 fps. That reading
is consistent with the colour-space fault above and did **not** establish a
script stall: a frame whose pixels are crushed still reports the same layer
counts, and the sample only proved the VM was not advancing *at that moment*.

**It is not caused by the dispatch-slot change.** An A/B build with
`dispatch_slot_open` reverted to the previous inclusive form produced the same
crushed frame (5 distinct colours) with the same session shape. That build was
discarded; the committed branch keeps the new dispatch rule. The A/B run also
could not have detected the colour fault, because both sides rendered through
the same linear attachment.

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
   `C:\Users\Gjy_2\AppData\Local\Temp\opencode\hist.py`: every title should now
   have a mean luminance in the same range as the windowed host (about 60), not
   9–17.
4. Only then re-check whether 雪女 still fails to advance its script. That
   question is now open again, because it was previously argued from a frame
   that was crushed rather than empty.

The `sbtn` dispatch fix is still unverified on device for the same reason it was
before: no title was navigated to a `Wait::Stop` + `eve:onframe` menu.