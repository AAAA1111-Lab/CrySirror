# Audio sample providers and game-domain callbacks

The 2018.2.21f1 and 2019.4.9f1 AudioModule IL declares a provider ID
(UInt32), channel count (UInt16), sample rate (UInt32) and a static
consume delegate taking an ID, an interleaved float buffer and a frame
count. The constructor obtains this delegate through Marshal. The
native event delegate receives user data, provider ID and a count.
Lookup returns the registered managed instance while it is attached.
2018.2 supplies 18 internal calls and detaches on disposal. 2019.4 adds
Create, QueueSampleFrames and Remove. The managed 2019.4 Dispose removes
the provider only when it has no owner. The VideoModule extension checks
the track and output mode before looking up a provider. No equivalent
AudioSampleProvider class was counted in 2017.4.24f1.

The [free-frame threshold](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Experimental.Audio.AudioSampleProvider-freeSampleFrameCountLowThreshold.html)
uses remaining capacity. The [padding flag](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Experimental.Audio.AudioSampleProvider-enableSilencePadding.html)
determines whether a short read clears the unwritten suffix.
[Overflow notifications](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Experimental.Audio.AudioSampleProvider-sampleFramesOverflow.html)
are independent of managed availability notifications.

The embedding ABI exchanges opaque handles. An embedded program cannot
supply a machine address. Explicit native consumers retain managed
delegates until removal. Host callback registrations belong to the CLR
domain. Standalone .NET retains its original native interop policy.

## Video and mixer implementation

VideoPlayer has a per-engine registry. APIOnly reads the first embedded audio
track with the shared decoder, advances from the video clock and releases
the provider on Stop, destruction or source replacement. The decoder projects
to stereo. Mono is collapsed back to one channel. Wider tracks are refused.
The queue policy is 8192 frames per provider, up to 64 providers and eight
channels per domain. These are host limits. No guest pointer survives a read
or write. Callback entry happens after dropping the audio and video locks.

Release class IDs 240/241, 243/273 and 245/272 map to UnityEngine.Audio
objects. Layouts for the three versions come from the same release tree
generator as the existing built-in classes. The mixer resolves group and
snapshot PPtrs, then indexes the constant arrays by GUID. The test deliberately
reverses the order of the snapshot rows. It checks the current value during
a transition, a script override, clearing that override and a weighted blend.
See Unity's [GetFloat](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Audio.AudioMixer.GetFloat.html)
and [TransitionToSnapshots](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/Audio.AudioMixer.TransitionToSnapshots.html)
contracts. The 2017/2018 snapshot calls TransitionTo directly. The 2019
wrapper calls its parent mixer. Source controls use group gain, pitch,
mute and solo along the ancestor chain.

The harness covers synthetic release fields and CRC32 parameter keys.
Real serialized mixer assets, hash conventions in shipped data, custom
transition types, insert effects, send buses, cross-mixer DSP routing and
hardware sound have no parity claim. A custom non-default timed transition
is rejected. APIOnly notification delivery is synchronous in this adapter.
The tests do not establish native callback timing or thread identity.

## AudioRenderer

