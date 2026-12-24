# KiriKiri / TJS / KAG

[Engine Wiki](../README.md) · Adapter ID: `krkr`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| [AMBITIOUS MISSION](https://vndb.org/v33036) | Story | The Windows PC release passed the first story click and rendered a scene. |
| [AMBITIOUS MISSION After Episode 1 Kaguya & Atena](https://vndb.org/v42712) | Story | The first story click rendered a scene on Windows with Vulkan. |
| [AMBITIOUS MISSION After Episode 2 Yae & Nijimu & Charl](https://vndb.org/v46789) | Story | The second episode also passed the first story click on Windows. |

Known gaps: ExtKAGParser restores with active current macro arguments; lossy WebP output; SWF playback on hosts without the Flash feature; scroll and zoom-fade subtree
transitions on the Vita and Switch shader packages; `motionplayer.dll` `PlayFlagJoin`,
the `outline` edge, stencil wipes,
`initPhysics` rules, `serialize`/`unserialize` and per-layer action tags; layerExDraw compound and
outset pens, anisotropic path-gradient focus, multi-image draws, metafile recording and
encoder options beyond JPEG quality. Decorative hatch tiles, synthetic font
styles and line breaks can differ from the native rasterizer.

The [plug-in contract](../../KIRIKIRI.md#plug-in-compatibility) lists the
supported members. AVI playback uses the [shared video reader](../../../crates/crysirror-video/README.md#riffavi).
OpenDML two-field indexes use sequential playback. Scalable MPEG-4 layers are unavailable.
[Recording](../../../crates/crysirror-video/README.md#recording) uses built-in DIB, MJPEG and
WMV3 codecs. Remaining gaps include motion search, capture beyond one WAV interval,
ASF audio and system codec configuration. Other limitations include
late publication of live DSP ramps, PSD smart objects, effects and some adjustment types,
JS debugger and automatic inherited class registration, Squirrel waits on non-thread objects and VM snapshots, additional OLE classes,
Steam and DMM online services, non-client window hooks, arbitrary dialog templates,
system menu bitmaps and growth of the PE resource section.

Wamsoft graphics plug-ins use offscreen captures. `krkrgles` lacks native GL
access. Noise, blur and translucent effect groups may differ from GPU output. `krkrlive2d` lacks unlisted motion files, proprietary driver packages and nested offscreen
groups. `krkrlivliv` uses simplified poses without keyform files, full-body
rigs or spring chains. `krkreffekseer` lacks custom materials, distortion,
lighting, scene depth sampling and sound. `krkrthreepp` has primitive meshes
and direct lighting without VRM, skinning or environment maps.
`clipfile` requires SQLite and lacks structural edits, pixel
replacement, glow blends and adjustment filters.

<!-- vndb:begin -->

## Unverified games (4,707)

[VNDB catalog](../README.md#vndb-catalog) · 2026-12-15 · KiriKiri / KRKR2/KAG3

At least one release uses the listed engine. **Unverified** means this page has no CrySirror run result for that game.

| Browse by title | Games |
| --- | ---: |
| [&#42;&#42;&#42;&#42;&#42; – Boku Dake no Live &#126;Risei](../games/krkr/01.md) | 400 |
| [Boku Dake no Nikuyoku Fi – Echi x Fechi! &#126;Jiraikei](../games/krkr/02.md) | 400 |
| [echo. – Haramimura: When a Wife](../games/krkr/03.md) | 400 |
| [Hara☆Min!! &#126;Saimin Nakad – Iroha](../games/krkr/04.md) | 400 |
| [Isamashii Chibi no Iinaz – Koibito Swapping &#126;Shin'y](../games/krkr/05.md) | 400 |
| [&#126;Koidamazume&#126; – Mamiya-kunchi no Itsutsu](../games/krkr/06.md) | 400 |
| [Mamono Hunter Youko - Do – Neko no Namae wa Saemon](../games/krkr/07.md) | 400 |
| [NEKOPARA After – Ou no Mimi ni wa Todokan](../games/krkr/08.md) | 400 |
| [Our Little Secret! Heart – Seitenkan (The Sex Chang](../games/krkr/09.md) | 400 |
| [Seitenshi ☆ Level Drain – SWAN SONG](../games/krkr/10.md) | 400 |
| [Swapping Onsen Ryokou&#126; O – VenusBlood GAIA](../games/krkr/11.md) | 400 |
| [VenusBlood HOLLOW – Zwei Trigger](../games/krkr/12.md) | 307 |

<!-- vndb:end -->

## Implementation and references

- [Technical reference](../../native-api/krkr.md)
- [Implementation](../../../crates/crysirror-krkr/src)

