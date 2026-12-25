# Flash playback

Mode: `integrated`. The standalone adapter and embedded player were extracted
from `crysirror-bgi-integrated`. Ruffle owns SWF execution and offscreen
rendering. The engine owns scoped storage, presentation, input and PCM output.
The embedding client owns its worker and admits one outstanding frame at a time.
The embedded navigator only accepts the scoped companion FLV of a .flv.swf movie.

`InlineSwf::start_with` takes `InlineOptions`: `transparent` renders without
the stage background so the host composites the frame over its own pixels,
and `timeline_transport` stops only the root timeline. `tick_frames(n)`
advances exactly `n` frame durations for hosts that own the movie clock.
