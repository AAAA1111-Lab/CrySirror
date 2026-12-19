# Unity 5.0–5.6 Win64 stock geometry (2026-12-20)

Each original Win64 standalone template supplies 13 built-in meshes in
`Data/Resources/unity default resources`. The file uses little-endian format
15 through Unity 5.4, format 17 in Unity 5.5 and 5.6, and resource target 5.
Its writer stamp is independent of the Player
version and of the Win64 target 19 in scene files.

| Original Player | Resource writer |
| --- | --- |
| 5.0.4f1 | 5.0.1p3 |
| 5.1.5f1 | 5.1.0b5 |
| 5.2.5f1 | 5.2.1p3 |
| 5.3.8f2 | 5.3.7f1 |
| 5.4.6f3 | 5.4.4p1 |
| 5.5.6f1 | 5.5.0p3 |
| 5.6.2f1 | 5.6.1p1 |
| 5.6.7f1 | 5.6.4p1 |

The original 5.2 streamed transfer and the eight resource files agree on the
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
readers, and the 5.4–5.6 managed readers invoke their channel and one-argument
native functions. The fixture assembled the MeshFilter and MeshRenderer and
tested material assignments through the original Renderer accessors.

All eight cases decoded the 13 original Mesh records. Regular session
presentation submitted a world spawn and uploaded a GLB with 24 vertices and
36 indices to a recording host. This covers the rigid geometry, the managed
readers and material slots, and the model data sent to the renderer. The four
Unity 4 stock geometry regressions and 267 ordinary release tests also passed.

All eight profiles also passed four frames through the desktop player's
offscreen Apple M4 Max Metal renderer. Every trace recorded a model upload
and GPU frame. The 5.0–5.2 captures were 320×240, with 484 Cube and edge pixels
against a clear of `(0, 0, 255, 255)`. The 5.3–5.6 captures were 1280×720,
with 4,356 Cube and edge pixels against a clear of `(48, 77, 120, 255)`.
All eight center pixels were RGBA `(170, 185, 216, 255)`. The fixtures render
dynamically assembled objects through the shared renderer's material.
Stock shader execution and placed MeshRenderer assets remain unverified.
The 5.5.6f1 fixture uses the same release's original
`Editor/Data/Mono/lib/mono/2.0` framework and the Win64 standalone UnityEngine.

```sh
format=15  # Use 17 for 5.5 and 5.6.
python3 crates/crysirror-unity/tools/lifecycle_smoke/lifecycle_smoke.py \
  --version "$release" --format "$format" --build-target 19 --managed "$original_managed" \
  --stock-resources "$original_stock_resources" --out "$fixture_dir"
UNITY_5_STOCK_MESH_BOOT="$fixture_dir" cargo test --release --locked \
  -p crysirror-unity --features player,legacy-web --lib \
  "original_format${format}_stock_mesh_reaches_the_world_model_upload" -- --ignored --nocapture
crysirror play "$fixture_dir/CrySirrorLifecycleSmoke.exe" --headless --no-audio \
  --frames 4 --data-dir "$scratch_state" --capture "$frame_png"
```
