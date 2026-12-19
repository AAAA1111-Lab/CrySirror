# Historical Unity MonoBehaviour scalar fields

## Original profiles

Dot's Win32 scalar, Boolean and String handoffs identify the attached-script
transfer in the original 3.0.0f5 and 3.1.0f4 players. Their readers
visit parent fields before fields declared on the concrete behaviour.
Int32 and Single use four-byte slots. Boolean uses one byte and stream
alignment. String uses a 32-bit UTF-8 byte count, the indicated bytes and
stream alignment.

The original 3.5.7f6 Win64 player uses the same slot layouts in its
`TransferScriptData` reader at `0x1402061c0`. The original 4.7.2f1 Win64
development player builds the field queue at `0x14026a950` and selects
these primitive layouts at `0x140269420`. The attached native prefixes
end at an aligned offset in both players. Their original target-5 default
resources each contain a stripped class-114 record with signed type ID
−1 and a MonoScript pointer. The default-resource record belongs to an
unattached built-in object and serves as a type-ID control.

## Implementation

CrySirror checks the exact standalone release, negative serialized type ID,
local GameObject owner, MonoScript pointer and original MonoBehaviour
ancestry. It reads the bounded scalar sequence according to managed
declaration order. Constructors run before the fields are installed and
Awake sees the restored values. Static, readonly and nonserialized fields
keep their normal runtime values. Public fields requiring unsupported
serialization layouts and special private-field attributes return errors.

## Compilation and behavior

With `mcs` available, author the fixture from the original managed DLLs for
one verified release. Use the Win64 development framework for 4.7.2f1.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_LEGACY_SCALAR_BOOT" --script-fields
export UNITY_LEGACY_SCALAR_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_historical_loads_typed_mono_behaviour_scalars -- --ignored --nocapture --test-threads=1
```

The fixture checks inherited fields, consecutive Boolean slots with distinct
padding, a non-ASCII UTF-8 value, an empty String, following numeric fields,
constructor defaults, scene replacement and persisted shutdown. For a
malformed control, generate a separate fixture with `--script-fields`
followed by `invalid-bool`, `invalid-string`, `extra-tail` or `wrong-type`.
Point `UNITY_LEGACY_SCALAR_INVALID` at that fixture and set
`UNITY_LEGACY_SCALAR_ERROR` to the expected diagnostic substring for
`original_historical_rejects_corrupt_mono_behaviour_scalars`.

The four exact profiles each passed their Release fixture and four
malformed controls. The prior Camera probes, Win64 bootstrap fixtures and
3.5 inline PCM fixture also passed. The ordinary library suite passed all
251 cases when excluding the same baseline UNet wrapper test failure.
