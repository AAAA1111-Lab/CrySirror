# BGI and Siglus synchronization, 2026-12-12

## Source and behavior

Compared the two upstream main branches with the previous integrated source
records. The 176 BGI and 193 Siglus original file hashes match blobs at the
new revisions. The local BGI hashes were checked separately after adapting
the desktop font session and storage tests.

- [BGI](https://github.com/xmoezzz/ethornell-rs/compare/904a7296...011a4495)
  updates 24 runtime files including the new config reader. Confirmed native
  profiles take precedence over an explicitly selected BP API set. The
  configured API must fit the bootstrap and game modules. Version evidence
  controls the result layout of `getchar`. Sound attenuation uses whole dB
  before conversion to amplitude. The integrated desktop session owns its
  fallback font cache even when the standalone window feature is off.
- The first BGI test run found one incompatible assumption. CrySirror routes
  primary-root writes to a private overlay. An absent `story.arc` in that
  overlay does not block a probe by name alone. The regression now places a
  real file there and verifies its contents survive the rejected probe.
  Tests exercise the Unix implementation and the handle-relative backend
  used on Windows. The latter runs against macOS filesystem semantics here.
- [Siglus](https://github.com/xmoezzz/siglus_rs/compare/739cd34d...04deac34)
  has no changes to the 193 integrated files. The upstream iOS storyboard
  targets its own launcher. The Apple host retains its generated launch screen.
  The RealLive changes from the same repository are in `crysirror-reallive`.
  Both blocking and polled selection track child identity. Parent order,
  child slot, clipping, scaling and the normal animation frame determine the
  hit region. The shared image transform computes the projected bounds.

## Release results on Apple Silicon macOS

| Target | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| BGI integrated library | 1080 | 0 | 16 |
| RealLive library | 58 | 0 | 0 |
| Siglus integrated library | 362 | 0 | 6 |
| Siglus scene-only bootstrap | 1 | 0 | 0 |

BGI also compiled with native GPU, NFS and SMB enabled. Its desktop font
test rasterized missing Chinese choice glyphs using an installed fallback
and checked their advance against measurement. RealLive tests covered
blocking and polled child selection, cancel, parent clips, z order, removed
objects and hit edges of a scaled sprite projected onto engine layers.

The initial Siglus library run exposed 16 failures. Thirteen tests assumed
the upstream bundled font was present. The harness now uses a local CJK
face, with a synthetic cmap for missing-glyph cases, and exercises the host
shared-font path. That path now records the OS/2 typographic ascent. The
other failures covered a digit-prefixed DirectX text identifier and two
streaming sound shutdown cases. The pull backend processes the queued stop
on teardown. Both restart and drop tests observed the original source's
reference count return to one without a subsequent device callback.

## Reproduction

The Siglus tests search platform CJK fonts by default. Set
`CRYSIRROR_SIGLUS_TEST_FONT` to an installed TTF, OTF or TTC with CJK
coverage and typographic ascent if necessary. No font is bundled.

```sh
cargo test --locked --offline --release -p crysirror-bgi-integrated --lib
cargo test --locked --offline --release -p crysirror-reallive -p crysirror-siglus-integrated --lib --test scene_only_bootstrap
cargo check --locked --offline --release -p crysirror-bgi-integrated --features native-gpu,nfs,smb
```

These are targeted macOS checks. They do not validate retail gameplay,
hardware audio, live shares, GPU presentation, Windows or mobile devices.
