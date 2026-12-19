# Unity

[Engine Wiki](../README.md) · Adapter ID: `unity`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| AI Shoujo | [Menu](../../validation/unity-character-lists-2026-12-16.md) | Accepted the default world name and selected the first character. The player picker showed nine cards. A large library caused multi-minute pauses. World entry remains unverified. |
| Emotion Creators | [Menu](../../validation/unity-character-lists-2026-12-16.md) | The editor showed character cards. Loading a preset changed the current name. The 3D preview was missing with program draws both enabled and disabled. |
| Koikatsu Sunshine | [Rendered](../../validation/unity-sky-2026-12-12.md) | Captured the player at 1,100 frames. Progress beyond that capture is unverified. |
| Room Girl | [Blocked](../../validation/unity-player-bootstrap.md) | The recorded IL2CPP startup stopped during managed initialization before the title. |
| Summer Vacation Scramble | [Blocked](../../validation/unity-player-bootstrap.md) | IL2CPP startup stopped in the allocator initializer. |
| [Custom Order Maid 3D 2](https://vndb.org/v26900) | [Separate adapter](../../validation/com3d2.md) | Use the [dedicated adapter](com3d2.md) for the tested release. Generic Unity playback is unverified. |

## Which file do I open?

Select the game's `.exe` if the folder also contains Studio or a second
Unity player. Keep the matching `<name>_Data` directory next to it. The
detector distinguishes Mono via `Managed/Assembly-CSharp.dll` and IL2CPP
via `GameAssembly.dll` plus `il2cpp_data/Metadata/global-metadata.dat`.

```sh
./target/release/crysirror play "/path/to/Game.exe" --detect-only
```

## Does a bound Unity API mean it works in the game?

No. The [Windows Mono 2018.2.21f1 audit](../../validation/unity-2018-bindings-2026-12-13.md)
found a dispatch binding for all 6,449 audited internal calls. That audit
did not launch a game or establish handler parity. The separate bootstrap
and rendering tests cover named titles and scenes. Check the report for
your game and backend before treating an API or feature as verified.

The [installed Mono cross-version audit](../../validation/unity-mono-legacy-bindings-2026-12-15.md)
also records the exact 2017.4 Emotion Creators and 2019.4 Koikatsu Sunshine
manifests and the behavior checked for new bindings.

<!-- vndb:begin -->

## Unverified games (3,107)

[VNDB catalog](../README.md#vndb-catalog) · 2026-12-15 · Unity

At least one release uses the listed engine. **Unverified** means this page has no CrySirror run result for that game.

| Browse by title | Games |
| --- | ---: |
| [10 Days with My Devil – Change your image](../games/unity/01.md) | 400 |
| [Changye de Bianji – Fain Inbuden &#126;Uruwashiki](../games/unity/02.md) | 400 |
| [Fairy Boyfriend Otome Ro – Intou Yobanashi &#126;Ai to S](../games/unity/03.md) | 400 |
| [Intoxicant – Mercury Elopement Syndro](../games/unity/04.md) | 400 |
| [Merry Bunny Garden – Project Stormwatch's 202](../games/unity/05.md) | 400 |
| [Prolegomena To a Hyperdi – Spiritual Bond ～Breaking](../games/unity/06.md) | 400 |
| [Spiritus Sanctus – Traveler - The AI Story](../games/unity/07.md) | 400 |
| [Travel through the adult – Zvychajnyj den'](../games/unity/08.md) | 307 |

<!-- vndb:end -->

## Implementation and references

- [Adapter guide](../../../crates/crysirror-unity/README.md)
- [Implementation](../../../crates/crysirror-unity/src)
- [Installed-game detector](../../../crates/crysirror-launch/src/detect/unity.rs)
- [Managed runtime (.NET) guide](../../../crates/crysirror-dotnet/README.md)
- [IL2CPP compatibility guide](../../../crates/crysirror-il2cpp/README.md)

## Validation

- [Unity Mono binding coverage](../../validation/unity-mono-binding-audit.md)
- [Unity 2019.1–2019.3 Win64 Mono startup (2026-12-20)](../../validation/unity-191-192-2026-12-20.md)
- [Mono LineRenderer and TrailRenderer mesh baking (2026-12-20)](../../validation/unity-mono-ribbon-2026-12-20.md)
- [Unity 7 format-28 built-in textures (2026-12-20)](../../validation/unity-7-builtin-textures-2026-12-20.md)
- [Unity 3.4 and 3.5 AngryBots scenes and stock geometry (2026-12-20)](../../validation/unity-34-35-assets-2026-12-20.md)
- [Unity 3.2 and 3.3 Bootcamp static scenes (2026-12-20)](../../validation/unity-32-33-assets-2026-12-20.md)
- [Unity 2.x stock geometry and original Island scene import (2026-12-20)](../../validation/unity-2x-assets-2026-12-20.md)
- [Unity 5.0–5.6 Win64 stock geometry and desktop rendering (2026-12-20)](../../validation/unity-5-stock-geometry-2026-12-20.md)
- [Unity 5.0 and 5.1 Win64 format-15 mainData startup (2026-12-20)](../../validation/unity-50-51-main-data-2026-12-20.md)
- [Unity 4.0–4.7 Win64 stock meshes and renderer material slots (2026-12-20)](../../validation/unity-4-stock-geometry-2026-12-20.md)
- [Historical AudioSource PCM transport (2026-12-20)](../../validation/unity-historical-audio-transport-2026-12-20.md)
- [Historical owner tags and active search order (2026-12-20)](../../validation/unity-historical-tag-search-2026-12-20.md)
- [Historical component shortcuts and parenting (2026-12-20)](../../validation/unity-historical-component-shortcuts-2026-12-20.md)
- [Historical MonoBehaviour scalar field restoration (2026-12-20)](../../validation/unity-historical-script-fields-2026-12-20.md)
- [Historical Camera projection and ray calls (2026-12-20)](../../validation/unity-historical-camera-coordinates-2026-12-20.md)
- [Unity 4.1.5f1, 4.5.5f1 and 4.6.9f1 Win64 standalone bootstrap (2026-12-20)](../../validation/unity-41-45-46-win64-bootstrap-2026-12-20.md)
- [Unity 4.2.2f1 and 4.3.4f1 Win64 standalone bootstrap (2026-12-20)](../../validation/unity-42-43-win64-bootstrap-2026-12-20.md)
- [Unity 4.0.1f2 Win64 standalone bootstrap (2026-12-20)](../../validation/unity-40-win64-bootstrap-2026-12-20.md)
- [Unity 4.7.2f1 Win64 development standalone bootstrap (2026-12-20)](../../validation/unity-47-win64-bootstrap-2026-12-20.md)
- [Unity 3.4.2f3 Win64 standalone bootstrap (2026-12-20)](../../validation/unity-34-win64-bootstrap-2026-12-20.md)
- [Unity 3.5.7f6 Win64 standalone bootstrap and audio (2026-12-20)](../../validation/unity-35-win64-bootstrap-2026-12-20.md)
- [Camera callbacks, dynamic sky lighting and shader arrays (2026-12-14)](../../validation/unity-camera-environment-2026-12-14.md)
- [Sky faces, reflection probes and screen refraction (2026-12-14)](../../validation/unity-sky-water-2026-12-14.md)
- [Particle simulation, animated sprites and material programs (2026-12-14)](../../validation/unity-particle-streams-2026-12-14.md)
- [LOD selection, vertex lights, focus and draw updates (2026-12-13)](../../validation/unity-visibility-2026-12-13.md)
- [SpeedTree wind, material programs, SMAA and focus (2026-12-13)](../../validation/unity-wind-smaa-2026-12-13.md)

- [Unity 2018 bindings (2026-12-13)](../../validation/unity-2018-bindings-2026-12-13.md)
- [unity player bootstrap](../../validation/unity-player-bootstrap.md)
- [Unity sky (2026-12-12)](../../validation/unity-sky-2026-12-12.md)
