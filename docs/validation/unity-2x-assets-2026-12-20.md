# Original Unity 2.x geometry and Island scenes (2026-12-20)

The original Unity 2.1.0f5 Mac, Unity 2.5.1 Win32 and Unity 2.6.1 Win32
packages each supply an Island scene with 4,802 serialized objects, 777 GameObjects and 87 external
references. Their format-6 editor data resolves the `Graphics` MeshFilter
against the same built-in mesh, PathID 10205. These are scenes and referenced
assets from the publishers' original Editor packages. The static import uses
their serialized hierarchy and meshes without executing Unity or game code.
[Unity 2.1.0 publisher archive](https://download.unity3d.com/download_unity/unity-2.1.0.dmg), [Unity 2.5.1 publisher archive](https://download.unity3d.com/download_unity/UnitySetup-2.5.1.exe)

| Original package | `Graphics` GameObject | MeshFilter | Objects in each stock resource file |
| --- | --- | --- | --- |
| 2.1.0f5 Mac | 69 | 72 | 121 |
| 2.5.1 Win32 | 4748 | 4751 | 126 |
| 2.6.1 Win32 | 4748 | 4751 | 129 |

For each package the nine original stock meshes decoded from both little-endian
and big-endian resource files. Their oriented strip indices, vertex counts,
normals, tangents and primary UVs passed through the same retained mesh data.
The 2.1 and 2.5 `Graphics` mesh has 394 vertices and 636 triangles. Its
triangle order matches the original Unity 2.0.0f6 Mac format-5 reference
test. The 2.6.1 package supplies the same Island scene bytes as 2.5.1 and
updated imported meshes. Its referenced `Graphics` mesh has 409 vertices
and 670 triangles. The 2.6.1 Mesh type tree retains the format-6 index and
skin data and supplies separate normal and tangent arrays with the new
compressed-mesh record. The original project's 45 referenced or embedded
Mesh assets use uncompressed geometry.
[Unity 2.6.1 publisher archive](https://download.unity3d.com/download_unity/UnitySetup-2.6.1.exe)

The public asset importer exported 163 renderers, 16 materials and 15 textures
in one GLB from each of the three Island projects with zero importer errors. The 2.1.0f5
Seagull stores its 11 inverse bind matrices on the renderer. The 2.5.1 project
stores those matrices on the mesh. Both exports included joint and weight
attributes. The 2.5.1 Footbridge exported two separate triangle primitives,
and its helicopter body carried 950 packed vertex colors. Its original
VertexLit material computes the primary texture-combiner color using lighting,
and the mesh reached the shared geometry pipeline with its source colors
decoded. The importer maps material data to the shared world renderer.
[Unity's fixed-function lighting reference](https://docs.unity3d.com/es/530/Manual/SL-Material.html)

The unchanged managed domain loader rejected the extracted original
`mscorlib.dll` for 2.0.0f6 Mac, 2.1.0f5 Mac and 2.5.1 Win32 with
`Assembly public key requires the PublicKey flag`. Validation for these
three releases covers static asset and scene import. An original managed
Player frame has not been established.

```sh
cargo build --release --locked -p crysirror-unity --features legacy-web --bin crysirror-unity-assets
crysirror-unity-assets scene "$project/Assets/Islands.unity" "$output" --asset-root "$project"
UNITY_20_SOURCE="$original_20" UNITY_21_INSTALLER_EXTRACT="$original_21" \
  UNITY_25_INSTALLER_EXTRACT="$original_25" UNITY_26_INSTALLER_EXTRACT="$original_26" \
  cargo test --release --locked \
  -p crysirror-unity --features player,legacy-web --lib original_unity_2 -- --ignored --nocapture
```

The 2.0 input has `reference/Islands.unity` and `runtime/unity default resources`.
The 2.1 test uses the extracted Unity archive under `original/` and the Examples
archive under `example/`. The 2.5 and 2.6 tests open the unmodified Editor
archive layout with the full Island Demo project and both Player resource files.
