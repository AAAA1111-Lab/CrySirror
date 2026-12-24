# Flash playback

Mode: `integrated`. The standalone adapter and embedded player were extracted
from `crysirror-bgi-integrated`. Ruffle owns SWF execution and offscreen
rendering. The engine owns scoped storage, presentation, input and PCM output.
The embedding client owns its worker and admits one outstanding frame at a time.
The embedded navigator only accepts the scoped companion FLV of a .flv.swf movie.
