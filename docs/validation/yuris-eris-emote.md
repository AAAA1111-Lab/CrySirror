# ERIS E-mote bridge

ERIS stand commands now use CrySirror's existing Eluna player and shared
layer/texture services. The PSB path checks the plaintext envelope before
opening a model, uses no key, and does not run or ship vendor DLLs or assets.
The flag check is only a prefilter; a successful keyless parse is required.

The sample model in the official β4.8 0.495 / ERIS 0.32 distribution did
**not** pass that gate: although the header flag was clear, the existing
keyless Eluna reader reported that the PSB requires a key. No protected
asset work was carried out. No stock E-mote animation, voice lip-sync,
pixel parity, or E-mote title compatibility is reported as verified.

Code adds stand command queues, normal and weighted difference timeline
controls, and the authored voice-to-actor channel mapping. Flat stand
placement and X camera motion do not claim parity with ERIS's `MATH3D`
projection. Saves during live stand playback are explicitly unsupported.
Loose PSB model support is independent of the missing YBN/YPF formats.

## Independent author-created model

The release integration suite generates a **new**, explicitly plaintext
32×32 PSB tile with two authored timelines. It is not a modified vendor
model or a replacement asset in the stock sample. Run:

```sh
cargo test --release --locked -p crysirror-yuris --test authored_emote
```

On macOS Apple M4 Max, the release desktop `crysirror play` also consumed
a separate loose authored tile project via ordinary game detection. A
Metal capture at frame 620 showed the idle tile at x=400–495 and y=270–365.
At frame 666 the pressed-key script had started `handmade-motion`; its
weight was 1 and the tile occupied x=535–630 with the same y range. Both
captures are 800×600 with 9,216 matching tile-color pixels. This desktop
check covers motion playback only; the normal-stop hold control was added
after that desktop build.

The same release desktop build still reached the unaffected original
loose title in β3, β4.5, β4.7, and β4.8. Those four title checks did not
enter E-mote content.

The final release Runtime suite passed all **3** independent tests: named
timeline movement and held pose, weighted difference fade up to 3 and stop,
positive PCM-meter-driven mesh deformation followed by return to neutral,
and rejection of a deliberately flagged model before layer publication.
The Metal capture pair was produced by executable SHA-256
`152a7e62ea2b4ac2bc94b1eb0886ab67a201e62fac922f6e891e69efa637cef0`.
