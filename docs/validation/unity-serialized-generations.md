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
