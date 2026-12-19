# Unity 4.0–4.7 Win64 stock geometry (2026-12-20)

The original Windows x64 standalone templates contain the built-in Cube at
PathID 10202 in `Data/Resources/unity default resources`.

| Original Player | Built-in resource producer stamp | Asset metadata |
| --- | --- | --- |
| 4.0.1f2 | 4.0.0b12 | Format 9, target 5 |
| 4.1.5f1 | 4.1.0b3 | Format 9, target 5 |
| 4.2.2f1 | 4.2.0f1 | Format 9, target 5 |
| 4.3.4f1 | 4.3.0b5 | Format 9, target 5 |
| 4.5.5f1 development | 4.5.0f1 | Format 9, target 5 |
| 4.6.9f1 development | 4.6.4p4 | Format 9, target 5 |
| 4.7.2f1 development | 4.6.4p4 | Format 9, target 5 |

The streamed Mesh transfer in 4.0.1f2 places the compression flags immediately
after the submeshes. The 4.1.5f1 and 4.2.2f1 transfers insert `m_Shapes` and
`m_ShapeVertices` before those flags. All three place bind poses after the skin
weights. The original resources contain 9, 9 and 10 rigid stock meshes,
respectively. The 4.3.4f1 and later tested releases use `BlendShapeData` and
bind poses ahead of the compression flags.

The original streamed transfers and Cube bytes agree on the 44-byte submesh
header, uncompressed UInt16 indices, six vertex channels and explicit stream
entries. The packed mesh tail contains five empty float vectors and six empty
integer vectors, followed by center, extent and usage flags. Bounded decoding
preserves the positions, normals, tangents, UV sets, submeshes and bounds in the
shared mesh store. Packed and deformed forms require their own transfer support.
Each release uses its original managed declarations for the direct Mesh and
Renderer calls. Direct Renderer shared material access and single or array
assignment update the same material slots consumed by the world renderer.

The authored fixture compiled against each original managed framework. It
resolved the original Cube through `Resources.GetBuiltinResource`, checked the
24 positions, normals, tangents and both UV sets, 36 indices and half-unit bounds,
and assembled a MeshFilter and MeshRenderer through the original managed API.
The Cube's first triangle uses indices `(0, 1, 2)` in 4.0.1f2 and `(0, 3, 1)`
in 4.1.5f1 and 4.2.2f1.
It assigned and read material slots through the direct original accessors.
CrySirror's regular session presentation submitted a world spawn and uploaded
one GLB containing 24 vertices and 36 indices to the in-memory host. This
validates native scene submission and the data sent to the renderer.

The standard desktop Player also rendered the fixtures for 4.0.1f2, 4.1.5f1
and 4.2.2f1 on Apple M4 Max Metal. Each frame-4 image was 320×240 and had
484 pixels that differed from the blue clear. The center pixel was RGBA
`(170, 185, 216, 255)` in every capture. Each host trace recorded the Stock
Cube world entity, model upload and GPU frame. The desktop fixtures used the
shared material on a MeshRenderer created in managed code. Built-in shaders
and preplaced MeshRenderer objects need separate fixtures.

For 4.0.1f2, 4.1.5f1 and 4.2.2f1, the original managed fixture and a separate
check of every original stock Mesh payload passed for each release. The
4.3.4f1, 4.5.5f1, 4.6.9f1 and 4.7.2f1 managed fixtures passed again, alongside
269 ordinary release tests. The Unity 3.0.0f5 and 3.1.0f4
original stock geometry and public reader fixtures previously passed with
their existing format-8 layouts and nine stock Mesh records.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$release" \
  "$original_managed" "$fixture_dir" --builtin-mesh "$original_stock_resources"
UNITY_4_STOCK_MESH_BOOT="$fixture_dir" cargo test --release --locked \
  -p crysirror-unity --features player,legacy-web --lib \
  original_win64_stock_mesh_reaches_the_world_model_upload -- --ignored --nocapture
UNITY_4_STOCK_MESH_BOOT="$fixture_dir" cargo test --release --locked \
  -p crysirror-unity --features player,legacy-web --lib \
  original_early4_decodes_each_stock_mesh_payload -- --ignored --nocapture
printf '%s\n' 'authored Unity fixture marker' > "$fixture_dir/Fixture.exe"
crysirror play "$fixture_dir/Fixture.exe" --headless --no-audio \
  --frames 4 --data-dir "$scratch_state" --capture "$frame_png"
```
