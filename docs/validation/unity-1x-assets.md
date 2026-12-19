# Unity 1.x asset and static scene validation

Validated on macOS arm64 on 2026-12-19 using original local data. The
repository contains synthetic tests and no copies of those game assets.

| Original data | Build | Serialized file | Objects | Imported static renderers |
| --- | --- | --- | ---: | ---: |
| ShaderMatrix Web Player | 1.5.0f1 | `Data/mainData` | 243 | 22 |
| ShaderWater Web Player | 1.5.0f1 | `Data/mainData` | 99 | 8 |
| CarDemo01 Web Player | 1.5.0b5 | `Data/mainData` | 359 | 46 |
| GooBall 1.0.2 macOS demo | 1.6.1 | `Contents/Data/level0` | 656 | 1 |

GooBall levels 1 through 5 also exported to GLB with 11, 1, 101, 104 and
129 static renderers respectively.

The three Web Player packages are ZIPs with `Data/mainData`,
`Data/sharedassets.assets`, and `Data/version.plist`. The plist's
`UnityBuildVersion` identifies the engine build. The packaged version
`unityVersion` is a separate field. GooBall's 1.6.1 build was identified by
a Unity developer. [Original Web Player demos](https://aras-p.info/files/temp/),
[GooBall release discussion](https://discussions.unity.com/t/hurray-gooball-universal-binary-now-available/376574/4)

All four use big-endian serialized format 5 with metadata after the object
data. The metadata has recursive type trees, signed type IDs, and 32-bit
path IDs. Object records carry the type ID and class ID separately. Strings
in these records are counted byte strings and follow their tree's alignment
flags. Format 5 has no engine version in its metadata. The reader stores an
empty engine version for bare serialized files. [Pinned AssetStudio format reference](https://github.com/Perfare/AssetStudio/blob/d158e864b556b5970709c2a52e47944d53aa98a2/AssetStudio/SerializedFile.cs)

Static import uses CrySirror's shared hierarchy, texture decoding, material
mapping and GLB assembly. The Unity 1.x importer selects the highest LOD
and converts its triangle faces and strips to indexed triangles. It uses
vertex normals and UVs. The renderer can derive tangents from UVs, so the
non-finite tangents authored in some GooBall meshes do not discard their
geometry. Early RGB565 texture words use big-endian order. DXT blocks use
their conventional byte order. [Texture format IDs](https://docs.rs/assetstudio-core/latest/assetstudio_core/classes/texture/enum.TextureFormat.html)

To run the original-corpus tests, set `UNITY_1X_SAMPLE_DIR` to the directory
containing the original three `.unityweb` packages. The test also takes
`ShaderMatrix-mainData` and `ShaderMatrix-sharedassets.assets` files
extracted from the ShaderMatrix ZIP into the same directory.
Set `UNITY_1X_GOOBALL_DATA` to the 1.0.2 demo's `Contents/Data` directory.

```sh
cargo test --release --locked -p crysirror-unity --features legacy-web \
  --test legacy_serialized -- --include-ignored
```

The original binaries were inspected as data. The import verifies scene
geometry, material assets and embedded textures in GLB. Runtime graphics,
original shaders, animation, audio, physics and script execution require
separate evidence. GooBall's C# assembly and UnityEngine reference the
Mono 1.1-profile `mscorlib` assembly version 1.0.5000.0. The game assembly
and UnityEngine have a nonzero RVA for an empty managed-resource directory.
The CLR now reads both images. Loading their original dependency closure
still fails identity validation of the Mono 1.1 framework assemblies.
See the [later compatibility checks](unity-serialized-generations.md).
