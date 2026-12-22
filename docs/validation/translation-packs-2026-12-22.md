# Siglus and Malie translation packs

The loaders in `crysirror-translation` adapt the pack conventions from
[SpellingDragon's PR #92](https://github.com/xmoezzz/CrySirror/pull/92).
The host supplies scoped readers. Siglus retains the base scene for bootstrap
and uses the active scene for playback. Malie mounts validated LIBP overlays
through the existing archive provider. See [Siglus](../wiki/engines/siglus.md)
and [Malie](../wiki/engines/malie.md) for placement.

## Release verification on macOS

```sh
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
cargo test --locked --offline --release --lib --no-fail-fast \
  -p crysirror-translation -p crysirror-launch -p crysirror-siglus-integrated \
  --features crysirror-siglus-integrated/nfs,crysirror-siglus-integrated/smb
```

The build linked and all 21 new tests passed. The translation crate passed 11
tests, launch passed 55 with 2 ignored, and Siglus passed 393 with 6 ignored.

Synthetic scene packs exercised translated Japanese text via the Siglus
scene reader, index bounds, case handling, append selection, legacy Data
folders, missing originals, malformed overlays and out-of-root symlinks.
The Malie harness read the original and two successive translations through
DiskVfs, then read a file supplied only by the base archive. The remote
tests used in-memory storage through the provider interfaces. This run
did not connect to live shares or run commercial games.
