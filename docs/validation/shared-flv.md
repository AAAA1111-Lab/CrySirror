# Shared FLV v1 playback

CrySirror detects ordinary FLV by signature, independent of extension. The
shared I/O demuxer reads one bounded packet at a time. The shared video worker
uses pinned `h263-rs` for Sorenson Spark (FLV1) and the same I420 conversion as
WebM. The audio worker uses the existing Symphonia registry for MP3 and AAC,
feeding the existing PCM mixer. Neither worker requires an FFmpeg executable
or accesses files outside the client's asset capability. The header probe
reports codec and dimensions without presenting a frame. It does not infer a
frame rate or duration from metadata hints.

Scope: ordinary, unfiltered FLV v1 with fixed-size Spark video starting at a
keyframe; MP3 or AAC when audio is enabled. Not AVC/VP6, encrypted or enhanced
tags, or live streaming. Dropped MPEG audio frames or arbitrary audio timestamp
gaps are not reconstructed. This does not change SWF parsing or runtime:
CrySirror already wraps its pinned third-party Ruffle crates for SWF. YST 011
still requires the original companion FLV and scoped SWF-to-companion plumbing.

The two small fixtures are authored test patterns and tones. Only fixture
generation uses FFmpeg; validation runs on the engine paths:

```sh
for audio in mp3 aac; do
  ffmpeg -f lavfi -i testsrc2=size=48x32:rate=10 \
    -f lavfi -i sine=frequency=660:sample_rate=44100 -t 0.4 \
    -c:v flv -pix_fmt yuv420p -g 12 -c:a "$audio" -f flv \
    "crates/crysirror-video/tests/fixtures/flv1_${audio}.flv"
done
cargo test --locked --offline --release -p crysirror-video --test flv
cargo test --locked --offline --release -p crysirror-video --test webm
cargo test --locked --offline --release -p crysirror-audio --lib flv_sound_tracks_decode_the_authored_tone
cargo test --locked --offline --release -p crysirror-runtime --lib flv_uses_scoped_shared_probe_and_media_players
```

These checks cover frame pixels and PTS, inter pictures, rewind, cancellation,
invalid input rejection, the authored frequencies, and frame/PCM scheduling
through the real scoped Media entry point. No physical audio device or stock
Flash wrapper is needed for these checks.
