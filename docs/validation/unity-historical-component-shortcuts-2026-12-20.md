# Historical Unity component shortcuts and parenting

## Original profiles

Dot's Win32 shortcut handoffs identify the direct GameObject and Component
accessors for Camera, AudioSource, Light, Renderer, Rigidbody and Collider
in Unity 3.0.0f5 and 3.1.0f4. The matching 3.5.7f6 Win64 and 4.7.2f1
Win64 development accessors use the same direct-owner component selection.
The 4.7 player also has Rigidbody2D and Collider2D shortcuts. The native
Collider, Collider2D and Renderer checks use class ancestry.

The 3.x public `Transform.parent` properties are native calls. The 3.0
setter at `0x4a2020`, 3.1 setter at `0x4a1ca0` and 3.5 setter at
`0x140348a20` pass the preserve-world flag to the native reparent
operation. The 4.7 public property already relays to the internal
getters and setters in managed code.

## Implementation and fixture

CrySirror looks up the first matching live component on the immediate
owner, preserving identity and order even when that owner is inactive.
The 3.x parent accessors use the shared transform hierarchy and
preserve world placement when setting a parent.

Generate a scene with the exact original managed DLLs for the tested
release and a fresh output directory. The 4.7 test uses the Win64
development variation.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_LEGACY_SHORTCUT_BOOT"
export UNITY_LEGACY_SHORTCUT_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_historical_component_shortcuts_search_only_the_direct_owner -- --ignored --nocapture --test-threads=1
```

The fixture changes the hierarchy via original managed code and checks
preserved world position, immediate-owner identity, inactive owners,
subtype ordering after removing a Collider, and 4.7's additional 2D
accessors.

All four Release fixtures passed. The exact InternalCall matrices gained
14 candidates in 3.0.0f5, 14 in 3.1.0f4, 12 in 3.5.7f6 and 14 in 4.7.2f1
without removing any prior candidates.
