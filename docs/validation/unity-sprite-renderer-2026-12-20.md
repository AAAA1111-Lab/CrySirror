# Unity Mono SpriteRenderer and bounds, 2026-12-20

Dot's typed SpriteRenderer bindings read and update the same tint, flip
axes and sort point used by the host's Simple sprite draw preparation.
The exercised path is the CPU orthographic projection for the original
Linux Mono modules from 2023.2.22f1, 6000.0.85f2 and 6000.7.0f1.

All nine original-wrapper checks passed in the release test binary.
An off-pivot sprite changes draw order when it switches sort point.
Flipping reflects its bounds and projected quad around its pivot while
leaving its Transform and the quad winding intact. Tint reaches the same
vertex colors used by the projected draw packets.

Ten original Linux Mono module sets from 2023.1 and 2023.2 through Unity
6000.7 separately passed the Renderer bounds tests. World overrides stay
fixed when the object moves. Local overrides follow its Transform. Reset
in one space preserves the other space. The test exercises the culling
predicate used by the shared world renderer and confirms that Destroy
retires the override.

The Win64 5.5.6f1 MaterialPropertyBlock test also passed the original
player's 342 observations across typed float, vector and matrix arrays.
The tests exercise array ownership, renderer snapshots and the effect of
scalar updates on those arrays.

## Camera and legacy player tests

The ten Linux module sets also passed the original camera registry,
viewport, target texture, aspect, and matrix wrappers. The tests compare
display and render texture order, aspect reset, projected points and
culling matrices. The render target test verifies the color clear and
target restoration in the shared software path.

Two separate 5.5.6f1 Win64 fixtures reproduce the stock Camera picking and
LightProbeGroup behavior. The latter returns fresh empty arrays, and its
registered setter leaves the player probe data intact.

On this integration the release test binary passed 267 ordinary tests
and 162 targeted runs against the original managed modules and fixtures.

## Physical cameras and canvas state

The physical camera checks cover all ten original Linux profiles, with
gate fit and lens shift feeding projection. The oblique projection leaves
the stored Camera state intact. Frustum corners write through a checked
pin on the exact caller-owned Vector3 array.

CanvasGroup, CanvasRenderer and Canvas sorting pass 18 tests across
2023.2.22f1, 6000.0.85f2 and 6000.7.0f1. The public Runtime fixtures
emit 18 CanvasGroup markers, nine CanvasRenderer markers and 14 Canvas
sorting markers per release. The other tests check the original managed
wrappers, ancestry, draw packets and wrong-target controls using mounted
Linux assets.

The 5.5.6f1 Win64 comparison adds Collider2D.Raycast and ParticleSystem
playback. Ray results retain the caller's unused output slots, and all
124 particle clock samples match the captured stock values bit-for-bit.
These fixtures cover CPU queries, emitter state and particle array
transfer.
