# Engine Wiki

## I want to open a game

Keep the original installation together. From the repository root, point the
desktop player at its folder or executable:

```sh
./target/release/crysirror play "/path/to/game" --detect-only
./target/release/crysirror play "/path/to/game"
```

The first command checks recognition without starting the game. If a folder
contains multiple players, select the actual game executable. See the
[desktop guide](../DESKTOP_API.md) for isolated saves, input and other options.

## I want to check a specific engine

Pick a page below. A listed ID means the desktop player can register the
adapter, not that every release, feature or platform has been tested.

### RPG Maker and RPG tools

| Engine | Adapter ID |
| --- | --- |
| [RPG Maker 2000 / 2003](engines/rpg2k.md) | `rpg2k` |
| [RPG Maker XP / VX / VX Ace](engines/rgss.md) | `rgss` |
| [RPG Maker MV / MZ](engines/rmmv.md) | `rmmv` |
| [WOLF RPG Editor](engines/wolf.md) | `wolf` |
| [SRPG Studio](engines/srpgstudio.md) | `srpgstudio` |

### 3D games and general engines

| Engine | Adapter ID |
| --- | --- |
| [Naughty Dog / Uncharted](engines/naughty-dog.md) | `naughty-dog` |
| [Unity](engines/unity.md) | `unity` |
| [Custom Maid 3D 2](engines/cm3d2.md) | `cm3d2` |
| [Custom Order Maid 3D 2](engines/com3d2.md) | `com3d2` |
| [AmanatsuLocation](engines/amanatsu.md) | `amanatsu` |
| [Cocos2d](engines/cocos2d.md) | `cocos2d` |

### Visual novels and adventure engines

| Engine | Adapter ID |
| --- | --- |
| [Aoi / AGS](engines/aoi.md) | `aoi` |
| [Artemis](engines/artemis.md) | `artemis` |
| [AVG32](engines/avg32.md) | `avg32` |
| [BGI / Ethornell](engines/bgi.md) | `bgi` |
| [Bishop / BSXX](engines/bishop.md) | `bishop` |
| [CatSystem2](engines/catsystem2.md) | `catsystem2` |
| [Circus](engines/circus.md) | `circus` |
| [CMVS / CVNS](engines/cmvs.md) | `cmvs` |
| [ExHibit](engines/exhibit.md) | `exhibit` |
| [KID](engines/kid.md) | `kid` |
| [KiriKiri / TJS / KAG](engines/krkr.md) | `krkr` |
| [LiveMaker](engines/livemaker.md) | `livemaker` |
| [Majiro](engines/majiro.md) | `majiro` |
| [Malie](engines/malie.md) | `malie` |
| [minori](engines/minori.md) | `minori` |
| [N2System](engines/n2system.md) | `n2system` |
| [NScripter](engines/nscripter.md) | `nscripter` |
| [N-System](engines/nsystem.md) | `nsystem` |
| [Pasture / Prison](engines/pasture.md) | `pasture` |
| [QLIE](engines/qlie.md) | `qlie` |
| [RealLive](engines/reallive.md) | `reallive` |
| [Ren'Py](engines/renpy.md) | `renpy` |
| [RFVP / FAVORITE View Point](engines/rfvp.md) | `rfvp` |
| [RScript](engines/rscript.md) | `rscript` |
| [Silky MES](engines/silky.md) | `silky` |
| [Siglus](engines/siglus.md) | `siglus` |
| [SoftPAL](engines/softpal.md) | `softpal` |
| [SugarPot](engines/sugarpot.md) | `sugarpot` |
| [System-NNN](engines/system-nnn.md) | `system-nnn` |
| [AliceSoft System 4](engines/system4.md) | `system4` |
| [TyranoScript](engines/tyrano.md) | `tyrano` |
| [Visual Novel Maker](engines/vnm.md) | `vnm` |
| [WillPlus / AdvHD](engines/willplus.md) | `willplus` |
| [YU-RIS / ERIS](engines/yuris.md) | `yuris` |

### Other project types

| Engine | Adapter ID |
| --- | --- |
| [CrySirror Script v1](engines/crysirror-script-v1.md) | `crysirror-script-v1` |
| [Flash](engines/flash.md) | `flash` |

## Reading game status

Click a game title for its VNDB entry. Where a title has no reliable match, the name appears without a VNDB link.
Check the edition in the notes before applying a result to your copy.

| Status | What the record establishes |
| --- | --- |
| Unverified | No individual playback result is recorded here. |
| Data only / Harness | Resource inspection or a controlled test. Normal game startup is unconfirmed. |
| Blocked | The cited build stopped at a known point. Later code changes may affect it. |
| Startup / Rendered | Startup code ran or the player produced an image. Interaction is unconfirmed. |
| Title / Menu | The player displayed the title or reached a menu interaction. |
| Story / Gameplay | The run reached dialogue, a choice or an interactive scene. |
| Save / load | The cited test exercised persistence. Read the result for the slot and restart scope. |
| Ending | A recorded route reached an ending. Other routes and features can differ. |
| Separate adapter | Follow the linked engine page for this game's tested runtime. |

## VNDB catalog

The alphabetical lists use [VNDB's database export](https://dl.vndb.org/dump/).
The catalog includes every VN linked to a release with one of the listed
engine labels, including ports, demos and patches. Each engine shows a VN once
unless its tested editions have separate results. A title can appear under
several engines. Releases without a usable engine label, games outside VNDB
and unmapped private engines need independent evidence. See the
[unspecified RPG Maker releases](games/rpg-maker.md) separately.

Titles use English names where available. Other titles use romanization or a
translated display name. The catalog does not describe the language of the tested installation.
CrySirror results come from the linked project records. VNDB supplies the
title and release associations, available under [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/)
and [DbCL 1.0](https://opendatacommons.org/licenses/dbcl/1-0/).

To refresh the lists, extract `TIMESTAMP` and the `db/` tables for `engines`,
`releases`, `releases_vn`, `vn` and `vn_titles` with their `.header` files.
Run [the generator](../../tools/update_vndb_wiki.py) from the repository root.

```sh
python3 tools/update_vndb_wiki.py /path/to/extracted-dump
python3 tools/update_vndb_wiki.py /path/to/extracted-dump --check
```

Edit the game status table above the generated section. Include a direct VNDB
link when the edition can be identified and link the result to its evidence.
The generator removes those IDs from that page's unverified list.

## I want to change a port

Start at the engine page, then follow its implementation or native reference.
Keep calling conventions and format details with the code. For a behavioral
claim, state its build, profile, platform and tested path on the engine page. Use the [desktop registry](../../crates/crysirror-launch/src/core.rs)
to check page coverage; do not infer game coverage from registration or API counts.
