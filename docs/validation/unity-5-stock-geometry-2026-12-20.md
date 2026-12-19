# Unity 5.0–5.4 Win64 stock geometry (2026-12-20)

Each original Win64 standalone template supplies 13 built-in meshes in
`Data/Resources/unity default resources`. The file uses little-endian format
15 and resource target 5. Its writer stamp is independent of the Player
version and of the Win64 target 19 in scene files.

| Original Player | Resource writer |
| --- | --- |
| 5.0.4f1 | 5.0.1p3 |
| 5.1.5f1 | 5.1.0b5 |
| 5.2.5f1 | 5.2.1p3 |
| 5.3.8f2 | 5.3.7f1 |
| 5.4.6f3 | 5.4.4p1 |

The original 5.2 streamed transfer and the five resource files agree on the
44-byte submesh header, UInt16 indices, four mesh flags and eight vertex
channels. The channel table describes the stream stride. Tangents occupy
channel 7. Five packed float vectors, five packed integer vectors and the UV
information word precede the local bounds, mesh usage and baked collision
blobs. The rigid mesh path bounds these reads and retains the decoded data in
the shared mesh store.

The authored C# fixture compiled against each exact original managed framework.
It resolved Cube at PathID 10202 through `Resources.GetBuiltinResource`, read
24 vertices, normals, tangents and both UV sets, 36 indices and half-unit
bounds, and verified its original index order. Unity 5.0–5.3 use direct Mesh
readers, and the 5.4.6f3 managed readers invoke their channel and single-index
native functions. The fixture assembled the MeshFilter and MeshRenderer and
tested material assignments through the original Renderer accessors.

All five cases decoded the 13 original Mesh records. Regular session
presentation submitted a world spawn and uploaded a GLB with 24 vertices and
36 indices to a recording host. This covers the rigid geometry, the managed
readers and material slots, and the model data sent to the renderer. The
fixture uses a dynamically assembled object and material. GPU raster output,
built-in shader execution and authored MeshRenderer serialization require
separate validation. The four Unity 4 stock geometry regressions and 267
ordinary release tests also passed.

```sh
python3 crates/crysirror-unity/tools/lifecycle_smoke/lifecycle_smoke.py \
  --version "$release" --format 15 --build-target 19 --managed "$original_managed" \
  --stock-resources "$original_stock_resources" --out "$fixture_dir"
UNITY_5_STOCK_MESH_BOOT="$fixture_dir" cargo test --release --locked \
  -p crysirror-unity --features player,legacy-web --lib \
  original_format15_stock_mesh_reaches_the_world_model_upload -- --ignored --nocapture
```
