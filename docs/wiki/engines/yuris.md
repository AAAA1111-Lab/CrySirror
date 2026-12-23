# YU-RIS / ERIS

[Engine Wiki](../README.md) · Adapter IDs: `yuris` (ERIS), `yuris-yst` (standalone loose YST), `yuris-ys119` (2003 script version 119) · Mode: `adopt`

Behavior support is scoped to **unprotected loose-source** authoring
witnesses from five ERIS releases and the separate 0.276 standalone YST
demo bundle. Compiled `ysbin` scripts (loose or in YPF) are implemented
and tested with self-encoded containers only; no commercial or compiled
distribution has been validated.
The 2003 generation (YPF 118, script version 119) has its own VM and has
been played headless with one retail title, including saves and the
built-in menus.
Commercial 0.555 projects (YPF 500) reach their titles and one of them has
been played headless into its story with quick save and load.
The original runtime is not embedded or called.

- [adapter setup and limitations](../../../crates/crysirror-yuris/README.md)
- [native source contracts](../../native-api/yuris.md)
