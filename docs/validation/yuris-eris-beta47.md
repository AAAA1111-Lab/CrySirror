# Firstia ERIS β4.7 loose-source validation

Reference: [Firstia official stable download](https://yu-ris.net/download/),
`yu-ris_0479_014.zip`, labelled 0.479/0.14, release 2021-10-31.
Local package SHA-256:
`75e9e6863eaa41158d7e6af5982bf8e7207521ed3ebdc39c004b8ea853c6c3e8`.

Only loose, unprotected files from the stock `システム` sample are read.
The actual startup file points to ERIS; its authored scenario starts at
`SCENARIO_START`, and its basic illustration is `SAMPLE_BASIC`. The
stock title specifies an 800×600 background. Original executable
playback and comparison against native rendered frames are not measured.

Invoke the opt-in assertion with the original archive already unpacked
locally, including its loose filenames:

```sh
CRYSIRROR_YURIS_REFERENCE='/path/to/システム' \
  cargo test --release --locked -p crysirror-yuris --test official_loose -- --ignored
```

The test targets logo/title, authored main choice -> feature choice ->
basic sample route, exact original dialogue, a shared BGM channel, and
a CrySirror snapshot restored in a new runtime before advancing to the
next authored line. This is not an imported ERIS save or exhaustive
validation of the title's available actions.

On macOS arm64 the scoped route reached the original title art, the
epilogue's first line and a return to title, then the main, feature and
basic nested choice lists. The selected basic scene published its
original first line and the BGM host channel reported playing. The test
wrote a framework snapshot, exited that runtime, then launched a fresh
test process using the same source root to verify restored script
location, visible text and advancement to the following sound-effect
line. This exercised the actual CrySirror Runtime with the new adapter
and release dependency objects; it did not measure an audio device
or run the vendor executable.

The macOS arm64 desktop release was also built with
`cargo build --release --locked --offline -j 10 -p crysirror-desktop --no-default-features --bin crysirror`.
Running `crysirror play <loose-project> --detect-only` selected
`YU-RIS / ERIS (loose source)`, discovered 12 user script files and
declared an 800×600 canvas. Running that player with headless capture
and a keyboard input track produced two visually checked 800×600
frames: the stock title art with its original buttons, and the Basic
sample's `ＢＧＭを再生しました。` dialogue. The title and dialogue PNG
SHA-256 values for this run were
`381abcb0a1e4e9c2f9b3c5277c277ec4011e62d180cf114546428f9c31c23fda` and
`931ef28e76d84716989aaafee96cb0af5839d48da5862a7093da83b7720fb0c9`.
These are CrySirror renderer outputs, not pictures from the original
executable or a pixel-parity comparison.
