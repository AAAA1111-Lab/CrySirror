# Naughty Dog / Uncharted 2

[Engine Wiki](../README.md) · Adapter ID: `naughty-dog`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| Uncharted 2: Among Thieves | [Gameplay](../../validation/uncharted2-campaign-acceptance-2026-12-12.md) | New Game reached the train escape and Flynn flashback on BCAS20097. Later checkpoint tests do not establish campaign completion. |
| Uncharted: Drake's Fortune | [Level viewer](../../validation/uncharted1-3-level-viewer-2026-12-17.md) | All level packages decode; `cargo-ship` renders untextured geometry. No scripts. |
| Uncharted 3: Drake's Deception | [Title and script checks](../../validation/uncharted3-front-end-ai-2026-12-18.md) | Campaign menu and early London scripts under development. Full pub combat remains unverified. [Level viewer](../../validation/uncharted1-3-level-viewer-2026-12-17.md) available. |

[Switch water shader checks](../../validation/switch-shaders-2026-12-16.md) cover offline compilation and loading. The [Ryujinx boot smoke](../../validation/switch-uncharted2-title-smoke-2026-12-16.md) passed disc detection and the autosave warning with a controlled font input. A subsequent private build reached the actual fixed temple title camera and presented title frames, including the packaged halo passes. Physical Switch, image parity, and gameplay remain unverified.

## Which installation do I open?

Pass the folder containing `PS3_GAME`, not a single PSARC. The detector checks
for `pakNN.psarc` and `pakNN.txt` in `PS3_GAME/USRDIR/build/main`: `pak19`
(Uncharted), `pak22` (Uncharted 2) or `pak23` (Uncharted 3). `--level NAME`
opens a manifest level in the viewer.

```sh
./target/release/crysirror play "/path/to/disc" --detect-only
./target/release/crysirror play "/path/to/disc" --data-dir "/path/to/test-saves"
```

## What can I verify?

For BCAS20097, a clean New Game replay reached Flynn's flashback after the
first train escape. [P189](../../validation/uncharted2-campaign-acceptance-2026-12-12.md#p189--mid-auto-predicate-and-outgoing-reference-audit-before-edit)
records the inputs, build and results. It does not establish full Chapter 1
or visual parity. A direct checkpoint start is useful for isolating bugs,
but does not verify the route into that checkpoint.

## Implementation and references

- [Adapter guide](../../../crates/crysirror-naughty-dog/README.md)
- [Implementation](../../../crates/crysirror-naughty-dog/src)
- [Installed-game detector](../../../crates/crysirror-launch/src/detect/naughty_dog.rs)

## Validation

- [Uncharted2 campaign acceptance (2026-12-12)](../../validation/uncharted2-campaign-acceptance-2026-12-12.md)
- [SSC/VM module audit (2026-12-16)](../../validation/uncharted2-ssc-module-audit-2026-12-16.md): script bindings, original consumers and offline evidence for UI, loading/cutscenes and interactions.
- [Uncharted 1 and 3 level viewer (2026-12-17)](../../validation/uncharted1-3-level-viewer-2026-12-17.md): per-disc layout, package census, first renders.
