# BGI integrated runtime update, 2026-12-22

## Source and scope

[Upstream changes](https://github.com/xmoezzz/ethornell-rs/compare/011a4495...28c5294b)
span 30 commits. The [source record](../../crates/crysirror-bgi-integrated/SOURCE.json)
tracks 177 files, including 38 updated files and the new WaveMaster decoder.
Both the upstream Git objects and the local files were checked against the
recorded SHA-256 digests. The standalone macOS folder picker, CLI and Android
launcher changes are outside the CrySirror session.

The integrated runtime carries forward the host's private save overlay,
session PCM, logical canvas scaling, H2O text calls and custom BP selection.
The update includes versioned BP signatures, per-window text, title layer
restoration and publisher archive selection.

## Release verification on Apple Silicon macOS

From the workspace root, with an isolated Cargo target directory, LTO off
and 16 release codegen units, run

```sh
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --locked --offline --release -p crysirror-bgi-integrated --lib
cargo test --locked --offline --release -p crysirror-bgi-integrated --lib --features native-gpu,nfs,smb
```

| Features | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: |
| Default host | 1107 | 0 | 16 |
| Host with native-gpu, nfs and smb | 1090 | 0 | 16 |

Feature selection changes the renderer tests compiled into the library.
The counts overlap. Neither run used an installed commercial game, live
network share, physical console or mobile device. The desktop player binary
was not rebuilt.

## Behavior checked

- A synthetic host session selected a tagged system archive, restarted with
  the same language and dropped a pending request from the previous VM.
  An explicitly named archive retained its own resource view.
- A loose `main._bp` failed at first because the session only searched the
  archive index. It now opens through the scoped resource policy with the
  same 16 MiB limit and BP header check as detection. Tests exercised a loose
  file without a system archive, an archive-only entry and a malformed loose
  file that must fail even when an archive contains a valid entry.
- A shortened string pool kept the declared VM module span while parsing only
  the available BP bytes. The launcher check also rejected an inconsistent
  header. Other cases exercised build-specific enumeration results, the
  1.680 extended icon draw flag, message isolation and control-only waits.
- WaveMaster BW codec 2 produced the expected stereo samples through static
  and streaming decode, including a loop seek and a rewind. A malformed code
  table was rejected. This checks PCM data, not speaker playback.
- The scoped-storage unwind test originally failed to compile with network
  support. Its local test policy now has a narrowly scoped unwind assertion
  and the test verifies the injected panic payload and restored scope.
