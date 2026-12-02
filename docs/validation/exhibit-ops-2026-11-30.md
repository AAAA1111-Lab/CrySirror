# ExHibit 2011 and late-resident operations, 2026-11-30

Scope: the 2011 resident (Midori no Umi) and the two late residents (Stray
Sheep Vol. 1 and Vol. 2). Handlers were read from the original
`resident.dll` files in IDA; no game was launched.

## Implementation

- Late dispatch reuses a 2011 handler only after comparing both decompiles.
  Late layer aliases resolve through `layer_late` (printer layers 138/139/141,
  marker 143).
- 2011 and late controls: `cmdDefCtrl2` panels drive the shared toolbar
  (3-cell buttons, 6-cell toggles, auto/skip roles from flag bits 27/28 or
  modes 14/15); `cmdCtrlView` (0x13) fades them over sreg 19/20.
- `cmdExitFaceUp` (0xf3, 2011) expands to a snapshot or colour cover, the
  scene rebuild (removal, CG draw, clear-all, six actor entries) and a timed
  cover removal with optional audio fades and printer clear.
- action250 reads RNF settings (`A`, `F`, `R`, `S`, `L`, `M*`, `@`); actions
  314, 158, 264 and 333 are retained, the others go through the action table.
  Late action328 also sets system flag 24.
- Late: printer areas (colour, image and bare frames, ruby fields,
  `isNoPrintName`), first-open style install from sreg 14, character and body
  definitions (431 fields), action269 shortcut files, action338 conditional
  sound lists, `cmdSetHitwaitMark`, actions 242/280/123, service 46 range fill,
  block message (0x0c), `cmdBillboard` sources 0–3, `cmdRemoveBillboard` modes
  1–3 (rule masks as a byte-rule transition), `cmdDraw` with view-relative
  resampling (flag 0x400000), dialogue (0x1c), characters (0x21, 0x25,
  0xfc/0xfd), moves with late interpolation modes 0–5, fades, music,
  scenario transfer and block entry flags 0x10/0x20.
- Portrait effect 9 (2011 and late) crossfades the draw-slot lanes on fade
  channel 2 asynchronously; clears with effect 9 fade out.

- Second pass (same date). 2011 and late: dialogue with ruby, `S`, `T` and
  `E` markup and say flags 0x4/0x8, the late three-string say with its timed
  message explain group (run as an inline expansion while the say waits),
  dialogue voices from the AiFS bank with the 2011/late voice volume rules,
  cmdDraw over the whole TmAsyncDraw effect table with the sixteenth-word
  audio fades and text clear, the retained source rectangle (0x40000),
  colour ids and 2011 flashback forms (-2/-3), rule-image billboard removal
  with named images, mirrors and stretch, mosaic (0x110), script views
  (0xcb–0xcf, 0x5a, 0x41), movie string forms (0x70–0x72), the native
  2011/late save path for block messages and save/load actions, clip and
  clipper commands, face-up (0xf2), temporary frame hiding (0xdf/0xe0).
  2011: question window 0x15 (format 3), set/wait volume (0x3b/0x3c),
  snapshot blur (0x57 flag 1) and 0x58, effect voices and `@randomSet` in
  0x38/0x3a, the voice stop of 0x39, system-register flush (assignment flag
  0x100). Late: environment voices (0xf0/0xf1), done flags (0xbd), demo time
  keeper (0xc0/0xc1), input layer control (0x8b), stop loop (0x37),
  fade-out event (0x4e) and empty move fields.

