# crysirror-kid

Mode: **adopt** (ADR 0102). KID's own engine, as in the PC releases of *Ever17* and *Never7*: formats, scenario
bytecode, playback, effects and menus. It is the ancestor of the MAGES. engine, not the
same one. What differs between games is data in `src/profile.rs`; another game of this
generation needs a profile, not new engine code.

## Playing

`crysirror play path/to/game` recognises the PC releases of *Ever17* and *Never7* by the
`LNK` index of `script.dat`, their start scenario and their voice archive
(`crysirror-launch/src/detect/kid.rs`). Other games of the engine are not claimed.
`--nls gbk`, `big5` or `western` (the English *Ever17*) sets the text of releases that are
not plain Shift-JIS.

An instruction of unknown or unconfirmed meaning stops the game with its number and place.
To go on past those and have each kind logged once, set `lenient` in a project file next
to the game's folder:

```
crysirror play ./Ever17 --detect-only \
  | jq '.project | .assets = "Ever17" | .clients[0].config.lenient = true' > ever17.json
crysirror run ever17.json
```

Keys: click, Enter or Space to go on; right click or Esc for the menu; Ctrl skips; F1 is
automatic mode; F2 hides the text box; wheel and arrows move in menus.

## Boundary

This crate owns the script machine, the profiles, the menus and the save format.
CrySirror owns everything else, through `src/adapter.rs`:

| Part | Shared service |
|---|---|
| Archives | `ClientStorage::open_read`, read in parts from the asset mount; nothing is unpacked or mounted |
| Saves | `kid/*.kid` in the save mount, `write_atomic` |
| Picture | `upload_rgba` and retained layers, 800x600; a blended picture is one `snapshot` layer |
| Text | `glyph_run` layers on a half-width grid, `text_measurement` |
| Sound | `PlayResident` on channels 0 (music), 1 (repeating), 2 (sound), 4 (voice), each on its bus |
| Movies | `media_reader`; the files' first byte is given as 0, then they are MPEG-1 |
| Random numbers | `begin_session_seed` |

The crate has no platform code; every target uses the shared host services above.

Framework snapshots are not implemented and are refused, as in other `adopt` adapters.

## Features

| Feature | State | What is missing, and what it needs |
|---|---|---|
| Archives, images, sound (`LNK`, `CPS`/`PRT`, `WAF`) | done | a check on an owned game |
| Scenario files, conversations, expressions | done | operators `2f` to `32`, of which `startup.scr` uses `2f`: no source knows their value |
| Instruction lengths | done for all scripts but two, by e17p's account | `system.scr` and `startup.scr`: these two files |
| Instruction meanings | partial: 43 of 96 for *Ever17*, 24 of 68 for *Never7*; 14 more in each are likely | no public source has the rest (39 and 30); the report below shows how scripts use them |
| Branches, calls, choices, switches | done | |
| Loops, setting and testing flags (`00-0f` to `00-13`, `80-11` to `80-13`) | likely; only runs when lenient | the report |
| Jumps between loaded scripts (`00-04`, `00-0c`, `00-0d`) | likely; only runs when lenient | the report |
| Several script threads at once (`00-00`, `00-01`, `00-19`, `80-01`, `80-18`) | likely; only runs when lenient | the report |
| Text, large text, voices, pauses, backlog, automatic mode, skipping read text | done | |
| Japanese, English and Chinese text | done | |
| Backgrounds, characters and their order, pans, cuts and cross-fades | done | lengths of fades that a script does not time: a recording of the game |
| Turning bars of *Never7* | done, own look | original look: a recording |
| Effects: shakes, rays, mist, petals, rain, snow, filters, blinking, flash, bars | done, own look, several at once | original look: a recording; the map effects 48 and 49 are left out |
| Music, sound effects, repeating sounds, voices | done for *Ever17* | music of *Never7*: no source knows its instruction |
| Movies | done through the shared media path | a check on an owned game |
| What outlives a playthrough (seen endings of *Ever17*) | done | |
| Title, saving, settings, album | done, own look | the original screens are drawn by `system.scr` and `startup.scr` with the unknown instructions of groups 01 and 10 |
| Saves | own format | original format: a save file from an owned game |
| Adapter, registration, game detection | done; tested with constructed files | a run in the player, with a picture |

The PS2/PSP generation (`AFS`, `BIP`, tile images, `T2P`, `ADX`, *Remember11* scenario
listings) can be read but not played: its bytecode is a different one. `FOP` fonts and `PSS` movies
are missing.

The machine stops with an error at an instruction of unknown or unconfirmed meaning.
`Machine::lenient` goes on and counts them in `left_out`. ever17-web reports playing all
routes of *Ever17* while it ignores the ones it does not know, so a lenient run should
reach the endings; that has not been tried here.

