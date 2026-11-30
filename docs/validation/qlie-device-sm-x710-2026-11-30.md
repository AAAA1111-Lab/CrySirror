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

### Rendering is not globally broken

Three QLIE titles, same APK, sampled from screenshots (distinct colours in a
coarse sample; a solid fill yields very few):

| Title | Distinct colours | Bright content | Verdict |
| --- | --- | --- | --- |
| 万华镜5 | 1823 | yes | renders |
| 万华镜1 | 212 | yes (blue scene) | renders |
| 雪女 (`Bimanibun`) | 5 | no | **solid grey `#101010`** |

So the pipeline, the hardware `StoredByte` path and the QLIE layer stack all
still put real pixels on the screen after the rebase to `78094f5`.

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

The blank title sits at one source line with one visible object and no error.
Its packs mount (`data0..data7.pack`), audio decodes (symphonia Ogg/Vorbis
sessions open repeatedly) and frames keep presenting at ~33 fps, so this is a
script/VM stall with an empty layer tree — not a decode or GPU failure.

**It is not caused by the dispatch-slot change.** An A/B build with
`dispatch_slot_open` reverted to the previous inclusive form produced the same
solid grey frame (5 distinct colours) with the same session shape. That build
was discarded; the committed branch keeps the new dispatch rule.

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
titles launch, one renders and one does not, logcat carries adapter records, and
VM samples reach the host. `output_underrun` grows during startup
(`+4473` at first report) and then stabilises as playback settles.

**Not verified**: the `sbtn` click fix. The blank title never presented a system
button to click, and the rendering title's screens were not navigated to a
`Wait::Stop` + `eve:onframe` menu. The dispatch-slot change remains supported
only by its unit tests and by the A/B run showing it does not regress this title.

## Next steps for the blank title

1. Capture the client script for the stalling module. `line=33` is the source
   line; `Runtime::inspect` already reports `module` and `pc`, so a build with
   `vm diagnostics` including `module` would name the file.
2. Load one of the title's existing `savedata*.svd` files. If restore renders,
   the fault is confined to its opening flow rather than its resources.
3. Compare against the pre-rebase `ebcc560` build on the same device to confirm
   the stall exists before the rebase as well.