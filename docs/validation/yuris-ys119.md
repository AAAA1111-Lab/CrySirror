# YU-RIS script version 119 (2003) — evidence

Adapter `yuris-ys119` ([contract](../native-api/yuris.md#script-version-119-2003-sydxmmexe),
[engine page](../wiki/engines/yuris.md)). Dated 2026-12-22.

## Witness

One retail title of this generation: Pastel Kitchen (GIGA, 2003), installed
from its disc image with the publisher's 1.04 patch applied (`pac/update1.ypf`,
a new `pac/ysbin.ypf`, `module/sydxmm.exe`). `yst.dat` reports 315 scripts,
entry 21, global 19, version 119; the packages are YPF version 118. The
launcher `PKitchen.exe` is wrapped by a copy-protection layer and was not
analysed; `module/sydxmm.exe` (1.04) is the reference binary. No game data
is included in the repository.

## Implementation

- `crysirror-formats-arc`: YPF 118 fixed records (`ypf_118`).
- `crysirror-launch`: `detect_ys119` (packages, `yst.dat`, `yscfg.dat`).
- `crysirror-yuris/src/ys119`: project and script parsers, expressions,
  layer grid over shared layers and mask filters, text queue and
  typewriter, backlog ring, every command used by the witness's scripts,
  the native screens of modes 1–10 and 12–15, byte-compatible save slots,
  and the three system files.

Behaviour was read from the decompiled `sydxmm.exe` (IDA 9, headless), not
from third-party engine sources.

## Compilation and tests

`cargo test --release -p crysirror-yuris` passes (the ys119 unit tests cover
the project and script parsers, both expression grammars, the typewriter's
wrap and wait rules, the save-file offsets read by the engine, and the
backlog page layout). `cargo test --release -p crysirror-formats-arc
--test legacy_archives yuris` covers the YPF 118 reader.

## Behaviour (macOS arm64, headless player, `--no-audio`)

Each run used `crysirror play <install> --headless --frames N --capture`
with a scripted input track; the captured frames were inspected.

| Area | Result |
| --- | --- |
| Boot | Detection, logo with its rule transition, title menu. |
| Story | 60000 frames from Start with periodic clicks: backgrounds, sprites, message window, choices and the day change to 7/30; exit 0. |
| Save/load | Side menu → save screen (20 pages × 5 plates), save to slot 1 with thumbnail, day title and text; `save/001.dat`, `save/pk.dat` (4 + 315 × 0x400 bytes) and `save/save000.dat` (4384 bytes) written. Load from slot 1 restores the scene and text, and the story continues. |
| Backlog | Opened from the window button; lines in the engine's layout; PREV scrolls one entry. |
| Options | All sliders and button pairs drawn from the option dialog; a gauge click and the mincho face are applied and written to `yu-ris.dat`. |
| Extras | With a synthetic `save000.dat` marking every route, track and picture as seen: the title shows the extras button; the extras menu, CG gallery (pages, viewer), recollection and fantasy galleries, sound room and extra scenario list render. A recollection pick starts its scene in the story VM. |

Not verified: audio output (runs used `--no-audio`), the opening movie's
playback (headless media stays loading; the input track skips it), long
play to an ending, and the fantasy list reached from the story rather than
the extras menu. Windows, Linux, web, mobile and console targets have no
run.
