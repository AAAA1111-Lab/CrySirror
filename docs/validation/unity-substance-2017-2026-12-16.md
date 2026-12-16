# Unity 2017.4 Substance

## Implementation

The player loads SubstanceArchive (184) by the material's source PPtr and
links ProceduralMaterial (185) to ProceduralTexture (186) by Unity object
identity. The three 2017.4.24f1 built-in layouts come from the same release
tree dump as the other layouts. UnityEngine.CoreModule.dll defines the
internal calls, argument directions, property kinds and loading enums.

The shared [CPU evaluator](../../crates/crysirror-substance/README.md)
accepts an in-memory 7z SBSAR package or a single SBAM program. Named
archives use XML identifiers. Programs without XML use the serialized
input and output UIDs. Unknown wrappers, missing requested output UIDs and
unsupported node diagnostics fail the rebuild. No archive entry is
extracted to the filesystem. The CPU path limits the source to 128 MiB
and expanded node dimensions to 16,777,216 pixels. These are per-item
guards, not a total working-set bound.

Unity publishes top-down RGBA8 to the ordinary texture registry and
invalidates revisions and mip levels. Managed GetPixels32 reads in
bottom-up coordinates. Renderer material instances own separate generated
texture IDs. The CPU backend runs immediate rebuilds synchronously and
uses the task queue for deferred rebuilds. Completion is published by
the player. Queued requests for one material coalesce. Dropping the task
prevents a stale publication even if CPU work has already started.

The [legacy Unity API](https://docs.unity3d.com/es/530/ScriptReference/ProceduralMaterial.html)
documents a millisecond update interval for animated graphs and rebuilding
when a preset is assigned. Preview caching uses per-material evaluator
instances. Cache and DoNothingAndCache use the client's Cache mount for
checksummed generated pixels. A usable serialized hash and stable inputs
are required. Input textures, live edits and time-driven inputs are
excluded from disk writes. A cache record is limited to 64 MiB.

## Evidence boundary

The [prior scan](unity-mono-legacy-bindings-2026-12-15.md) found no
objects of these three classes in the inspected 2017 player. The tests
use original generated data, including an authored four-by-two graph and
a synthetic serialized object table. No game, Adobe engine or Metal
compute backend participates. Retail archive wrapping, input flags,
dynamic visibility expressions beyond scalar comparisons, preset
interchange with Designer, compressed output equivalence, cache quotas,
animated timing and GPU presentation require further comparison.
The binding inventory only checks method dispatch registration.

## Reproduction

Set `UNITY_MODULES_2017`, `UNITY_MODULES_2018` and `UNITY_MODULES_2019` to
the respective original Managed directories and use a fresh matrix directory.
The harness loads framework assemblies only.

```sh
cargo test --release --locked --offline -p crysirror-substance
export UNITY_MATRIX_DIR="$(mktemp -d)"
cargo test --release --locked --offline \
  --config 'profile.release.package.crysirror-unity.codegen-units=32' \
  --config 'profile.release.package.crysirror-unity.opt-level=1' \
  -p crysirror-unity --features player --lib -- \
  substance framework_icall_inventory --include-ignored --nocapture
cargo check --release --locked --offline -p crysirror-desktop
```

The default release run of the first bridge revision passed both
`substance_objects_decode` and `substance_2017_framework_material_roundtrip`.
The latter reads the material's saved texture environment, changes red to
blue through managed SetProceduralColor, inspects a Color32 subrectangle,
cancels a pending rebuild, restores red and checks output survival after
freezing. The CPU evaluator suite passed 4 compact image tests and 37
archive tests including an in-memory 7z containing SBAM and XML. The
unchanged graph reused one node. A changed tint recomputed it and produced
the expected eight RGBA pixels.

## Final run on macOS arm64

The final release test binary used the package overrides above. All five
selected tests passed. In addition to the two bridge cases, the tests
covered checksummed cache records and texture ID reassignment, transactional
preset parsing and scalar visibility, and the installed binding inventory.
The bridge test also checked clone isolation and the regenerated 2×1 mip.
The cache record test exercised the codec in memory. It did not exercise
a cold restart with a writable cache mount.

| Unity modules | Audited declarations | Previously unbound | Now unbound |
| --- | ---: | ---: | ---: |
| 2017.4.24f1 | 6,118 | 48 | 0 |
| 2018.2.21f1 | 6,449 | 0 | 0 |
| 2019.4.9f1 | 7,679 | 0 | 0 |

Eight adjacent material tests passed with the same binary and filter
`native::bind::material:: --include-ignored`, including the 2018 CoreModule
test. Desktop release checking passed after Cargo regenerated the stale
Ren'Py build script and all 143 embedded Python source paths from the current
checkout. The desktop executable was not relinked. No game was launched.
