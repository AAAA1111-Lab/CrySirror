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