[Start](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/AudioRenderer.Start.html)
switches to recording mode. The adapter mutes normal device publication on
output synchronization. [Render](https://docs.unity3d.com/2019.4/Documentation/ScriptReference/AudioRenderer.Render.html)
uses the shared source conversion, resampling and playback mixer with separate
offline voices. The frame count is derived from elapsed unscaled time at
48 kHz, independently of the number of interleaved channels. Fractional
positions round on the accumulated timeline. The recording accepts up to
one second per call, 64 voices and eight additional group destinations.
A group registration lasts through one successful render. All registered
guest ranges are revalidated before mixing. Short main buffers cannot
consume the clock or write the destination. These are backend policies.
Device muting, complex mixes and drift relative to the original DSP clock
have not been compared on hardware.

## Reproduction

Use a temporary directory for LEGACY_GUI_PROBES. Set UNITY_MODULES_2017,
UNITY_MODULES_2018 and UNITY_MODULES_2019 to the framework locations.
From the repository root run the following with bash.

```bash
set -e
u=crates/crysirror-unity
export UNITY_MATRIX_DIR="$(mktemp -d)"
export LEGACY_GUI_PROBES="$(mktemp -d)"
ffmpeg -v error -i crates/crysirror-video/tests/fixtures/h264.mp4 \
  -f lavfi -i 'sine=frequency=500:sample_rate=48000:duration=1' \
  -c:v copy -c:a aac -ac 2 -map 0:v -map 1:a "$LEGACY_GUI_PROBES/pulse.mp4"
for year in 2017 2018 2019; do
  var=UNITY_MODULES_$year
  dir=${!var}
  refs=(-nostdlib -target:library -r:"$dir/mscorlib.dll" -r:"$dir/System.Core.dll"
        -r:"$dir/UnityEngine.CoreModule.dll" -r:"$dir/UnityEngine.AudioModule.dll")
  define=MODERN
  if [ "$year" = 2017 ]; then define=LEGACY; fi
  mcs "-define:$define" "${refs[@]}" -out:"$LEGACY_GUI_PROBES/MixerStates$year.dll" "$u/tests/fixtures/MixerStates.cs"
  if [ "$year" != 2017 ]; then
    mcs "-define:UNITY_$year" "${refs[@]}" -r:"$dir/UnityEngine.VideoModule.dll" \
      -out:"$LEGACY_GUI_PROBES/AudioFrames$year.dll" "$u/tests/fixtures/AudioFrames.cs"
  fi
done
cargo test --locked --offline --release -p crysirror-unity --features player --lib -- \
  mixer_states audio_frames provider_transfer_is_atomic framework_icall_inventory \
  --include-ignored --test-threads=1 --nocapture

cargo test --locked --offline --release -p crysirror-video --test mp4
tmp="$(mktemp -d)"
dotnet new console -f net8.0 --no-restore -o "$tmp" -n Handlers
cp crates/crysirror-dotnet/tests/fixtures/GameCallbacks.cs "$tmp/Program.cs"
dotnet build "$tmp/Handlers.csproj" -c Release
export GAME_CALLBACK_DLL="$tmp/bin/Release/net8.0/Handlers.dll"
export GAME_CALLBACK_REFERENCE="$tmp/reference"
dotnet "$GAME_CALLBACK_DLL" >"$GAME_CALLBACK_REFERENCE"
cargo test --locked --offline --release -p crysirror-dotnet --features managed-runtime \
  --test game_callbacks -- --ignored --nocapture
```

## Seek contract

Unity's VideoPlayer time and frame setters require a decoded picture at an
absolute position. The existing shared Player::advance only accepts a
nonnegative interval. A backwards assignment used to leave the old picture
and clock intact even though the adapter raised its completion hook.
Player::seek_ms and Player::seek_frame use VideoStream::rewind and
presentation order. A private decoded ordinal drives frame_index and
frameReady. Existing public fields, method signatures, serialized types,
scripting commands and reflection records remain unchanged. Existing advance
callers retain their relative clock. The video adapter resets its PCM cursor
and discards samples from the previous position before publishing completion.

The 2019 DSPGraph module has sample-rate and channel-count queries taking a
UInt32 provider ID. These share the AudioModule provider registry. Pointer
variants, sample format conversions and DSP graph execution are separate
contracts. The 2018.2 VideoPlayer has no GetAudioSampleRate method, so its
rate assertion uses the provider. FFmpeg only prepares the synthetic file.
The harness feeds that file through a read-only in-memory asset mount.

## CLR reference comparison

One Release build of GameCallbacks.cs was used for both CoreCLR and two
fresh embedded domains. Each domain matched all 16 reference results.
Columns are static round trip, exception classification, stateful multicast
and generic delegate rejection. Each row uses an input from zero to three.

```text
3 4 21 17
9 4 53 18
15 4 85 19
21 5 117 20
```

The embedded checks additionally invoke a host-supplied callback with 42
and expect 142, reject the wrong delegate type and a second domain's
handle, and collect a temporary delegate after its last explicit root
is released. A registration held by the host survives both collections.
These checks exercise all four Marshal conversions. They do not test
unmanaged plug-in loading or native calling conventions.


## Release results on 2026-12-13

| Framework | Internal calls | Previously unbound | Now unbound | Newly matched |
| --- | ---: | ---: | ---: | ---: |
| 2017.4.24f1 | 6118 | 358 | 350 | 8 |
| 2018.2.21f1 | 6449 | 295 | 268 | 27 |
| 2019.4.9f1 | 7679 | 587 | 556 | 31 |

The comparison keyed each declaration by module, MVID and MethodDef.
No previously matched declaration was lost. Across versions the 66
changes cover 32 distinct type, method and arity combinations. A match
means a binding candidate. The numbers cannot establish semantic parity
or measure the CLR's remaining API surface.

- The release Unity selection passed 15 tests including the three-version
  inventory, MixerStates, AudioFrames, guarded sample transfers, video
  metadata, Burst shared storage, animation, legacy GUI and VFX regression.
  The separate animation and skinning selection passed 15 tests and skipped
  one device-dependent GPU test.
- All three MixerStates runs checked group ownership, path matching,
  an absent parameter, a transition from 0 to −20 dB at the halfway point,
  switching time bases, a −3 dB override, clearing it, and a −5 dB weighted
  result. A short recording buffer retained its sentinel. A master-group
  sink received the child source while exclusion silenced the main buffer.
  With no new registration the next main buffer contained stereo PCM.
- Both AudioFrames runs verified exact interleaved values, event threshold,
  managed and native event counts, three overflow frames, zero padding,
  detach and reattach, invalidation and first-sample recovery after seeking.
  A four-picture synthetic stream presented pixel IDs 2, 1, 0 across a
  time seek and a frame seek. The callback index agreed with the player
  and disabling delivery stopped further notifications. On the muxed
  H.264/AAC URL both versions read 2048 stereo frames with positive energy
  after Play, after rewind and after a None to APIOnly mode change.
  The 2019 run also covered provider creation, mono queueing and disposal,
  and both DSPGraph format queries by provider ID.
- The five MP4 integration tests passed including post-EOF seek, picture
  reconstruction, invalid position rejection, loop wrap, malformed input
  and the existing independent pixel comparisons. A concurrent desktop
  build held Cargo's target lock. The MP4 harness ran via rustc --test -O
  with thin LTO against the release video library from the Unity build.
  The queued duplicate Cargo invocation was cancelled before compilation.
- The standalone GameCallbacks test passed. No installed game code, game
  data, player executable or audio device was used in these checks.
