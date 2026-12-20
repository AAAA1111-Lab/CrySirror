# Unity 4.2.2f1 and 4.3.4f1 Win64 standalone bootstrap

The original Windows 64-bit standalone templates from the two official
installers both read `mainData` and then `level%d`. The original editor
build target is 19. Their format-9 default resources carry the separate
stamps 4.2.0f1 and 4.3.0b5 on target 5.

| Player | UnityEngine module MVID | Native PDB GUID |
| --- | --- | --- |
| 4.2.2f1 Win64 | `2616F69F-C3F7-4F77-B22D-F2BAF871B1F8` | `6A768737-E718-4781-B5BB-9BA1484D01E9` |
| 4.3.4f1 Win64 | `9F4F4200-111E-41A6-9540-83E85998D46A` | `2204EA53-DC05-4231-8E5A-585E2D430E92` |

The stripped BuildSettings streams have fourteen boolean flags before
the version and authorization text fields and the class map. The
PlayerSettings streams use five initial 32-bit values after aligning
the initial flag. Their company and product names precede a narrow
cursor pointer and a pair of hotspot coordinates. Both native
MonoBehaviour constructor entries are return-only.

The 4.2 Camera rounds viewport extents and serializes one HDR flag at
the tail. The 4.3 Camera rounds far edges and serializes two flags for
HDR and occlusion culling. The exact AudioSource transfers include
Listener and Reverb bypass flags. Their DSP-based playback setters
update the cached PCM frame during an active seek.

## Release verification

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_42_43_FORMAT9_BOOT" --audio-cursors
export UNITY_42_43_FORMAT9_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_42_or_43_boots_authored_format9_player -- --ignored --nocapture --test-threads=1
```

Each original module passed its two-scene startup with typed component
lookup, TextAsset, keyboard transition, camera clears and exit 0.
Separate exact fixtures passed Camera projection, direct Component
shortcuts, activity and tag search, serialized MonoBehaviour scalars,
and PCM transport. The 4.3 shortcuts fixture also exercised the
original Rigidbody2D and Collider2D accessors. The ordinary Release
suite passed 256 tests.
