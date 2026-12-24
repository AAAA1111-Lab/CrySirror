# Unity

[Engine Wiki](../README.md) · Adapter ID: `unity`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| AI Shoujo | Menu | Accepted the default world name and selected the first character. The player picker showed nine cards. A large library caused multi-minute pauses. World entry remains unverified. |
| Emotion Creators | Menu | The editor showed character cards. Loading a preset changed the current name. The 3D preview was missing with program draws both enabled and disabled. |
| Koikatsu Sunshine | Rendered | Captured the player at 1,100 frames. Progress beyond that capture is unverified. |
| Room Girl | Blocked | The recorded IL2CPP startup stopped during managed initialization before the title. |
| Summer Vacation Scramble | Blocked | IL2CPP startup stopped in the allocator initializer. |
| [Custom Order Maid 3D 2](https://vndb.org/v26900) | Separate adapter | Use the [dedicated adapter](com3d2.md) for the tested release. Generic Unity playback is unverified. |

## Which file do I open?

Select the game's `.exe` if the folder also contains Studio or a second
Unity player. Keep the matching `<name>_Data` directory next to it. The
detector distinguishes Mono via `Managed/Assembly-CSharp.dll` and IL2CPP
via `GameAssembly.dll` plus `il2cpp_data/Metadata/global-metadata.dat`.

```sh
./target/release/crysirror play "/path/to/Game.exe" --detect-only
```

## Does a bound Unity API mean it works in the game?

No. The Windows Mono 2018.2.21f1 audit
found a dispatch binding for all 6,449 audited internal calls. That audit
did not launch a game or establish handler parity. The separate bootstrap
and rendering tests cover named titles and scenes. Check the report for
your game and backend before treating an API or feature as verified.

The installed Mono cross-version audit
also records the exact 2017.4 Emotion Creators and 2019.4 Koikatsu Sunshine
manifests and the behavior checked for new bindings.

## Known gaps

- Unity 1.x and 2.x managed calls are bound, but `crysirror play` does not start those players.
- No original Unity 1.0 assembly has been examined.
- Unity 2.0–2.5 ship an `mscorlib` with a public key and no PublicKey flag; the CLR loader refuses it.
- Scriptable Render Pipeline draws are bound for 2017.4, 2018.2 and 2019.4.9 only. URP and HDRP games on later releases have no renderer path.
- UI Toolkit, VFX Graph, `ArticulationBody` and AndroidJNI calls of Unity 2020 and later are mostly unbound. An unbound call raises an error that names it.
- Texture mipmap limit groups are ignored with a warning.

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

