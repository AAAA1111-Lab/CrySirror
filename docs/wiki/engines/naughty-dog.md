# Naughty Dog / Uncharted 2

[Engine Wiki](../README.md) · Adapter ID: `naughty-dog`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| Uncharted 2: Among Thieves | [Gameplay](../../validation/uncharted2-campaign-acceptance-2026-12-12.md) | New Game reached the train escape and Flynn flashback on BCAS20097. Later checkpoint tests do not establish campaign completion. |

[Switch water shader checks](../../validation/switch-shaders-2026-12-16.md) cover offline compilation and loading. The [Ryujinx boot smoke](../../validation/switch-uncharted2-title-smoke-2026-12-16.md) passed disc detection and the autosave warning with a controlled font input. A subsequent private build reached the actual fixed temple title camera and presented title frames, including the packaged halo passes. Physical Switch, image parity, and gameplay remain unverified.

## Which installation do I open?

Pass the folder containing `PS3_GAME`, not a single PSARC. The detector checks
for `pak22.psarc` and `pak22.txt` in `PS3_GAME/USRDIR/build/main`.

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
