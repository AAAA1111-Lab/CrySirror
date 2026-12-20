# Historical Unity Camera coordinate calls

## Original profiles

Dot's Win32 camera handoff covered the public coordinate and ray calls in
the original 3.0.0f5 and 3.1.0f4 Mono players. The same managed value-return
entrypoints occur in the original 3.5.7f6 Win64 player and the 4.7.2f1 Win64
development player. Both Win64 players query the screen manager for
`GetScreenWidth` and `GetScreenHeight`.

The original Win64 viewport conversion helpers are at `0x14007b130`
for 3.5.7f6 and `0x14006c1c0` for 4.7.2f1. The 3.5 helper rounds
pixel extents directly. The 4.7 helper rounds the far edge before
subtracting the rounded origin. The pure screen/viewport conversions
retain the fractional rectangle in both releases.

## Implementation

The adapter checks the managed module and relay signatures, then reuses
Dot's old camera calculations over CrySirror's view and projection state.
It preserves the separate fractional and whole-pixel calculations, near
plane ray origins, and the historical fallback for a degenerate viewport.
The verified 4.7 managed oblique projection relay uses the shared
projection calculation. Device-dependent and multiple-display behavior
remain outside these tests.

## Compilation and behavior

Generate the fixture with the original framework matching one of
`3.0.0f5`, `3.1.0f4`, `3.5.7f6` or `4.7.2f1`. The 4.7 fixture uses
the Win64 development module. Use a fresh output directory and make
`mcs` available.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_LEGACY_CAMERA_BOOT"
export UNITY_LEGACY_CAMERA_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_historical_cameras_use_public_projection_methods -- --ignored --nocapture --test-threads=1
```

All four Release runs passed through the original public Mono methods.
The fixture checks full screen dimensions with a reduced viewport,
six coordinate calls, two near-plane rays, fractional projection and
unprojection, and a degenerate viewport. The 4.7 run also verifies the
oblique near-plane clip result.

Dispatch candidates increased by ten in 3.5.7f6 and eleven in 4.7.2f1.
The 3.5.7f6 matrix has 1,549 candidates and 620 unbound declarations.
The 4.7.2f1 matrix has 2,273 candidates and 780 unbound declarations.
The full local library run had 251 passes and one pre-existing UNet wrapper
test failure, reproduced against the preceding commit.
