# Upstream sources

The Rust code reimplements semantics read from TyranoScript's engine
sources. No upstream file is carried: TyranoScript's terms
(`LICENCE.txt`) forbid redistributing the engine itself. Games ship their
own copy of the engine under `tyrano/`, which the adapter reads only to
identify the release. [`api/tags.tsv`](api/tags.tsv) lists each release's
tag names with their required and default parameters, extracted from the
upstream history by [`tools/tyrano_profiles.py`](../../tools/tyrano_profiles.py).

| Source | Revision | Terms |
| --- | --- | --- |
| [ShikemokuMK/tyranoscript](https://github.com/ShikemokuMK/tyranoscript) | the 21 release commits in [`api/profiles.tsv`](api/profiles.tsv) (2.60 `50d8a6b` … 6.00 `4868f30`) | TyranoScript terms (free use, modification for making works; no redistribution of the engine) |
| animate.css 3.5.1 (shipped by games in `tyrano/libs/animate`) | read from each game | MIT |
| remodal 1.1.1, alertify 0.3 (shipped by games in `tyrano/libs`) | markup and class names read from each game's copy | MIT |
| three.js r117 (5.00–5.15) and r132 (5.20 on), shipped in `tyrano/libs/three` with `GLTFLoader`, `OBJLoader`, `MTLLoader`, `OrbitControls` | geometry generators, loaders, material, light, fog, tone-mapping and raycasting semantics; no code is carried | MIT |
| anime.js 3.2.1 (`tyrano/libs/anime.min.js`) | easing curves, `loop`/`direction`/`round` | MIT |

The ported behaviour comes from `tyrano/plugins/kag/`: `kag.js` (stat,
config, `updateFuki`, `backTitle`), `kag.parser.js`, `kag.tag.js`
(message flow, `adjustFukiSize`, `setFukiStyle`, `[fuki_*]`, `[position]`),
`kag.tag_ext.js` (characters, `[xanim]`, `[kanim]`), `kag.tag_system.js`
(control, `[edit]`, `[dialog]`, `[close]`), `kag.tag_audio.js` (sound,
`[popopo]`, `[speak_on]`), `kag.tag_camera.js`, `kag.tag_vchat.js`,
`kag.layer.js`, `kag.menu.js`, `kag.key_mouse.js` (key configuration and
the release-specific back-to-title question), `kag.event.js`; and
`tyrano/libs.js` (`$.alert`/`$.confirm`/`$.prompt`, `$.lang`),
`kag.tag_three.js` and `tyrano/libs/three/classes/ThreeModel.js` (the 3D
tags of 5.00, 5.15, 5.20 and 6.00), and `kag.menu.js`'s `three_save`.