- Fourth pass (same date). Both residents: the CG gallery (cmdCgMode
  0x84: tables, RNF settings, page thumbnails as select items unlocked by
  seen CGs, counts, and a viewer that walks an item's sequences — CGs,
  characters and videos — forward and back until cancelled), the replay
  gallery (action265 pages, lookups into a text and a number register,
  scene-seen gating), save/load permission (151), auto/skip cancel
  (164/166), voice stop (195), delayed-fade exit (255), layer-group hiding
  (263), cmdQuake over aliased layers, raster 0x93–0x96, still 0x61/0x62,
  surface properties 0x1000000 (luminance tint over the shared
  `luma_lookup`) and bits 0–1 (transparent container), layer-list
  snapshots without the viewport. 2011: the image paste of service 51,
  cmdCopyLayer 0xf8, cmdDrawZoom 0x4c as clip/billboard records, blink
  0x66, layer filter 0xef (shared layer filter), zoom snap 0xff (snapshot
  with the shared radial blur), face-up 0xf2 as cover/close-up records,
  blur flags 0x32/0x34, enter-characters flag 1, leave-character times and
  mode, actor draws keeping the slot position and effect-1 clears, colour
  filter mode 1, the animation delta limit and scene-surface deltas,
  exit-face-up environment-voice fades, layer push/pop (345) and the
  action350 chapter selector and hint chart. Late: cmdPrepareSelectItems
  0x10b and the select loop 0x5c/0x5d over script-view groups,
  cmdDrawLayer 0x4b, manpu 0x101 (character-anchored delta), focus 0x107
  (nine-tap layer filter per depth block, CG blur for the background),
  cmdFrame 0x10c, raster 0x113/0x115, question format 6, cmdRetMessage
  0x1d, block flags 0x50000 and move interpolation modes 4/5.

## Compilation

`cargo test --release -p crysirror-exhibit`: 200 passed, 6 ignored (local
installations) after the fourth pass (191 after the second).

## Behavior evidence

Static only (`corpus_parser_census`, which also parses every composite
expansion and every message explain group). Rejected records after the
second pass: Midori 123 of 51,797, Stray Sheep Vol. 1 161 of 16,815, Vol. 2
157 of 15,516 (first pass: 841, 1,263, 1,619). After the fourth pass every
record of all three installations parses: Midori 0 of 51,797, Vol. 1 0 of
16,815, Vol. 2 0 of 15,516. No rendering, audio or input was observed in a
running game. The v1 Famisupi census went from 119 to 91 rejected records
with the nine-word cmdExecSelectItem and cmdCtrlSelectItem mode 2.

## Runtime smoke (headless player, 3000 frames, no input)

`crysirror play <install> --headless --frames 3000`. Before the fixes below
none of the three v3 installations got past their definition scripts:
late transfers required the Midori checkpoint layout, the end of defChara
had no handoff to the INI `entry`, and `settings.init.rnf` held 40
directives no handler accepted (@315–@318 volumes, 2011 A252/A305, late
A073/A167/A199/A254/A303/A304/A327/A335/A338/A341). A settings census
(`settings_files_apply`, opt-in) now applies every `res/c/*.rnf` of the
three installations without a failure. A first background fade now
blends from the native black viewport, and absent glitch/blur layers are
no longer removed.

Results after the fixes: Stray Sheep Vol. 1 reaches its title menu with no
error; Midori runs 3000 frames through its logos without an error; Vol. 2
stops when its opening movie (`res/g/ev/op2.wmv`) needs WMA Lossless audio
(format tag 0x0163), which the shared WMA decoder lacks. Menus, the
galleries and story playback were not driven (no input track).

### WMA Lossless (format tag 0x0163)

`crysirror-codec-wmv` gained `wma/lossless.rs` (LGPL-2.1-or-later, following
FFmpeg n7.1 `wmalosslessdec.c` and the C `lossless_audiodsp.c`), selected by
`AsfWmaDecoder` and admitted by `crysirror-video`'s ASF audio check. Like
upstream it rejects arithmetic-coded tiles and parses but does not apply the
bV3RTM inverse LPC. Compared with `ffmpeg -f s16le` (FFmpeg on this
machine) the decoded PCM of Vol. 2's `res/g/ev/op2.wmv` (10,290,000 samples)
and `res/g/ev/02/0298.wmv` (632,100 samples) is byte-identical, including the
frames drained at end of stream. `cargo test --release -p crysirror-codec-wmv
-p crysirror-video`: 38 passed. Vol. 2 headless with a click track then ran
6000 frames without an error, past the opening movie into scenario
`2_05_02_000`. Audio output itself was not heard (headless, no device).

### Runtime fixes and the configuration screen, 2026-12-01

Headless runs of Stray Sheep Vol. 1 with a click track (`--input-track`)
stopped, in order, at the following points. Each was fixed:
- `1_01_00_000+0x85fb`: engine-built animation lanes (`Spec::single/many`)
  carried panel slots that `Animations::begin` resolved again as native
  layer ids. Under the late alias table, slot 52 became 139. Such lanes are
  now marked resolved.
