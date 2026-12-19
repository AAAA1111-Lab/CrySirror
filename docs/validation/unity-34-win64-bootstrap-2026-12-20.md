# Unity 3.4.2f3 Win64 standalone bootstrap

The Win64 standalone template in the official Unity 3.4.2 installer
uses UnityEngine module MVID `A06E1DCB-774B-4039-92B0-D6156D9CB72F`
and native PDB GUID `942D86C7-05B1-4AC3-88A4-5482435F52FC`.
The Player’s file-header reader at `0x1401f6cd0` accepts format 8 and
format 9. The original editor’s Windows 64-bit standalone target is
19, distinct from the installed built-ins on target 5.

The BuildSettings stream begins with its scene vector and eight
boolean flags, followed by two aligned strings. The PlayerSettings
identity prefix has an aligned flag, four 32-bit values, and three
aligned strings before width and height. The ResourceManager stream
contains its named resources without the later dependency vector.
MonoScript includes its execution order and properties word. The
original managed AsyncOperation stores its native handle in
`m_AsyncOperation`.

AudioClip stores its inline stream mode before the encoded payload
in either serialized envelope. AudioSource uses four-float curve keys
and inherited Behaviour owner and enable fields. This profile uses the
Win64 projection with rounded viewport extents.

## Release verification

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py 3.4.2f3 "$UNITY_LEGACY_MANAGED" "$UNITY_34_BOOT" --audio-cursors
export UNITY_34_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_34_boots_authored_player -- --ignored --nocapture --test-threads=1
```

Run the same test with a second fixture authored using `--format8`.
Both envelopes passed the two-scene startup, TextAsset lookup,
keyboard transition, camera clear and exit 0. Separate fixtures passed
Camera projection, direct Component shortcuts, local activity and tag
search, serialized scalars and PCM cursor behavior. The audio fixture
passed on both envelopes.

The native audit also located 3.2.0f4 and 3.3.0f4.
Their stock UnityEngine requires desktop mscorlib 2.0.0.0 and Boo.Lang.
The installer’s matching Boo.Lang versions reference mscorlib 2.0.5.0
with a different identity. The managed loader stops before startup
with that assembly graph.

The ordinary Release suite passed 256 tests. The 3.0 and 3.1 PCM
controls and the 4.7 startup control also passed.
