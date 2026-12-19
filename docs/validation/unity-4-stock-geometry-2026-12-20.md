# Unity 4.3–4.7 Win64 stock geometry (2026-12-20)

The Windows x64 Unity 4.3.4f1 standalone template and Windows x64 development
templates from 4.5.5f1, 4.6.9f1 and 4.7.2f1 have the same stripped rigid Mesh
transfer used by the built-in Cube. The four original template archives store
it at PathID 10202 in `Data/Resources/unity default resources`.

| Original Player | Built-in resource producer stamp | Asset metadata |
| --- | --- | --- |
| 4.3.4f1 | 4.3.0b5 | Format 9, target 5 |
| 4.5.5f1 development | 4.5.0f1 | Format 9, target 5 |
| 4.6.9f1 development | 4.6.4p4 | Format 9, target 5 |
| 4.7.2f1 development | 4.6.4p4 | Format 9, target 5 |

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
It assigned and read material slots through the direct original accessors.
CrySirror's regular session presentation submitted a world spawn and uploaded
one GLB containing 24 vertices and 36 indices to the in-memory host. This
validates native scene submission and the data sent to the renderer. GPU output,
preplaced MeshRenderer objects and built-in shader execution need separate fixtures.

All four original fixture runs and 265 ordinary release tests passed. The
Unity 3.0.0f5 and 3.1.0f4 original stock geometry and public reader fixtures
also passed with their existing format-8 layouts and nine stock Mesh records.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$release" \
  "$original_managed" "$fixture_dir" --builtin-mesh "$original_stock_resources"
UNITY_4_STOCK_MESH_BOOT="$fixture_dir" cargo test --release --locked \
  -p crysirror-unity --features player,legacy-web --lib \
  original_win64_stock_mesh_reaches_the_world_model_upload -- --ignored --nocapture
```
