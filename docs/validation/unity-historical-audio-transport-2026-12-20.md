# Historical Unity AudioSource transport

## Original behavior

Dot’s Win32 cursor and primary-voice handoffs cover Unity 3.0.0f5 and
3.1.0f4. They trace the original managed `Play()` relay to `Play(ulong)`
and the native channel calls for `time`, `timeSamples`, `pan`, `panLevel`
and `isPlaying`.

The 3.5.7f6 Win64 and 4.7.2f1 Win64 development modules expose the same
cursor and pan signatures. Their standalone native Player code uses a
cached PCM frame before allocating a primary channel. Live sample and
time calls use FMOD’s PCM and millisecond units, respectively. The Win64
seconds setters round the seconds-to-milliseconds multiplication as a
single. 4.7 also updates its cached frame during an active seek and
provides a direct native `Stop()`. The 3.x managed Stop relays to its
static native helper.

Both Win64 AudioSource curve transfers use four-float keys and two
infinity values. 4.7 adds Listener and Reverb bypass flags to the source,
and its AudioListener transfers only the inherited Behaviour fields.
Its AudioClip transfer uses the same inline format-9 layout as 3.5 for
stream modes 0 and 1.

## Implementation

The historical AudioSource uses scoped host mixer channels and reports
their PCM positions. Seeks preserve the live primary channel, including
its paused state. The managed `isPlaying` query reads the primary source
state independently of one-shots. The native pan methods preserve the
original clamping and first-key behavior.

Win64 PCM16 WAV and Vorbis remain encoded until the shared audio
decoder opens them. The exact format-9 parser validates its profile,
field widths and inline byte bounds. Stream mode 2, the 4.7 audio
capture paths and original hardware scheduling have separate behavior
that this fixture does not exercise.

## Release verification

Dot’s archived fixture sources are under
`3x-audio-cursors/handoff` and `3x-primary-voice/handoff`. Supply each
locally authored original-version fixture with `UNITY_3_FORMAT8_BOOT`.
The archived tests exercise original managed calls, publisher WAV/Ogg,
hard pan, mute, pitch, pause/resume, live sample and millisecond seeks,
loop wrap, primary EOF, scene release and quit through the production
CPU mixer.

The Win64 fixture generates a 48 kHz PCM clip and checks the stock pan
curve, one-shot sound, primary-only status, a retained same-channel pause
and seek, and the different cold cursor after Stop. The host mixer runs
at a fixed application time.

```sh
python3 crates/crysirror-unity/tests/fixtures/legacy3/fixture.py "$UNITY_LEGACY_RELEASE" "$UNITY_LEGACY_MANAGED" "$UNITY_LEGACY_WIN64_CURSOR_BOOT" --audio-cursors
export UNITY_LEGACY_WIN64_CURSOR_BOOT
cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib original_win64_audio_cursor_ -- --ignored --nocapture --test-threads=1
```

The Release suite passed 256 ordinary tests. The two Win32 transport and
pan tests plus the primary-voice test passed for each original module.
The Win64 test passed on both original modules with in-place seeks to
6576 and 13021 frames. Restart after Stop used frame 10037 on 3.5 and
13021 on 4.7. The existing 3.5 inline PCM and 4.7 two-scene bootstrap
regressions also passed.
