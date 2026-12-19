# Historical Unity active tag searches

## Original profiles

Dot’s Win32 owner-tag and tag-search handoffs cover Unity 3.0.0f5 and
3.1.0f4. The 3.5.7f6 Win64 single search at `0x1401c9ec0` and the
4.7.2f1 Win64 development single search at `0x14020ef00` walk the same
forward tagged list as their corresponding array searches. The engines
maintain a separate untagged list. Reassigning even the same tag appends
the active object after earlier registrations.

The 3.x players update the tagged list after local activation callbacks.
The 4.7 player updates child and parent list entries during recursive
activity changes, before draining its Awake queue. The original
`FindWithTag` methods are managed relays to `FindGameObjectWithTag`.

## Implementation and fixture

CrySirror registers the exact profiles with the existing native world.
Tag operations resolve names against its loaded tag catalog and use the
direct GameObject owner for Component access. The tag list follows
activation, reassignment, hierarchy and scene membership, and object
destruction. Invalid names raise the original managed exception type.
The array call snapshots current registration order. Already returned
arrays remain independent of later changes.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_LEGACY_TAG_BOOT"
export UNITY_LEGACY_TAG_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_historical_tags_preserve_registration_order_and_activity -- --ignored --nocapture --test-threads=1
```

The fixture checks stock tag case matching and exceptions, owner-based
tag assignment, append order, deactivation and reactivation, independent
snapshots, callback-time membership, parent/child activity and scene
replacement with exact original assemblies. It uses the built-in tag
names and authored scenes.

The Release fixture passed on 3.0.0f5, 3.1.0f4, 3.5.7f6 and 4.7.2f1.
The 4.7 probe additionally checks removing and restoring the parent of
an active child while its previous parent is inactive.
