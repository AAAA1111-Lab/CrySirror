# Unity 4.0.1f2 Win64 standalone bootstrap

The original Windows 64-bit standalone template in UnitySetup-4.0.1
ships UnityEngine MVID `FE056026-2402-4939-9D00-00BBF5FF464B`.
The Player’s CodeView record and supplied PDB share GUID
`5FCD890E-7D90-4C48-87E9-973BEB599D7E` and age 1.
The template reads `mainData` followed by `level%d` for later scenes.
The original editor names Windows 64-bit standalone as build target 19.
The editor-generated default resources have their own 4.0.0b12 stamp
and target 5.

The streamed BuildSettings transfer at `0x1402306e0` reads the scene
names, twelve one-byte flags, aligned strings and class map. The
PlayerSettings transfer at `0x140247450` reads its initial boolean, five
32-bit values, company and product names, cursor pointer and hotspot,
then the screen dimensions. MonoManager transfers its narrow script
pointers and assembly names. The native MonoBehaviour constructor
registration is a return-only function.

The adapter admits this exact managed profile and stripped serialized
format-9 layouts for the startup scene, script metadata, TextAsset and
inline audio. Camera projection uses rounded viewport extents, and
GameObject tag registration updates the children’s tag entries in hierarchy order
before draining its notification queue. Live AudioSource transport
shares the 3.5 cursor behavior and retains the cold preset through a
live seek.

## Release verification

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py 4.0.1f2 "$UNITY_LEGACY_MANAGED" "$UNITY_40_FORMAT9_BOOT"
export UNITY_40_FORMAT9_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_40_boots_authored_format9_player -- --ignored --nocapture --test-threads=1
```

The original modules ran the authored startup, typed Component
lookups, TextAsset load, keyboard transition, blue and green scene
clears and exit 0. The older Unity 3 detector declined this profile.
Separate Release fixtures passed Camera projection, direct Component
shortcuts, callback-time tag search and reparenting, inherited
MonoBehaviour scalar restoration, and live AudioSource playback and
retained PCM seeks. These fixtures cover authored scenes and clips.
Additional stripped native classes and asset layouts require their own
evidence and fail visibly when encountered.

The ordinary Release suite passed 256 tests. The prior 3.5.7f6 and
4.7.2f1 bootstrap and PCM fixtures passed with the shared loader.
