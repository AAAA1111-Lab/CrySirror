# KID

[Engine Wiki](../README.md) · Adapter ID: `kid`

KID's own engine of the PC releases of *Ever17* and *Never7*. The MAGES. engine that
descends from it is a different one and is not supported.

The game folder has `script.dat`, `bg.dat`, `chara.dat`, `voice.dat` (*Ever17*) or
`wave.dat` (*Never7*), `se.dat` and `bgm.dat`. Use `--nls gbk`, `big5` or `western` for
Chinese and English releases.

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| Ever17 (PC) | Plays | The real player, headless and strict, goes from the title into the story with choices (20,000 frames); every script but three unreferenced data blocks decodes, and `startup.scr` runs to its title loop. |
| Never7 (PC) | Unverified | Only constructed files were tested. Its music instruction is unknown. |

Known gaps: pictures, timings and saves are unchecked against the original program;
the title, save, settings and album screens, effects and transitions use their own look:
the original ones are `system.scr` and `startup.scr` threads, which now decode, but group
`01` (off-screen surfaces) and the system routines of `10-2e` have no meaning yet; the map
effects 48 and 49 stop the game;
*Never7*'s music instruction is unknown; the PS2/PSP generation is read but not played.
Some script instructions have no known meaning yet. The game stops there with the
instruction's number; the adapter guide says how to go on past them.

## Implementation and references

- [Adapter guide](../../../crates/crysirror-kid/README.md)
- [Implementation](../../../crates/crysirror-kid/src)
- [Installed-game detector](../../../crates/crysirror-launch/src/detect/kid.rs)
