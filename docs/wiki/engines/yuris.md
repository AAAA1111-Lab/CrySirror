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
The original runtime is not embedded or called.

- [history and per-release coverage inventory](../../validation/yuris-all-release-scope.md)
- [adapter setup and limitations](../../../crates/crysirror-yuris/README.md)
- [native source contracts](../../native-api/yuris.md)
- [stock loose-project verification matrix](../../validation/yuris-eris-release-matrix.md)
- [first stable β4.7 verification](../../validation/yuris-eris-beta47.md)
- [E-mote bridge and authored plaintext-model verification](../../validation/yuris-eris-emote.md)
- [standalone loose YST 0.276 profile](../../validation/yuris-yst-0276.md)
- [compiled ysbin implementation and test evidence](../../validation/yuris-compiled-ysbin.md)
- [2003 script version 119 (`yuris-ys119`) evidence](../../validation/yuris-ys119.md)
