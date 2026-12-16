# CMVS / CVNS

[Engine Wiki](../README.md) · Adapter ID: `cmvs`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| [Haruiro Ouse](https://vndb.org/v859) | [Title](../../validation/cmvs-integrated.md) | The integrated runtime displayed the animated menu in the 2008 build. |
| [Amatsutsumi](https://vndb.org/v18852) | [Title](../../validation/cmvs-integrated.md) | The integrated 2016 profile displayed the animated menu. A separate [earlier adapter run](../../validation/cmvs-amatsutsumi.md) reached dialogue. |
| [Kunado Chronicles](https://vndb.org/v32021) | [Story](../../validation/cmvs-integrated.md) | New Game reached the first dialogue and the in-game HUD. The same data directory survived a restart. |
| [Hapymaher: Regret End](https://vndb.org/v10957) | [Title](../../validation/cmvs-integrated.md) | The integrated runtime displayed the HD menu and played audio. An [earlier adapter run](../../validation/cmvs-hapymaher.md) reached dialogue. |
| [Primitive Link](https://vndb.org/v658) | [Blocked](../../validation/cmvs-20070119.md) | The 2007 disc copy stopped at the startup dialog before the title. |
| Unidentified 2004 CVNS release | [Startup](../../validation/cmvs-integrated.md) | The integrated path displayed the publisher logo. The [earlier CVNS run](../../validation/cvns-20040515.md) reached choices and settings. |

The two runtime paths have separate test records. The integrated adapter is the desktop default.

<!-- vndb:begin -->

## Unverified games (19)

[VNDB catalog](../README.md#vndb-catalog) · 2026-12-15 · CMVS / CVNS

At least one release uses the listed engine. **Unverified** means this page has no CrySirror run result for that game.

- [Akiiro Ouka &#126;Akiiro Renka Fandisc&#126;](https://vndb.org/v1210)
- [Akiiro Renka](https://vndb.org/v530)
- [Alto](https://vndb.org/v1209)
- [Aoi Tori](https://vndb.org/v21523)
- [Ashita no Kimi to Au Tame ni](https://vndb.org/v423)
- [Ashita no Nanami to Au Tame ni &#126;Ashita no Kimi to Au Tame ni&#126; Fandisc](https://vndb.org/v1190)
- [ChronoClock](https://vndb.org/v16208)
- [HAPYMAHER: Fragmentation Dream](https://vndb.org/v13108)
- [Hatsukoi Sacrament](https://vndb.org/v4495)
- [Majipuri -Wonder Cradle-](https://vndb.org/v187)
- [Majipuri -Wonder Cradle- Fandisc](https://vndb.org/v984)
- [Memoria](https://vndb.org/v1657)
- [Miharu - Alto Another Story](https://vndb.org/v1211)
- [Mirai Nostalgia](https://vndb.org/v6747)
- [Natsu ni Kanaderu Bokura no Uta](https://vndb.org/v2955)
- [Realive](https://vndb.org/v24725)
- [Seishun Fragile](https://vndb.org/v28304)
- [Shiawase Kazoku-bu](https://vndb.org/v9096)
- [The Princess, the Stray Cat, and Matters of the Heart 2](https://vndb.org/v19841)

<!-- vndb:end -->

## Implementation and references

- [Adapter guide](../../../crates/crysirror-cmvs-integrated/README.md)
- [Technical reference](../../native-api/cmvs.md)
- [Implementation](../../../crates/crysirror-cmvs-integrated/src)
- [Installed-game detector](../../../crates/crysirror-launch/src/detect/cmvs.rs)

## Validation

- [cmvs integrated](../../validation/cmvs-integrated.md)
- [cvns 20040515](../../validation/cvns-20040515.md)
