# Unity 4.1.5f1, 4.5.5f1 and 4.6.9f1 Win64 standalone bootstrap

Original Player templates and their matching PDBs identify these
format-9 mainData profiles on Windows standalone target 19.

| Player | UnityEngine module MVID | Native PDB GUID |
| --- | --- | --- |
| 4.1.5f1 Win64 | `E0013A6D-D35E-446B-953B-6E8FDF15B5E7` | `5FF0EE4D-EF8D-480B-A40C-BA9BF513F6D2` |
| 4.5.5f1 Win64 development | `5F4F521F-ED88-4A73-B56A-5D9067757070` | `297F6A11-9C01-4A4C-A509-650C2FE7808A` |
| 4.6.9f1 Win64 development | `8803D789-A5E8-4F81-8DC7-79F1B0248837` | `FC752229-D16D-4FB7-BE95-496AFA1C8182` |

The BuildSettings transfers have twelve, fourteen and fifteen boolean
flags, respectively. The PlayerSettings transfers have five initial
32-bit values after the aligned flag in 4.1 and 4.5, and six in 4.6.
All three read the identity strings, cursor pointer and hotspot before
the default screen dimensions. The original MonoBehaviour constructor
entry is return-only on each profile.

The 4.1 Camera uses rounded pixel extents. The 4.5 and 4.6 Camera uses
rounded far edges, a target display, HDR and occlusion flags and two
stereo values. Both later modules have a native oblique projection
call behind the public Camera wrapper. The 4.5 Transform exposes
native parent properties, while the 4.6 properties call their internal
native accessors. Their typed component API supports reverse parent
traversal.

The 4.1 AudioSource uses DSP playback while retaining the cold PCM
preset through live seeks. The 4.5 and 4.6 setters also update the
cached frame during a live seek.

## Release verification

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_41_45_46_BOOT" --audio-cursors
export UNITY_41_45_46_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_41_45_or_46_boots_authored_player -- --ignored --nocapture --test-threads=1
```

The original managed modules execute the authored first and second
scenes, including typed Component lookup, TextAsset, keyboard
transition, Camera clears and exit 0. The focused fixtures also
exercise projection, direct component shortcuts and parent traversal
where declared, activity and tags, serialized scalars and retained
PCM transport.

All six focused Release tests passed for each original module. The
ordinary Release suite passed 256 tests.
