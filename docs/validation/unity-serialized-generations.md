# Unity serialized file and Mono validation by generation

These tests used original release files on macOS arm64. Game startup,
rendering and input require separate runtime validation.

| Source | Evidence |
| --- | --- |
| Unity 1.2.2 installer examples | Format 5 object tables for the FPS Playground and Ragdoll Funhouse scenes, with 1,013 and 575 objects. Their scene meshes reference external editor assets |
| Unity 1.6.2 desktop resources and FPS Tutorial | Format 5 inventories for 69 built-in objects and the three original editor scenes containing 49, 1,659 and 189 objects |
| Unity 2.6.1 installer | Format 6 matches the original big- and little-endian standalone material records. The Island Demo editor scene has 4,802 objects and 777 decoded GameObject/Transform pairs |
| Unity 3.0.0 installer | Format 8 reads 20,380 Bootcamp editor objects and 2,477 GameObject/Transform pairs |
| Unity 3.5.7 installer | Format 9 reads 25,218 Angry Bots editor objects and 5,118 GameObject/Transform pairs, along with 131 built-in resource objects in both the editor and stripped standalone samples |
| Unity 3.5.7 Win32 managed profile | The original `UnityEngine.dll` resolves its reference to the release's desktop `mscorlib` 2.0.0.0. CrySirror's CLR invokes the original integer `Mathf.Clamp` at the low bound, in range and at the high bound |
| Unity 3.5.7 standalone default resources | The stripped format-9 `3.5.3f3` resource records resolve `UnityEngine.Terrain` and `UnityEngine.GUISkin` to `UnityEngine.dll`, including their execution-order values |
| Unity 6000.6.0b3 | Format 23 framed type tree and decoded AssetBundle container from the original LZMA archive |
| Unity 6000.7.0b2 and 7000.0.0b2 | UnityFS version 9 archives with padding between LZ4 blocks, serialized formats 26 and 29, shared type tree expansion and decoded GameObject/Transform references in both sample scenes per build. All 15 Unity 7 content directory files also opened |

The Unity 2.6.1, 3.0.0 and 3.5.7 samples came from the official Windows
installers. An installer scene or resource may carry an older serialized
editor stamp than the standalone engine in the same package.
[Historical installer links](https://discussions.unity.com/t/early-unity-versions-downloads/927331),
[Unity 2.6.1 download thread](https://discussions.unity.com/t/unity-2-6-1-download-link/430200)

UnityFS 9 stores offsets for individual compressed blocks. Serialized
format 23 introduces length-delimited type trees and format 26 allows
their descendants to come from a shared subtree table. Format 29 adds
data component ownership and prefab metadata. CrySirror bounds those tables
when reading the file. The tests exercise native components and the archive
container. External type tree stores, the leading managed-reference registry
and runtime use of the data component metadata remain open.
[Archive block offsets](https://github.com/Unity-Technologies/UnityDataTools/commit/072105e175e26b5220d50f4d08404cbb52fb13dc),
[Serialized file metadata](https://github.com/Unity-Technologies/UnityDataTools/blob/1eb37f9a9046be34a6a7cc5c2683f8a0a0e7c33a/UnityBinaryFormat/SerializedFileDetector.cs),
[Unity content format](https://github.com/Unity-Technologies/UnityDataTools/blob/1eb37f9a9046be34a6a7cc5c2683f8a0a0e7c33a/Documentation/unity-content-format.md)

The original Unity 1.6.2 examples and the stripped Win32 format-8 MonoScript
record layout came from Dot's historical-runtime handoffs. The latter uses
four aligned strings followed by the editor-script flag. Unity 1.6.x still
requires a verified standalone bootstrap using `mainData`, its original
managed framework and its native script lifecycle.

The 2026-12-20 release run checked the 1.6.2 framework files byte for byte
against the Read-only Editor archive. Both original-framework lifecycle
probes stopped while loading the managed images with `Assembly public key
requires the PublicKey flag`. Their original managed callbacks remain
unverified.

Dot's independent patches now contribute the legacy object and asset
wrappers, math and scene queries, and the 1.6.2 `Main` and enumerable
startup behavior. The early internal-call relays use the current adapter's
binding entry point. The camera, streamed audio, and VFX changes came from
the separate Unity integration handoff. The original patch filenames are
recorded in the port commit.

Set `UNITY_23_INSTALLER_ASSETS` to a directory containing the installer
members under `two`, `three0` and `three` as named in the tests. The
archive test reads the UnityDataTools samples under
`UNITY_DATA_TOOLS_ASSETS`. The 6.x archives are from revision
`072105e175e26b5220d50f4d08404cbb52fb13dc` and the 7000 beta archive is from
revision `1eb37f9a9046be34a6a7cc5c2683f8a0a0e7c33a`. The test names give
the expected archive paths.

```sh
cargo test --release --locked -p crysirror-unity --features legacy-web \
  --lib --test legacy_serialized --test modern_serialized -- --include-ignored
cargo test --release --locked -p crysirror-clr \
  --test legacy_resource_directory -- --include-ignored
```

## Unity 5.3 and 5.4 blob type tables

The reader accepted the original default resources from the 5.3.8f2 and
5.4.6f3 Win64 standalone support packages. The serialized format is 15.
The files carry writer versions 5.3.7f1 and 5.4.4p1 and platform 5 inside
those Win64 packages. Their object tables contain 83 and 66 entries
respectively. Both signed MonoBehaviour type keys resolve to the runtime
class, carry their script IDs, and leave stripped trees absent. The shared
Cube mesh resource resolves by its original path ID and stored name.

Synthetic format-15 and format-16 tests cover signed type keys, indexed
type tables, per-object script indices, and original class identification.
Malformed keys, mismatched class IDs and invalid flags return errors.
The format-16 test uses the authored envelope. The original resource check
is a static validation of the two format-15 files.
[Reference parser at the pinned AssetStudio revision](https://github.com/Perfare/AssetStudio/blob/d158e864b556b5970709c2a52e47944d53aa98a2/AssetStudio/SerializedFile.cs)

### Unity 5.2 Win64 resources

The 5.2.5f1 Win64 Mono player ships 82 built-in resource objects under the
5.2.1p3 writer stamp. The format-15 asset test passed for all three packages. The original 5.2 native
executable selects `mainData` and numbered levels. The 5.3 and 5.4
executables select `globalgamemanagers` and numbered levels.
[Unity release archive](https://unity.com/releases/editor/archive)

### Unity 5.3 and 5.4 Mono startup

Four Release cases passed through the player preparation and update path.
Each used an original Win64 standalone `UnityEngine.dll`, unmodified
Mono 2.0 libraries from the same release, and an authored format-15 scene
and managers. Both profiles passed with their authored type trees enabled
and with the trees omitted. The omitted-tree path admitted GameObject,
Transform, MonoScript and the startup manager layouts. It reconstructed
the script fields from the loaded assembly. The authored BuildSettings
only contains the scene list, which the startup reader validated
separately.

The guest observed the before-scene callback, Awake, OnEnable, the
after-scene callback, Start and Update in that order. The script checked
its serialized field and GameObject identity and read back its modified
Transform position. This validates the scoped startup route and those
native bindings on the authored scene.
