# Standalone YU-RIS 0.276 loose YST profile

This is a distinct native adapter for standalone YST, not another ERIS profile.
The launcher requires a root-level `config/projectconfig.txt` containing a
recognized `SYSTEMMODE` canvas declaration and original
`script/system.yst` with a `SYSTEM_START` label. It restricts discovery to
bounded loose `.yst` paths inside the source root. The VM loads original CP932
source, follows the authored labels and control flow, and delegates raster
assets, text, visibility, transforms and clipping to CrySirror's shared layers.
It does not run a Windows executable or a vendor interpreter.

## Reference

Firstia’s [official 0.276 YST demo bundle](https://yu-ris.net/download/) is
external and is not redistributed. The developer release advertises MD5
`7E7649A5E78FEA50F3FE5369BC1B9FE4`. Use the original unpacked `sample_005`
directory for the scale/rotation test. No executable or packed assets needed.

```sh
CRYSIRROR_YST_0276_REFERENCE=/path/to/sample_005 \
  cargo test --locked --release -p crysirror-yuris --test official_yst \
    -- --ignored --exact official_standalone_scale_rotate_and_halt
```

The release Runtime check passed on macOS arm64 (December 21, 2026):
the original Japanese first page remained until input, its second page
advanced into the 150-iteration scale loop, and the same script continued
through rotation, opacity, the interpolated benchmark text and its authored
`END[]`. Host layer admission resolved the sample's original JPEG. This
validates one route and not the other ten demos; it is not a pixel-parity
comparison with original YU-RIS.

The profile does not implement general native YST: original save/snapshot
formats, custom text macros, arbitrary string or array opcodes, concurrent
tasks, movie/Flash or native cursor/window behavior are out of scope. The
supported text path uses the project's default font and a host-owned advance
wait; native glyph pacing and original Win32 text-layout parity are unverified.
Script frame waits use the CrySirror simulation clock. Benchmark timings are
not comparable to the original Windows measurements. Unsupported executed
commands and unsupported project options fail visibly. Recognition alone is
not run compatibility.

## Original bundle sweep and actual Metal captures

December 21, 2026, macOS Apple M4 Max, CrySirror release desktop player from
the first standalone implementation (`9e67ecc5`, before pointer support).
The bounded no-input probes each requested 45 frames. Recognition is only
bootstrap admission. Those that returned an error did not write a successful
frame capture.

| Demo | Detected | 45-frame no-input result |
| --- | --- | --- |
| 001 | Yes | Unimplemented conditional `ELSE[expr]` chain, source link |
| 002 | Yes | Inline assignment and same-line block terminator not separated, source link |
| 003 | Yes | `G_INT` indexed-array declaration |
| 004 | Yes | `G_STR` declaration |
| 005 | Yes | Original first page rendered, then waiting for advance |
| 006 | Yes | `FONT[NAME=...]` not handled by this initial build |
| 007 | Yes | Inline assignment and same-line block terminator not separated, source link |
| 008 | Yes | `INT` indexed-array declaration |
| 009 | Yes | Native `FLASH` command not implemented; no SWF shipped in this demo |
| 010 | No | `RX=0 RY=0` requests monitor-sized startup; no such native profile yet |
| 011 | Yes | Native `FLASH` command not implemented |

Separate `crysirror play --headless --input-track ... --capture ...` runs of
005 produced five 640 × 480 images on the Metal backend. The original first
text page is visible at frame 90; scale frames 155 and 175 differ at 102,934
RGB pixels, and rotation frames 380 and 400 differ at 73,591 RGB pixels inside
the 320 × 240 clip at (160, 100). The differences establish native animated
output, not parity with an original Windows rendering.

## Standalone drag route

A second release Runtime check passed on the original `sample_006`. It
starts at the original YST text and image, opens the project's own PNG,
and exercises its drag loop without rewriting that script. A press on the
image's transparent corner does not acquire a drag, even after the pointer
moves to an opaque pixel while still held. A fresh press at (50, 50),
movement to (90, 80), and release left the shared image layer at
(40, 30) with its original 240 × 180 extent. Moving the pointer afterward
does not move the layer. The test reads already-decoded alpha via a scoped
CrySirror resource job, not screen capture or placeholder collision geometry.
The uninstalled author-selected Windows font leaves the fallback face active.

```sh
CRYSIRROR_YST_0276_REFERENCE=/path/to/sample_005 \
CRYSIRROR_YST_0276_DRAG_REFERENCE=/path/to/sample_006 \
  cargo test --locked --release -p crysirror-yuris --test official_yst -- --ignored
```

Both expected original routes passed in the same release Runtime suite.

The desktop release build at `ccf8d447` was separately launched on Apple
M4 Max/Metal with the original 006 demo and a replayed pointer timeline.
Four 640 × 480 captures show the transparent press matching the initial
frame, the opaque drag shifting the layer to (40, 30), and the release
frame matching the dragged frame after pointer motion. Layer dimensions
remained 240 × 180 and both pairwise visual equality checks were exact RGB
equality. This is native pointer/alpha/render evidence, not a Windows
pixel-parity comparison.

## Same-line statements in the other original demos

The original 002 and 007 scripts now pass source linking and execute their
boot instructions. The tokenizer separates a scalar or string assignment
from the following native command, including semicolon-separated assignments
and trailing `IFEND[]`, without confusing quoted text or array subscripts.
This does not add string or array execution. In the untouched originals,
002 now stops explicitly at `MENU` in `sub_menubar.yst`; 007 stops at
`TASK` in `sample.yst`. Neither demo is runnable beyond those frontiers.

Set `CRYSIRROR_YST_0276_BUNDLE` to the full official demo directory for the
frontier test. With all three fixture variables set, the release Runtime
suite passed 3/3: the two completed interaction tests and the single
expected-failure frontier test covering both 002 and 007. The release
unit suite passed 13/13, including the new tokenizer test.
