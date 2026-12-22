# YU-RIS / ERIS stock loose-project compatibility

## Evidence inputs

[Firstia official downloads](https://yu-ris.net/download/), locally unpacked
as conventional unprotected distributions. The β3 self-extracting download
was read as a plain embedded 7-Zip archive without executing the stub. No
script, game asset, Windows executable, or test capture is distributed here.

| Release | Authoring package | SHA-256 |
| --- | --- | --- |
| β3 0.285/0.85 | [Vector LZH](https://www.vector.co.jp/download/file/win95/game/fh478684.html), dated 2009-04-22 in the [author’s β3 history](https://yu-ris.net/history/index_b3.html) | `f50666a79a8efe59c7089b574c5f75f403e4729a7eaaa14201122f9cd43a25f8` |
| β3 0.292/0.92 | Self-extracting original released 2010-05-16 | `5dd0ba7b08ff9c92d344477f3bcfebf3a45062cabf04755f0892ac260330fd40` |
| β4.5 0.466/0.19 | LZH original released 2014-11-05 | `111c819860cf99635b3f88424786b747f59d3699a3a6d3d6719cb254b44a6c1b` |
| β4.7 0.479/0.14 | ZIP original released 2021-10-31 | `75e9e6863eaa41158d7e6af5982bf8e7207521ed3ebdc39c004b8ea853c6c3e8` |
| β4.8 0.495/0.32 | ZIP original released 2026-09-30 | `eac034dbf55551d4a037c97830916ba1f2e0fdccc1a6c143dcd9874a92f964f8` |

## macOS arm64 release runtime, December 21 2026

Run the test with the absolute original unpacked `システム` directory. The
runtime owns the scenario, host layers, input, logical audio and save
store; it does not run vendor Windows executables.

| Release | Original loose authoring route | Compiled loose `ysbin/.ybn` | Packaged `.ypf` | Commercial distributions |
| --- | --- | --- | --- | --- |
| β3 0.285/0.85 and 0.292/0.92 | Title artwork and authored BGM; four visible first-run choices; return to title; fresh-process snapshot restore and the selected original dialogue | Not implemented/tested | Not integrated/tested | Not tested |
| β4.5 | Original title and epilogue, nested choices, Basic BGM and fresh-process restore into the next SE line | Not implemented/tested | Not integrated/tested | Not tested |
| β4.7 | Original title and epilogue, nested choices, Basic BGM and fresh-process restore into the next SE line | Not implemented/tested | Not integrated/tested | Not tested |
| β4.8 | Same route; stock optional-module scenario text is indexed recursively. E-mote execution itself is not tested | Not implemented/tested | Not integrated/tested | Not tested |

```sh
# Run once per original β3 0.285/0.85 or 0.292/0.92 package.
CRYSIRROR_YURIS_LEGACY_REFERENCE='/path/to/beta3/システム' \
  cargo test --release --locked -p crysirror-yuris --test official_loose -- \
  --ignored --exact official_legacy_title_choice_and_restart

# Run once per original β4.5 / β4.7 / β4.8 package.
CRYSIRROR_YURIS_REFERENCE='/path/to/beta4/システム' \
  cargo test --release --locked -p crysirror-yuris --test official_loose -- \
  --ignored --exact official_stable_sample_title_choice_and_restart
```

The β4.8 stock route needed two specific compatibility changes: transition
0 remains a crossfade even with a named placeholder and width 0; and
E-mote menu targets are located in nested user source files. Those targets
are indexed, not a claim of rendering or playing the E-mote animations.
The official [history](https://yu-ris.net/history/) distinguishes its
folder-definition correction from SSE. An independent generated-audio
test specifies separate non-default directories for EBGM and SSE, and
tests admission and stop on their distinct CrySirror channels. This test
does not claim comparison to the old release's mixer or a speaker-device test.

## CrySirror desktop player smoke

Built the native release player on Apple M4 Max (Metal), without optional
desktop features. For each of the five original loose project roots,
`crysirror play ROOT --detect-only` reached the correct ERIS profile and
`crysirror play ROOT --headless --frames N --data-dir DIR --capture FRAME.png`
rendered the title; a second run with `--input-track TRACK.json` rendered
original dialogue. Captures were 800 × 600. The restart/save checks above
were exercised in the runtime suite, not in this desktop smoke.

```sh
cargo build --release --locked -p crysirror-desktop --no-default-features --bin crysirror
```

| Release | Recognized scripts | Desktop title path | Dialogue reached by scripted keys |
| --- | ---: | --- | --- |
| β3 0.285/0.85 and 0.292/0.92 | 6 each | Legacy title | `ERISとYU-RISを連動させるサンプルです。` |
| β4.5 | 12 | `Title(4001)` | `ＢＧＭを再生しました。` |
| β4.7 | 12 | `Title(4001)` | `ＢＧＭを再生しました。` |
| β4.8 | 18 | `Title(4001)` | `ＢＧＭを再生しました。` |

The Vector archive passed its LZH integrity check, and 79 loose YST
files were present in the sample. 0.285 is admitted by the existing
legacy `eris092` adapter profile. This is an internal profile name,
not a claim that the original 0.85 executable was 0.92. For 0.285 the
native headless Metal run reached the original title at frame 300 and
the original minigame dialogue at frame 400 through the same input track.

The earlier desktop logs recorded one active audio source at the β3 title and
the β4 Basic dialogue; headless checks do not validate hardware playback.
A synthetic launcher check also confirmed that an invalid legacy title
marker does not match and that a nested scenario symlink outside the
game root is rejected.

## Legacy standing portrait checkpoint

The β3 sprite tutorial's original named actor macro resolves through
`UserDefine/macro.txt` to `_ST`. The adapter reads the original folder,
per-actor location, and fade declarations from `立ち絵定義.txt`. For the
documented two-image form, CrySirror uses two owned image layers at the
scripted location, with the expression above the body. The queued
portrait is published at dialogue, wait, or background boundaries.
This does not execute the original Windows macro interpreter.

The focused test selects the stock sprite tutorial from the title,
then checks that the body is at (200,104), expression 21 is present
with the first original line, and expression 03 replaces it on the
next real Enter without replacing the body. It also checks that the
script's BGM is active. The macOS arm64 release suite passed both legacy
routes on each of 0.285 and 0.292, and the existing β4.5, β4.7, and β4.8
routes also passed (seven executions total). The shared transition is not a measurement of
the vendor framebuffer's compositing or timing. Position keywords,
body-only variants, the subsequent `LSP` tutorial, and the later
minigame handoff are outside this checkpoint.

## Legacy sprite movement and opacity checkpoint

The adapter reads unchanged β3 tutorial commands and schedules simple
sprites over owned CrySirror layers, above standing portraits and below
the message window. `LSP.CG`, `LSP.XYL`, and `LSP.A` stage artwork,
top-left motion, and 0–256 opacity. `LSP.START` publishes the staged
values, `LSP.WAIT` blocks until the active tracks finish, and `LSP.DEL`
removes the layer. Active show state is not currently snapshotable.

The Runtime test covers the stock image placement, midpoint during the
two-second move, a non-skippable wait, half opacity, fully transparent
but still live, reappearance, concurrent position and opacity tracks,
and explicit deletion. macOS arm64 release passed 3/3 on each of
0.285 and 0.292 and 1/1 each across β4.5, β4.7, and β4.8 (9/9).
The same test now also exercises the stock 20-second motion across
dialogue advances, the subsequent wait, normal/add/subtract modes,
and centered zoom from 100% to 250%. It checks a separate centered
shift with zoom, then verifies the image shrinks about the scripted
center before deletion. Both β3 originals reached the first line
of the frame-animation section. The shared compositor is used for
blend and geometry; these are layer receipts, not pixel captures
or original save parity. Frame animation, additional blend modes,
and skip-mode controls remain outside this checkpoint.

## Legacy numbered sprite frames

The bundled β3 manual documents numbered files (up to 99) and an
explicit period in milliseconds. The accompanying update history dates
the frame commands to 0.243/0.45; this is documentation, not a test of
that release. The adapter stages those assets and only starts frame
selection when the original script issues both `LSP.ANSTART` and
`LSP.START`. A frame update replaces the owned layer's image via the
CrySirror compositor, without rebuilding other layers or interrupting
position, opacity, or zoom tracks. Frames repeat in this implementation.
Where the script omits the frame period, the adapter uses a 100 ms
fallback; the vendor default and exact loop-boundary timing are not
established.

The stock tutorial check covers the unchanged first image before start,
100 ms frame progression, animation during a three-second move and
fade, and two separate live animated layers immediately before
`LSP.FINISH`. It does not validate pixel parity, original animation
termination semantics, the later three-layer demo, or the staff roll. The macOS arm64 release
verification passed 3/3 on each β3 package and 1/1 on each of β4.5,
β4.7, and β4.8 (9/9 overall).

## Legacy forced sprite finish and three-layer demo

The stock tutorial describes `LSP.FINISH` as forcing each running
production to its end state. CrySirror settles only that sprite's
position, opacity, and zoom to their authored endpoints without
deleting it. A repeating image sequence has no documented terminal
frame in the bundled β3 guide; the adapter intentionally holds the
image sampled at the finish tick. This frame choice remains unverified
against the Windows player.

The unchanged 0.285 and 0.292 tutorial routes exercise the pair of
forced finishes, inspect both owned layers on that tick and after
advancing again, then reach the later demonstration of two animated
sprites plus one still. The three layers retain distinct positions,
image clocks, and bounds while moving. Release macOS arm64 route and
regression tests: 3/3 per β3 package and 1/1 per β4 release (9/9).
Nothing here establishes equal-Z behavior, original save parity, or
coverage of the later staff roll.

### Metal presentation observation

A release desktop build on Apple M4 Max replayed the same keyboard
track on both unchanged β3 packages, capturing 800×600 at frames
3625–3630 and 3646–3647. The VM reached the authored forced-finish
dialogue, with the two sprite top-left positions at (20,150) and
(540,300). The finished sprites did not immediately appear static
in consecutive captures: the simultaneous portrait change still
uses a **whole-canvas** 250 ms crossfade, visible in the sprite-only
region even with their layer state settled. After the fade cleared,
the full frames 3646 and 3647 were byte-identical in decoded RGB for
each package. In the right sprite crop (606,300)–(756,420), 14,155 of
18,000 pixels changed by at least 8/255 in one RGB channel from the
pre-finish capture to the settled output. This is evidence of the
CrySirror presentation limitation, not original Windows framebuffer parity.

### Isolated portrait correction

CrySirror's shared subtree crossfade now owns the two portrait inputs.
Both use group roots with the same logical bounds: the previous poses
are staged under a temporary visible root, and the canonical new poses
serve as its hidden source until the engine-clocked fade completes.
The host's client-local layer query supplies the previous image
descriptors. There is no copy of the composed screen and no new drawing
implementation in the VM. Repeated identical poses leave the current
fade alone. Changed poses arriving mid-fade use the previous requested
pose as the next starting pose; continuously blended retargeting is not
claimed. Background transitions still use their original full-scene
path. Runtime tests inspect the new crossfade at the stock FINISH
dialogue, check that no full-screen transition was opened, and check
that the old root is retired while the two finished sprite states
remain unchanged.

The macOS arm64 release tests passed 3/3 on 0.285, 3/3 on 0.292,
and 1/1 on each β4 release (9/9). The Apple M4 Max Metal replay used
the same unchanged tutorials and keyboard track as the earlier
baseline. For each version, the right-sprite-only crop changed in
14,226 pixels from frame 3625 to the FINISH frame 3626 and in zero
pixels between every subsequent sampled pair through frame 3647.
The portrait region still changed on each of the first four
post-FINISH intervals. This verifies immediate sprite settlement
without removing the portrait fade; it does not establish original
Windows framebuffer parity.

## β3 tutorial completion and staff roll

Both unchanged loose samples now finish the original sprite tutorial. The
authored `@G.I(1)=1` enables the fourth entry in the five-option menu.
A CrySirror snapshot at that menu preserves the flag; after restoring
into a new Runtime instance the entry still selects the original roll.

The same release test checks the roll at the authored (432, 620) start,
the (-1140) vertical endpoint, the delayed entrance of the second
background, the midpoint of the last five-second black overlay, sprite
cleanup, and return to the unlocked menu. Holding Ctrl and pressing Enter
did not shorten the authored 20- and 30-second unskippable waits. Global
integer state is scoped to the CrySirror snapshot, not an original
persistent global save file. LSP skip mode is exercised for timed waits,
not for every original animation acceleration path.

Release Runtime: 3/3 tests per β3 package, and 1/1 each on β4.5,
β4.7, and β4.8 (9/9 total for this staff-roll checkpoint).

The exact release desktop build at `bc6e9103` also replayed both unchanged
projects on Apple M4 Max Metal. The 800 × 600 captures cover the unlocked
menu, background changes and scrolling, and the last fade; both logs show
the original five-entry menu again at frame 8301. On each release, measured
mean RGB decreased from (181.4, 177.9, 218.7) at frame 8000 to
(93.8, 90.3, 110.6) at frame 8210 during that fade. This was offscreen with
output audio disabled; it is not original Windows framebuffer parity.

## β3 original mouse maze

Both original loose samples enter their YST maze from the ERIS choice
menu. CrySirror temporarily drives its existing native YST runtime,
resolves assets through the same host, and returns to the authored ERIS
label and branches using local result 101. The offscreen release Runtime
test verifies that hovering over a transparent start pixel does not
start the maze, an opaque start pixel does, movement reaches the sprite,
the authored wall and goal probes give distinct failure and success
dialogues, YST layers are removed, and both branches return control to
the ERIS menu. No original scripts or assets were modified.

Release Runtime: 4/4 for each β3 package and 1/1 for each of the three
β4 packages (11/11). The exact desktop build at `e0ac096d` additionally ran four offscreen
800 × 600 Apple M4 Max Metal paths: win and loss on each original release.
Each replay recorded the start and moving maze frames and reached the
matching ERIS result dialogue. The 670→708 captures differ in 98 pixels
per run; the 708→840 handoff changes the full frame. These captures end
at the matching dialogue; the return to the menu is a Runtime test.
This is not original Windows framebuffer parity. In-flight handoff
snapshots are intentionally unsupported, and the sample's short inline
color/size hint uses the default text style.

## β3 Basic introduction date panel

The unchanged 0.285 and 0.292 Basic introductions reach the first original
dialogue. The release test checks the actual four PNGs from the original
main design: backing (0, 20), July (10, 34), day 21 (76, 34), and Friday
(148, 34). A fresh Runtime restores the visible four layers and the
original dialogue from a CrySirror snapshot. 5/5 tests per β3 version and
1/1 per β4 version (13/13 overall). An exact desktop build at
`094ec308` captured both original Basic introductions at 800 × 600 on
Apple M4 Max Metal, with the original first dialogue and the four
authored date positions in both runtime receipts.

## β3 inline dialogue color and size

The original Basic line now preserves the normal prefix and suffix around
the cyan TC span, and the following authored line uses the default style.
The original maze hint uses its authored `TX.SIZE.LL=48` for the cyan
star and the normal size/color immediately after it. The exact unchanged
routes were checked on both original archives in release Runtime (13/13
including the existing routes and three β4 controls). Styled runs reuse
the host font's advances and ascent for wrapping/baseline alignment.
This checks solid TC, line-local reset and the named inline TS case;
it does not establish gradients, independently sized axes, standalone
TS commands, full Basic tutorial completion, or original Windows parity.

On the exact a14cad00 desktop build, Apple M4 Max Metal captures
confirmed the visible styles on both versions. The Basic dialogue crop
had 0 → 541 → 0 cyan pixels across the preceding, styled, and next authored
lines (frames 550/580/620, threshold R < 65 and G/B > 160). The maze hint's
cyan star contributed 623 pixels using the same threshold.

## β3 Basic portrait positions and standalone size

On both unchanged β3 archives the Basic tutorial now executes the
standalone TS command at its authored 32, 48, and 16 sizes and resets to
the normal size on the following unstyled line. The original position
declarations move the body to x=400, 0, 200, 178, 156, and 134 for
R/L/M/P13/P12/P11, respectively. Release Runtime regression: 13/13.
This checkpoint does not cover the next same-line dual-actor scene,
the rest of Basic, or Metal output for this new segment.

## Remaining distinctions

- The stock archive downloads do not contain ready-to-run YBN/YPF witnesses.
  [The author's publishing guide](https://yu-ris.net/manual/eris/html/tutorial/chap07/04.html)
  documents generating `ysbin` in release mode and separately creating YPF.
  No verified non-protected compiled or packaged sample was available.
  Existing generic archive-format inventory is not a player acceptance
  result. No protection bypass, archive reader hookup or commercial execution
  was performed.
- The beta-3 loose ERIS route does not establish behavior of independent native
  YST samples, full dialogue graphics, arbitrary mini-games, native save formats, or
  Windows-native persistent globals. The beta-4 routes do not establish
  arbitrary scenario, rendering, or layout equivalence. Unimplemented
  commands still fail visibly. Save/restore uses CrySirror snapshots only.
