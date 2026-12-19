# Recent Unity Mono index buffers, 2026-12-20

## Index buffers and single descriptors

Dot's Linux Mono registrations use the original typed signatures for index
format, managed arrays or spans, tracked NativeArray storage, and submesh
descriptors. The adapter keeps the uploaded index data and its published
submeshes under the same mesh. Resizing the descriptor table preserves
explicitly staged indices. Configuring a different format clears the buffer.

The release test binary ran the public managed wrappers from 2023.1.22f1,
2023.2.22f1, and one original module set from each of Unity 6000.0 through
6000.7. All ten cases wrote UInt16 and UInt32 data through a managed array and
a Persistent NativeArray, resized the descriptor table, and checked the two
published triangles and their first and base vertices. They also rejected
width mismatches, invalid ranges, and released allocations before editing
the mesh. This validation covers default flags and CPU triangle descriptors.

Run the ignored `original_mesh_index_buffer_publishes_two_real_submeshes`
test with `UNITY_FRAMEWORK_VERSION` and `UNITY_FRAMEWORK_DIR` set to the
matching original standalone modules.
