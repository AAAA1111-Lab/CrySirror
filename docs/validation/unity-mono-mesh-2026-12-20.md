# Recent Mono Mesh access, ownership, and retained geometry

Dot's typed Mesh routes delegate to CrySirror's retained geometry. The ten
verified Linux Mono releases cover 2023.1.22f1, 2023.2.22f1, 6000.0.85f2,
6000.1.17f1, 6000.2.15f1, 6000.3.30f1, 6000.4.12f1, 6000.5.11f1,
6000.6.12f1 and 6000.7.0f1. Entry points check original method definitions
and require guest-owned backing for borrowed spans.

Fifty focused Release tests passed using the original managed wrappers.
They checked public vertex arrays and typed channels, whole-mesh index
updates with validation and bounds calculation, returned triangle array
ownership and retirement, and `MarkDynamic` and `UploadMeshData` behavior.
Making a Mesh inaccessible to scripts keeps its renderer geometry. The
access flag belongs to the Mesh instance and survives replacing the geometry
of that instance. Retiring the Mesh removes the flag and its buffers.
The regular Release suite passed 265 tests in the same build.

Set `UNITY_FRAMEWORK_DIR` and `UNITY_FRAMEWORK_VERSION` to an original
player profile before running the ignored tests in `native::bind::mesh`.

## Scalar submesh metadata

Ten additional Release cases called the stock managed wrappers on the
same Linux profiles. Dot's bindings read submesh count, topology, base
vertex and index extents from the retained geometry. Resizing updates
the renderer's descriptor range and existing buffer layout. The fixture
covers the public invalid-index behavior and the native base LOD shape.
