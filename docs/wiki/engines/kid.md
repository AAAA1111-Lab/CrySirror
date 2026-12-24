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
| Ever17 (PC) | Plays | The real player, headless and strict, goes from the title into the story with choices (20,000 frames); every script but three unreferenced data blocks decodes. `Machine::program` runs `startup.scr` strictly through the program's own group `10` routines to the title menu loop (`startup` block 21). |
| Never7 (PC) | Unverified | Only constructed files were tested. Its music instruction is unknown. |

Known gaps: pictures, timings and saves are unchecked against the original program;
the player still shows the title, save, settings and album screens, effects and
transitions in its own look. The program's start (`Machine::program`) gives all 72
group `10` handlers of table `0x44ccb0` their routines, but these are not ported yet
and stop with their address: the text log (`10-25`), the text box and saved game
routines (`10-26`), the choice layout and cursor (`10-1a`, `10-1b`, `10-1c`, which need
the conversation text routines at `0x413640`), the extras overlay (`10-29`), the
closing credits (`10-2d`), the screens of `10-2e` other than 200 and 201, the message
window routines `10-2b` 0 to 2, the sparks of effects 38 and 39 (`0x425e80`), the map
effects 48 and 49, the drawing mask of `10-3f 1` and the movie position of `10-3d`.
Pixel operations (`SurfaceOp`) are queued but not drawn yet, and the titles of music
tracks and scene names stay in the program; volume fades of sounds and voices stop at
their end without the steps between;
*Never7*'s music instruction is unknown; the PS2/PSP generation is read but not played.
Some script instructions have no known meaning yet. The game stops there with the
instruction's number; the adapter guide says how to go on past them.

## Implementation and references

- [Adapter guide](../../../crates/crysirror-kid/README.md)
- [Implementation](../../../crates/crysirror-kid/src)
- [Installed-game detector](../../../crates/crysirror-launch/src/detect/kid.rs)