`report` also runs the game's own start, `startup.scr`, for ten seconds as far as it is
understood, and says where it stops. The games start there; this crate starts with the
first story script and its own title.

## Unconfirmed

- this crate's own reading: `10-13` clears the slots whose numbers add up to its first
  operand, while both sources clear all slots
- by one source only: the order in `10-14`, effect group 0 stopping everything,
  characters staying in front of a `10-40` image, `10-06` stopping sounds, fill colour 3
  being red, `10 04` ending a page and `11 03` making its letters large
- pauses and page ends of *Never7*, which follow *Ever17*
- the unit of the wait `00-05`: sixtieths of a second here, tenths in ever17-web, which
  cuts them at two seconds
- whether pans also move the characters: not here and not in e17p, but in ever17-web
- thread variable 7, which is always 0 here: e17p takes it for a running movie,
  ever17-web for text that was seen before
- flags, thread variables, division by zero and the operators `0b`, `2a` to `2c` and
  `2e`, which follow the descendant engine
- `00-15` jumping only when a button is pressed: number and operands are the descendant's
  jump on a key. e17p always jumps but doubts it, and ever17-web, which goes past it,
  reports reaching all endings. Which button is asked for is ignored here
- the 14 likely instructions. They have the numbers and operands of the descendant's, and
  for `00-19` ever17-web saw values that fit its actions, but no source has seen what they
  do in a KID game. Group `80` as group `00` with plain numbers is read from the lengths
- what this crate adds to threads: only one is in front and has the text, a picture that
  another one changes is not blended, and hiding a group does nothing

## Checking an owned copy

```
CRYSIRROR_KID_GAME=path/to/game cargo test --release -p crysirror-kid -- --ignored --nocapture
cargo run --release -p crysirror-kid --example kid_inspect -- report path/to/game > kid-report.txt
cargo run --release -p crysirror-kid --example kid_inspect -- path/to/script.dat out
```

The first one decodes every script, image and sound, and plays the story twelve times
with changing choices. `report` counts what is not understood yet, with the operands but
without any text of the game. The last one lists an `LNK` or `AFS` archive or a single
file and writes decoded images, sound and scenario listings to the output folder; put
`never7` in front of the path for *Never7*, and `english`, `gbk` or `big5` for text that
is not plain Shift-JIS.

## Sources

Facts only; no code was copied from any of them.

- [e17p](https://github.com/uyjulian/e17p) by Sebastian Hagen and Svein Ove Aas (a
  mirror kept by uyjulian), commit f6b24f46009464b6d918ecb44f47aa4ade76947b,
  GPL-2.0-or-later: formats, instruction lengths and meanings of both games. "The
  reference" in the comments.
- [ever17-web](https://github.com/crytropy/ever17-web), the crytropy fork of
  [Empathy117/ever17-web](https://github.com/Empathy117/ever17-web) (copyright
  Empathy117), commit 537e3297c9e78aaebef2ebb3dfaea61b339243e0 of the fork,
  GPL-2.0-or-later: meanings, modes, effect names, music names, text tokens and movies
  of *Ever17*, from the Chinese (GBK) PC release.
- [Ever17 Scenario Scripts](https://github.com/arsym-dev/Ever17-Scenario-Editor), commit
  76955333988340f8f606c129e2c044836c13f55d, Apache-2.0: text tokens of the English
  *Ever17*, among them page end, large text and the length of a pause.
- [impacto](https://github.com/CommitteeOfZero/impacto), commit
  f1804e776748de7e8b228d822243be7979a8d918, ISC: instruction numbers, operands and
  meanings of the descendant in *Memories Off 6*, and how its threads work. Only what has
  the same number and operands in KID's scripts was used. Its movies, screens and saves
  belong to the later engine and do not fit.
- [Infinity-PSP-TL](https://github.com/bibarub/Infinity-PSP-TL), a fork of
  [dreambottle/R11-psp-english](https://github.com/dreambottle/R11-psp-english), commit
  62a7a6dfcb338eae1bd9bd9416d943393fe2c54d: tile images and `CNT` lists of the PSP
  releases. Its code has no licence; the one licence file covers only its Russian
  translation text (non-commercial, no derivatives), which is not used here.
- [MAGES. Engine Compendium](https://github.com/CommitteeOfZero/compendium), commit
  b87b68be2982016d35b3bb845e4902ec99d40c88, no licence stated: the descendant engine's
  operators, jumps and memory. Unconfirmed for KID where no other source agrees.
- `ADX` follows the public description on Wikipedia.
