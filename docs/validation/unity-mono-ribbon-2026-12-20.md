# Unity Mono LineRenderer and TrailRenderer, 2026-12-20

Dot’s manual ribbon and endpoint-property ports use the original Linux x64
standalone Mono Core module identities from 2023.2.22f1, 6000.0.85f2 and
6000.7.0f1. CrySirror requires a mounted Player of the same target and
checks the managed type and world ownership of the renderer, destination
Mesh and Camera. The destination is a runtime-owned mesh.

Both renderers use the shared CPU mesh bake. A line can simplify its
points, bake in world or local space and tile by world length. A trail can
add, update, read and clear explicit points in insertion order. The width
and color endpoint properties update the same serialized curve and gradient
that the bake samples. Curve key times and intermediate values survive an
endpoint edit. Color endpoints use the original LDR quantization.

The exact CIL fixtures check simplification, view-dependent facing,
lighting channels, world-space UV distances and empty rebakes. The tests
also cover out-of-range indices, stale receivers, unrelated Worlds and
malformed references. All 12 release cases passed across the three profiles.
The mounted inventory matched all 44 Line/Trail declarations per profile
by original module identity and MethodDef token.
The two public Player cases per profile exercise typed scene Cameras through
the mounted native session. Startup uses that session's Camera path when
a type tree is available. Automatic trail emission and expiry, history-based
texture mode, and detached managed curve and gradient objects remain outside
the implemented behavior.

```sh
UNITY_MONO_RIBBON_FIXTURE="$ribbon_fixture" \
UNITY_MONO_RIBBON_FIELDS_FIXTURE="$endpoint_fixture" \
  cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib \
  unity_mono_ribbon -- --ignored --nocapture --test-threads=1
```

Each fixture root contains the authored `1/Smoke_Data` scene and the
matching unmodified original Unity managed modules. Dot’s original
registrar and managed wrapper comparisons were made against the three
official standalone Players. These tests call the original managed wrappers
and inspect the resulting CrySirror CPU mesh data.