- `1_01_00_001+0x1274`: cmdLeaveCharacters 0x2000000 (late 0x181150) also
  clears the draw slots that show listed characters.
- `1_01_00_002+0x4e4`: late move programs interpolate through
  sub_1022DC80 (sub_10094340), modes 0..=5.
- `1_01_00_002+0x22db`: a mosaic removed its overlay even when it had never
  put one.
- `1_01_00_003+0x24f7`: the page-wait marker used host id 256 + 55, the
  same id as portrait slot 55. Removing the marker after each line deleted
  that character. The marker now has its own id.

After these fixes an 80,000-frame run got past all of the above into
`1_01_00_004`.

Configuration screen (`config_screen.rs`, action104 → RetouchSystem::config
late 0x194ac0):
- It opens from the title view item and from the in-game toolbar.
- Pages, buttons, check buttons (six cells in one row), sliders (types
  4/5/6, with their number displays), relate popups and marks, and
  register-conditioned draw lists are implemented.
- Value sources follow sub_101BFEE0.
- Actions 51, 57, 58, 61, 62, 63, 64, 65, 70, 71, 72, 145, 250, 251, 254 and
  341 are implemented. 123, 124 and 252 are host-owned no-ops.
- `@isPlay` and `@isCheck` follow calcFunction.

Observed, headless at 1920×1080 (Vol. 1, Vol. 2) and 1024×576 (Midori):
- Every page of the three layouts renders.
- Tabs switch pages.
- A slider click moves the BGM volume from 50% to 74%.
- Reset to defaults reloads `settings.init.rnf` without error.
- Return resumes the title selection.

Not reproduced:
- action107: the per-character sub dialog from `settings.sub.rnf` in Midori.
- Test play.
- The text sample and the relate description text.
- The voice-set sound selection of action057 0x10000.
- Writing the native system file when the screen closes.

Full screen and window size are not available from the VM.

Not yet implemented: Famisupi (v1) title native call 2, which is
RetouchSystem::load, the native load screen with save restore. Calls 3
(restart), 24 (execLoad) and 25 (URL with dialogs) are also open.

## Deviations and open work

- Mosaic cells use the shared quantized-UV distortion anchored at the top
  left and sampled at the cell origin; the native bottom-up surface anchors
  at the bottom row and samples by the position mode.
- cmdSetVolume ramps are the shared stereo post gain relative to the gain
  the buffer started with; the voice lane (3) is rejected.
- The 2011 blur uses the background CG, not the composed scene surface;
  the CG-surface/clip/copy-back forms (flags 0x32/0x34) take the same path.
- Dialogue voices skip the positional correction of entered characters
  (`correctVoice`). The late system file is not written; each late flush
  is counted in `deferred_native_system_flushes`.
- CG gallery viewer: no icons, number or page indicators, gestures or
  zoom of large CGs (they draw at the origin); the right button ends the
  view instead of hiding the controls. Video items do not pause and resume
  the music. Page erases fill with the parent's clear colour.
- Replay entries' eighth field (a text for a layer) is not drawn; no
  authored entry has one.
- Select items of the late residents (0x10b, CG/replay pages) are script-view
  items: hover cells and decide sounds follow that path, the wheel class is
  not reported and the 500 ms closing pause is not kept.
- cmdDrawLayer's bit 7 is read as an alpha-only draw and cmdDrawZoom's
  rectangles as background clips; the late raster wavelength is the layer
  height; cmdFocus and cmdZoomSnap use the shared nine-tap and radial
  blurs; blink cycles are linear rise/hold/fall/hold; layer filter type 3
  tints exactly only for grey colours. Manpu deltas play on one reserved
  slot and share the animation delta lane; scene-surface deltas use slot 0.
- cmdRetMessage draws nothing because each say starts its own page here.
  Colour filter mode 1 recolours entered characters on their next draw.
- action350: the chapter selector omits the progress marks and hover
  descriptions; the hint chart omits captions and the preview transform.
- The 2011 face-up and question extensions admit only the authored flags
  and defaults.
