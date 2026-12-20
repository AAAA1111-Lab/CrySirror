# Historical IMGUI focus and recent Mono Camera projection

The Unity 5.5.6f1 Win64 focus methods use signed hot and keyboard control
identifiers. The original method definitions drive a test for assignment,
release, comparison and separate player state. The 5.6.2f1 and 5.6.7f1 Win64
IMGUI container tests replay Dot's original markers through original managed
methods. They exercise nested and repeated containers, control allocation,
color resets, keyboard and hot control, and GUI-depth transitions. Each
player session owns its GUI state.

The recent Camera injection follows the exact Linux Mono method definitions
and uses CrySirror's current Camera and viewport state. Original CIL tests
covered world, screen and viewport conversions, perspective and orthographic
projections, near-plane ray origins, viewport offsets and rejection of the
unverified stereo eye. All ten Release cases passed on 2023.1.22f1,
2023.2.22f1, and Unity 6000.0.85f2, 6000.1.17f1, 6000.2.15f1, 6000.3.30f1,
6000.4.12f1, 6000.5.11f1, 6000.6.12f1 and 6000.7.0f1. Camera and focus tests
use the reference `UNITY_FRAMEWORK_DIR`. The 5.6 tests use
`UNITY_LEGACY_DATA` for the matching original Windows `*_Data` folder.

The 5.6.2f1 and 5.6.7f1 Win64 fixtures also passed the original
`Graphics.SetupVertexLights` and `GL.modelview` wrappers. Each fixture
compares 36 output rows against Dot's original Win64 reference across
point, directional and spot lights and gamma and linear settings. The rows
cover positions, attenuation, directions, colors, ambient state and the
values from cleared light slots. Comparison takes place on the shader
vectors published by the adapter before drawing.
