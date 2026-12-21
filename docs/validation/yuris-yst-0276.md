# Standalone YU-RIS 0.276 loose YST profile

This is a distinct native adapter for standalone YST, not another ERIS profile.
The launcher requires a root-level `config/projectconfig.txt` containing a
recognized `SYSTEMMODE` canvas declaration and original
`script/system.yst` with a `SYSTEM_START` label. It restricts discovery to
bounded loose `.yst` paths inside the source root. The VM loads original CP932
source, follows the authored labels and control flow, and delegates raster
assets, text, visibility, transforms and clipping to CrySirror's shared layers.
It does not run a Windows executable or a vendor interpreter.

## Reference

Firstia’s [official 0.276 YST demo bundle](https://yu-ris.net/download/) is
external and is not redistributed. The developer release advertises MD5
`7E7649A5E78FEA50F3FE5369BC1B9FE4`. Use the original unpacked `sample_005`
directory for the scale/rotation test. No executable or packed assets needed.

```sh
CRYSIRROR_YST_0276_REFERENCE=/path/to/sample_005 \
  cargo test --locked --release -p crysirror-yuris --test official_yst \
    -- --ignored --exact official_standalone_scale_rotate_and_halt
```

The release Runtime check passed on macOS arm64 (December 21, 2026):
the original Japanese first page remained until input, its second page
advanced into the 150-iteration scale loop, and the same script continued
through rotation, opacity, the interpolated benchmark text and its authored
`END[]`. Host layer admission resolved the sample's original JPEG. This
validates the scale/rotation route, not pixel parity with original YU-RIS.

This initial checkpoint did not establish general native YST compatibility:
original disk save/snapshot formats, custom text macros, movie/Flash and
general native cursor/window behavior were outside that verification. The supported
text path uses an authorized host font and host-owned advance wait; native
glyph pacing and original Win32 text-layout parity are unverified.
Script frame waits use the CrySirror simulation clock. Benchmark timings are
not comparable to the original Windows measurements. Unsupported executed
commands and unsupported project options fail visibly. Recognition alone is
not run compatibility.

## Original bundle sweep and actual Metal captures

December 21, 2026, macOS Apple M4 Max, CrySirror release desktop player from
the first standalone implementation (`9e67ecc5`, before pointer support).
The bounded no-input probes each requested 45 frames. Recognition is only
bootstrap admission. Those that returned an error did not write a successful
frame capture.

| Demo | Detected | 45-frame no-input result |
| --- | --- | --- |
| 001 | Yes | Unimplemented conditional `ELSE[expr]` chain, source link |
| 002 | Yes | Inline assignment and same-line block terminator not separated, source link |
| 003 | Yes | `G_INT` indexed-array declaration |
| 004 | Yes | `G_STR` declaration |
| 005 | Yes | Original first page rendered, then waiting for advance |
| 006 | Yes | `FONT[NAME=...]` not handled by this initial build |
| 007 | Yes | Inline assignment and same-line block terminator not separated, source link |
| 008 | Yes | `INT` indexed-array declaration |
| 009 | Yes | Native `FLASH` command not implemented; no SWF shipped in this demo |
| 010 | No | `RX=0 RY=0` requests monitor-sized startup; no such native profile yet |
| 011 | Yes | Native `FLASH` command not implemented |

Separate `crysirror play --headless --input-track ... --capture ...` runs of
005 produced five 640 × 480 images on the Metal backend. The original first
text page is visible at frame 90; scale frames 155 and 175 differ at 102,934
RGB pixels, and rotation frames 380 and 400 differ at 73,591 RGB pixels inside
the 320 × 240 clip at (160, 100). The differences establish native animated
output, not parity with an original Windows rendering.

## Standalone drag route

A second release Runtime check passed on the original `sample_006`. It
starts at the original YST text and image, opens the project's own PNG,
and exercises its drag loop without rewriting that script. A press on the
image's transparent corner does not acquire a drag, even after the pointer
moves to an opaque pixel while still held. A fresh press at (50, 50),
movement to (90, 80), and release left the shared image layer at
(40, 30) with its original 240 × 180 extent. Moving the pointer afterward
does not move the layer. The test reads already-decoded alpha via a scoped
CrySirror resource job, not screen capture or placeholder collision geometry.
The uninstalled author-selected Windows font leaves the fallback face active.

```sh
CRYSIRROR_YST_0276_REFERENCE=/path/to/sample_005 \
CRYSIRROR_YST_0276_DRAG_REFERENCE=/path/to/sample_006 \
  cargo test --locked --release -p crysirror-yuris --test official_yst -- --ignored
```

Both expected original routes passed in the same release Runtime suite.

The desktop release build at `ccf8d447` was separately launched on Apple
M4 Max/Metal with the original 006 demo and a replayed pointer timeline.
Four 640 × 480 captures show the transparent press matching the initial
frame, the opaque drag shifting the layer to (40, 30), and the release
frame matching the dragged frame after pointer motion. Layer dimensions
remained 240 × 180 and both pairwise visual equality checks were exact RGB
equality. This is native pointer/alpha/render evidence, not a Windows
pixel-parity comparison.

## Historical source-link checkpoint (`f920a243`)

The original 002 and 007 scripts now pass source linking and execute their
boot instructions. The tokenizer separates a scalar or string assignment
from the following native command, including semicolon-separated assignments
and trailing `IFEND[]`, without confusing quoted text or array subscripts.
This checkpoint did not yet add string or array execution. At that revision,
002 stopped at `MENU` in `sub_menubar.yst` and 007 stopped at `TASK` in
`sample.yst`. The subsequent task/menu implementation below supersedes
those frontiers.

At the checkpoint, the release Runtime suite passed 3/3 (two interaction
tests and the expected-failure test covering 002 and 007), and release unit
tests passed 13/13 including the tokenizer.

## Original menu and text-analysis tasks

The [official TASK reference](https://yu-ris.net/manual/yu-ris/html/basic/task.html)
defines cooperative execution with higher priorities first and SYSTEM at
priority 100. The new adapter runs bounded owner-thread fibers, keeping
individual script positions, loop/call stacks, variables and timer waits.
The main scenario can wait for input while other tasks run. Equal priorities
use a stable CrySirror tie-break; there is no claim about original tie order.
The [official menu documentation](https://yu-ris.net/manual/yu-ris/html/menu/menu.html)
defines hierarchy, checked/disabled state and activation codes. CrySirror
retains the authored menu tree, binds it through `WINDOW MENUID`, dispatches
owner-scoped events to `_MENUCODE`, and owns modal rendering/input. Its
dialog result resumes the waiting task, not the main dialogue.

The macOS arm64 release Runtime tests, run on untouched official data, verify:

| Demo | Verified | Not established |
| --- | --- | --- |
| 002 | Original introduction; authored menu item traversal to Help / About; exposed original About modal; closing it did not advance the script; original Exit / Yes caused the menu task to reach `END[]` | Main demonstration after the introductory page, including macro-driven choice, imagery and shake |
| 007 | Original text pages; separate running analysis task counted visible characters, updated its transparent overlay through shared layers, advanced the sample's own icon images during the main input wait and reached the authored ending | Win32 glyph pacing, original long/wrapping text layout and platform parity |

The independent body of the 007 analyzer uses the source script's own strings
and operations. Short-line cursor positions come from the same scoped font
metrics as rendering; no hardcoded character count, image positions or
source rewrites are used.

```sh
CRYSIRROR_YST_0276_REFERENCE=/path/to/official-bundle/sample_005 \
CRYSIRROR_YST_0276_DRAG_REFERENCE=/path/to/official-bundle/sample_006 \
CRYSIRROR_YST_0276_BUNDLE=/path/to/official-bundle \
  cargo test --locked --release -p crysirror-yuris --test official_yst -- --ignored
```

On hosts without the macOS system-font candidates, set
`CRYSIRROR_YST_TEST_FONT` to an installed CJK font for the bare Runtime
text-metric test. No title assets or fonts are bundled. The Runtime suite
passed all four original behavior routes, including 005/006 regression.

The desktop release at `086af1b4` was then launched independently on Apple
M4 Max/Metal via `crysirror play --headless`, with offline input replay and
the engine's retained menu enabled for the capture. Eight 640 × 480 captures
confirm the following application behavior:

| Demo | Frames and observed state |
| --- | --- |
| 002 | 55: original introduction and menu; 90: original About dialog; 140: original Yes/No exit confirmation; 175: halted after choosing Yes from the original dialog. |
| 007 | 25: original first page counted 13 characters, indicator icon 03; 47: same page and count, icon 05; 95: second page `あいうえお`, count 5; 140: ending page and native halt. |

These are native application captures, not a Win32 pixel-parity comparison.
002's macro-driven demonstration after the first page was not validated.
At this revision a separate desktop 004 probe advanced past its initial
`G_STR` but stopped on the original `TASK[NO=1 #=SAVETASK]` at
`script/sample.yst:11`. That boundary is superseded below.

## Original task position rewind

The [official TASK semantics](https://yu-ris.net/manual/yu-ris/html/control/task.html)
allow a task to set another task’s saved script position. The 004 sample starts numbered task 1, stores SYSTEM's script position in
an original global string slot, and lets the numbered task restore that
position when the shared right-button state is positive. CrySirror keeps
the saved data opaque in the string slot; it restores the next script
operation and its call/loop context, and releases the target fiber's
outstanding wait. Plain text cannot be supplied as a program counter or
used to print a position.

This is in-memory script-position restoration, not a whole-game snapshot.
It does not overwrite variables, layers, the host save mount, or other
tasks. The original script reexecutes the commands that restore its
background and dialogue. Serialization, compatibility with original
disk saves, and other `TASKINFO` query modes are outside this test.

The release Runtime test used untouched 004 input: it reached the second
original background, held and released the actual right button, verified
that the introductory dialogue and first background returned, then went
forward again through the third background and the authored `END[]`.
All five original Runtime routes passed with this change.

The `d3860057` desktop release also ran on Apple M4 Max/Metal through
`crysirror play --headless` with original 004 assets and pointer input.
Five 640 × 480 captures at frames 40, 95, 140, 230 and 310 show the initial
`back2`, the second `back3`, the restored `back2`, the third `back4`, and
the ending respectively. The initial and restored PNGs were byte-identical
and the final native receipt reports halt. This compares the CrySirror
frames on either side of the rewind, not with a Win32 rendering.

## Original mouse maze

The 008 route uses its original two 17-element, zero-based integer arrays.
Their 16 authored offset pairs determine actual colors in the stage and
the alpha-covered area of the goal. The shared image loader decodes the
original GIFs, while the native layer compositor applies the script's
multiply mode. The visible/hidden cursor commands publish real owner-scoped
UI state; mode 1's historical inactivity timeout remains outside the scope.

The release Runtime test confirmed that the transparent start corner did
not admit play. A visible start pixel did; on a stage location with a
nonwhite center but white pixels under the bottom row of probes, the
original loss animation shook the layer and returned to ready. After
restarting, the pass reached a goal edge where only the (+6, 0) probe is
opaque, shook the layer again, and halted through the original script.
No geometry or success condition was substituted for the source script.
All six original Runtime routes passed. Multidimensional arrays and the
003 shooter's complete gameplay remain unverified.

The `f3650021` CrySirror desktop release separately ran the original maze
on Apple M4 Max/Metal. Five 800 × 600 captures at frames 45, 75, 180, 530 and
875 show ready, active, reset, traversal and the authored ending. The
input track sampled 270 checkpoints along a contiguous 2,151-point safe
route computed from the unmodified stage and its authored footprint. The
ready/reset captures have identical RGB pixels; the observed host cursor
state switched shown → hidden → shown → hidden. At the ending the player
was (461, 337) and the native receipt reported halt. This is source-driven
gameplay and native rendering, not a comparison with original Win32 pixels.

A separate 003 desktop probe on that binary passes array/layer setup but
stops before rendering a frame at the original title input expression,
`script/sample.yst:109: unbound YST variable @_KEY_ENTER`. No shooter
route is inferred from the array implementation.

## Original introductory tutorial

The 001 script now links its chained `ELSE[condition]` blocks. The linker
distinguishes branch tests from the unconditional jump at the end of an
already-selected branch. The supplied macro table's exact `c` → `TEXT[CLICK=1]`
declaration allows a pause inside an original text line: the rest remains
undisplayed until the next advance, then continues on the same line.
Other custom macro definitions are not executed.

The release Runtime uses the untouched 001 tutorial to verify the
introductory dialogue, its real mid-line click pause and continuation, the
original background and frame images, explicit layer movement and removal,
and timed movement to X = −200 followed by the original fade-out and
fade-in. The seven stock Runtime routes passed. The later 001 conditional
examples and mask transitions are not claimed by this introductory route.

The `464d501f` CrySirror release separately reproduced this path through
real input replay on Apple M4 Max/Metal. Eleven 640 × 480 captures show the
initial page, the split and continued line (frames 68 and 83), translated
layer (+150, +50), timed movement through X = −96 to X = −200, dip and
restored fade, and the original two-image crossfade (frames 500 and 542).
The initial layer is fully transparent at the end of that crossfade and
the original `back2.jpg` remains visible underneath. A separate continuation
attempt progressed into the transition explanation and stopped exactly at
`script/sample.yst:248: unsupported YST CG option T`. The chained ELSE
selector and malformed-chain rejection independently passed the release
unit tests; no later original tutorial branches or Win32 pixel parity are
implied by these runs.

## Original per-layer rule transitions

The [official CG manual](https://yu-ris.net/manual/yu-ris/html/cg/cg.html)
assigns `T` to transition progress, `TNO` to the rule layer index, and `TA`
to precision. The original 0.276 tutorial specifies `TA=0` as a regular
fade and uses increasing `T` to make a layer appear. The
[official history](https://yu-ris.net/history/index_b3.html) identifies
`TA=256` as maximum precision. CrySirror maps the scoped numeric rule to
its owner’s canvas-sized loose image and applies the effect per layer at
the phase selected by the source script. It does not animate a global
screenshot timer. Normal opacity remains independent of mask coverage.

For nonzero precision this adapter uses CrySirror’s shared continuous
grayscale rule coverage with a dark-first threshold and a feather of
`1 - TA/256`. Exact Win32 thresholds, rule ordering and feather
coefficients are not established by the manual. This is compatibility of
the observable script routes, not a claim of byte-level original mask or
pixel parity. This slice is limited to untransformed, canvas-sized numeric
rule layers.

All eight stock release Runtime tests passed, covering seven distinct
demos. In the unchanged 001 tutorial the new test verifies the first
authored rule falling from full coverage to zero, the second rule's cosine
reveal and reverse, and separate rule layers updating concurrently. The
original dialogue after the simultaneous transitions is reached; rule
images remain hidden as ordinary layers while their masks are consumed.

The `304eea4c` CrySirror release separately took eight 640 × 480 Metal
captures from the original source using desktop input replay. The first
rule's measured phase was 1.000 → 0.547 → 0.000. From those native endpoint
and intermediate RGB frames, the recovered median source-image coverage
was 0.576 over dark rule pixels and 0.526 over bright rule pixels, so the
presented effect depends on the original rule's pixels rather than a
uniform dissolve. The later capture at frame 1085 has two simultaneously
partial masks (0.922 and 0.422), and frame 1130 shows the original dialogue
after all three rules finish. A further input replay leaves the completed
transition section and reaches `script/sample.yst:381`, where `CGACT[COPY=1]`
is not yet implemented. The release library suite passed 16/16.

## Original scrolling shooter: keyboard entry and play

The 003 launcher probe previously stopped at the title's first key query.
The native input adapter now reads owner-admitted keyboard/controller
samples, leaving a press latched until the next VM script tick so a short
press is not lost across a 30 Hz script wait. It implements the original
two-selector pad query syntax with CrySirror’s normalized controller
order. An unconnected pad is reported as unpressed when the host actually
provides an empty controller observation. Physical gamepad behavior and a
specific Windows DirectInput numbering scheme are not claimed.

The original score call copies each source digit image into its existing
layer via image-only `COPY2`; signed loop jumps respect GOSUB boundaries.
The original play routines use the engine’s bounded session-local seeded
random stream and numeric destination operands. It does not claim the
original Windows random sequence.

The release Runtime test on the unchanged sample confirms the title's
blinking prompt and actual Enter start, then the original scrolling
background and score sprites. A held Right+Up moves the ship off its
original (80, 220) point, and one actual Z press produces one original
screen-blended shot that moves to the right. This passes through the
original game loop rather than forcing its starting label. The release
test was later extended to follow a visible spawned enemy using only
ordinary steering. The stock collision branch shows the original
Game Over asset at Y=200. Enter goes back to the title, clears the
old background and hides all enemy/player projectile slots, and starts
a fresh round at (80, 220) on a second Enter. The focused macOS release
route passed five additional process runs with independent session seeds.
This does not establish the enemy scoring or sustained wave balance, or
compare the native Win32 framebuffer.

The `ddcbe956` desktop release took six 640 × 480 Metal captures of the
same untouched 003 project via CrySirror's normal input track. Frames 49/66
show the off/on phases of the original blinking prompt. Enter initiates
the play screen by frame 115. Right+Up moves the player (80, 220) →
(158, 142) by frame 148. The original score tiles change and the background
scrolls independently. The single Z press shows the original shot move
from (216, 156) to (336, 156) at frames 165/177, with no second shot active.
These are native rendered gameplay frames of the earlier title/start and
firing checkpoint. The later loss/restart checks use Runtime layer state,
not a new Metal capture or exact Windows input/RNG comparison.

## Original ADV tutorial: author-defined style and image macros

The 002 menu test does not cover the separate ADV main scene. This slice
reads its original loose macro table, expands bounded whole-line
invocations into the authored YST commands, and admits the declared
numeric/string GOSUB arguments. It preserves separate fonts and colors
for already drawn complete lines rather than changing their styles when
a later macro selects another size/color. Its CG macro runs the original
subroutine, using its declared filename, layer-existence query, opacity
loop and layer swap. No image paths or delays are substituted in the VM.

The unchanged official 002 Runtime test preserves the introductory header
while rendering the next line at the authored 16-point blue style. The
original page command then clears those runs and subsequent text returns to
24-point white. The original CG routine loads `test1.jpg` and `test2.jpg`
through the supplied parameters, and its second fade exposes both layers
with the old image partially transparent before reaching the original
second caption. All ten stock Runtime tests across eight demos passed.
This is not a Win32 text-layout or a selection/ending compatibility claim.

The `e21cbdf9` Metal release independently captured eight 640 × 480
frames from the 002 main route using the original script and standard
advance input. At frame 70 the unchanged 24-point header remains above
the separately drawn 16-point blue line; frame 90 shows the cleared page
and restored 24-point white. At frame 198 the original image fade shows
`test2.jpg` below `test1.jpg` at opacity 119/255. The original second
and third artwork/captions are on frames 225 and 285. Continuing with the
same binary reaches `sub_select.yst:15` at frame 555, where the original
`STR[$SELSTR(10)]` stops that revision. The release library suite also
passed 18/18.

## Original ADV choices

The main 002 route's choice code uses zero-based indexed string storage,
string equality, `IFCONTINUE[]`, an unbounded script loop that still
yields at its own waits, and jumps that unwind the structured loops they
leave. Choice captions and subtractive hover rectangles are retained
native layers. Hit-testing uses the original solid-layer pixels and
coordinates even when presentation opacity is zero; polling, variables,
and the decision to branch remain in the untouched YST procedure.

The release Runtime test enters the unchanged original three-choice
scene, verifies all three captions, moves the actual pointer onto the
park rectangle so only its opacity rises, and clicks it. Both the caption
and highlight layers are removed by the stock script before it reaches
the original park branch. The eleven stock route tests pass across
eight distinct demos. The extended Runtime test also observes independent
horizontal/vertical/combined displacement, the original timed quake,
the stationary reset, the ending caption and the authored halt.

The `25855261` Metal build took five 640 × 480 choice captures. The
original three captions appear at frame 570; before/after pointer movement
changes rendered pixels only inside the authored park rectangle
`[50, 376)–[550, 402)`. Separate ordinary pointer replays reach the
library, park, and arcade captions after removing all six choice layers.
The park replay continues through the untouched horizontal, vertical,
combined and timed quakes. Six more captures include the moving original
background, its reset to (0, 0), the original ending caption at 1085,
and the authored halt at frame 1110. This establishes a complete Park
playthrough in the native application, not exact Win32 typography,
quantization or random offsets. The release library suite passed 18/18.

## Original tutorial: bitmap copy and colour operations

After 001's overlapping rule transitions, the untouched source copies the
original 960 × 480 backdrop and retires the transition layers. Whole-layer
`COPY` transfers retained image and layer attributes, unlike image-only
`COPY2`. The scoped `SAIDO`, `MEIDO`, `AKARUSA` and `REVERSE`
operations process the original asset through the shared image worker,
pause script progress until the owner's immutable image generation is
ready, and replace only the destination. When no layer refers to a
generated image, it is retired through the shared lifetime fence.

The stock 001 release Runtime test checks the copied asset, geometry,
opacity, cleanup of all six transition layers, lower and higher saturation,
packed RGB lightness, the two additive brightness levels and inversion.
Each colour stop has its original Japanese caption and a new image
generation; source layer 5 remains bound to the original backdrop. All
eleven stock release Runtime tests pass. This is bounded whole-image
behaviour, not a claim for subrectangle operations or exact Win32
luma coefficients and quantization. The later bitmap operations start
with the unimplemented `MONO` at `script/sample.yst:498`.

The `4ddc5871` release desktop captured seven 640 × 480 Metal frames,
from the copy at frame 1200 to inversion at 1440, with normal advance
input. On the unobstructed 640 × 260 image crop, mean RGB chroma changed
from 60.514 to 30.252 and 90.503 for the two saturation settings. Both
brightness renderings, packed RGB lightness, and inversion matched the
implemented RGB byte transforms exactly over that crop. At the continued
probe the previous five generated images had retired (one image and no
retired or reserved resources) and the original `MONO` was the observed
frontier at frame 1450. This is native-renderer comparison against the
copied original input, not comparison against Windows output.

The next native slice implements the authored two-tone `MONO` command
through the same shared worker, preserving source alpha. It uses the
standalone adapter's fixed RGB luma policy and maps values below the
authored threshold to black and the others to white. The range 0–256
allows both white-only and black-only endpoints. The author documents the
threshold range and the two-tone result, not the exact original Windows
luma coefficients or tie rounding. The original 001 Runtime route displays
its authored two-tone caption after seven independently generated image
stops, with one live bitmap generation and no retired generations at each
stop. The exact stock release Runtime suite passed 11/11.

The `a79d807b` release desktop reached the untouched 001 two-tone caption
at frame 1480 using ordinary advance input. With the native Metal frame at
1200 as the source, all 166,400 unobstructed pixels matched the selected
threshold mapping at 1480: 129,365 black and 37,035 white. The next
advance at frame 1490 stops on the original unimplemented `MOSAIC`
command at `script/sample.yst:511`. These frames do not establish
Win32 pixel parity.

### Historical 010 screensaver frontier

The unchanged 010 project failed initial detection at authored
`SYSTEMMODE[RX=0 RY=0]`: no monitor-sized YST profile is admitted.
The desktop presenter does publish actual monitor pixel dimensions and
the shared runtime can resize a single-client logical canvas. Those
capabilities are not a substitute for 010's requested physical window
lifecycle. Before the authored `WINDOWINFO` calls the script demands an
always-on-top window and a particular close mode. The current scoped
window policy does not expose those controls. No synthetic canvas size
or ignored window command was used in that earlier check. The later
native-desktop-only result is recorded below.

## Original tutorial: spatial bitmap effects

The standalone adapter applies the rest of 001's bitmap block through its
native image and layer APIs. `MOSAIC` fills each complete square with its
stored-channel mean. `DIFFUSION` uses a session-seeded, radius-bounded
neighbour sample of the immutable RGBA source, not added colour noise.
`BLUR` averages a symmetric clipped neighbourhood. Both mirror commands
copy stored texels along the original image axes. The sample then uses
the existing resize and rotation paths and removes its image layers.
These are defined native equivalents for the documented operations,
not claims about Windows border rounding or the original random stream.

The separate Flash demos remain outside this slice. Stock 009 refers to
`swf/○○○.swf`, which is not supplied by the original demo archive.
Stock 011 supplies the referenced `.flv.swf` wrapper, but not its companion
video. Neither stock Flash example ran in this slice; the later self-contained
SWF bridge is documented below.

The exact stock release Runtime suite passed 11/11. In 001 it observes
the original captions and distinct bitmap generations through both mirrors,
then the original 1440 × 720 size, 20° rotation, layer removal, and moved
text origin at (20, 20). The generated-image lease count drops to zero
when the source image returns for resize.

Ten 640 × 480 captures from the `90b9635f` native Metal release
independently cover original source through graphics cleanup and the
moved text origin. All 10,400 complete 4 × 4 image blocks in the
unobstructed crop match the expected mosaic means. All 1,995 diffusion
probes match a real original RGB neighbour within radius 8 (1,985
changed in this run). The blur matches the implemented 9 × 9 means and
both mirrors match the original 960 × 480 coordinates. At the next
advance, the actual frame and VM diagnostic show the remaining inline
`FONT[COLOR=...]` commands printed literally within the text on original
line 633. This is a structural text-run compatibility gap, not a graphics
success or a full 001 playthrough.

## Mixed inline text colours

The initial text-position test later printed the control tokens from
original line 633 literally. The scoped inline `FONT[COLOR=...]` parser
now consumes only those controls and preserves other prose, existing
explicit line breaks and ordinary same-line script input. Each contiguous
run is styled before it is sent to the same native painter; the shared
font advances place successive runs horizontally. Inline face and size
changes are not supported by this slice.

In the actual 640 × 480 release Metal capture at frame 1920, the original
full line appears without control tokens. Its six runs begin at X =
20, 68, 92, 116, 140 and 188 on the same Y = 20 line, and actual
yellow, white, red, white, blue and white ink is present in those six
regions. The next page uses the restored white style. The first later
unimplemented behaviour is original `TEXT[WAIT=80]` glyph pacing at
line 641: the next utterance draws immediately. Continuing past that
known visual gap encounters the first hard interpreter stop at frame
2614, original line 807, on indexed `@_TIME`. The OS, persistent data and
input sections later in this tutorial are not established by this run.

The stock release Runtime suite also passed 11/11 with the scoped CJK
font service installed by the bare Runtime fixture. It asserts all six
authored spans, one shared line, and the restored single white run after
the next page.

## Original glyph pacing and local clock

The stock `TEXT[WAIT]` tutorial uses the documented per-character
milliseconds and default Ctrl skip, independent of script `WAIT[FRAME]`.
The VM visibly commits a prefix without admitting the next line or
consuming advance as a final click during the reveal. The stock Runtime
run asserts the 80 ms example's first character remains after 68 ms and
the second has appeared at 85 ms, then verifies the final authored line.

The original two date/time lines sample the existing client-owned civil
time worker separately from deterministic frame time. A single completed
sample supplies all original field interpolations in its line, and is
discarded afterward. The test checks a fixed civil-time mapping,
including an offset crossing into the previous year, and reaches the
unaltered date and time dialogue via the live host. The release unit
suite passed 19/19 and the stock release Runtime suite passed 11/11.

The `d7484187` native Metal release shows 1, 5 and 15 authored characters
at frames 1933, 1953 and 2015, including checks that no future glyph ink
appeared in the unexposed region. The continued replay showed the correct
admitted local civil instant (compared with the host clock), then stopped
at the original OS-name helper's unsupported `@_OS_VERSION` on line 20
(frame 2742). This was not a Windows OS-version equivalence check.

## Stock tutorial OS helper, numbered save and input ending

On the admitted non-Windows host, the original script's OS helper
selects its own unknown-platform branch. No Windows version is spoofed.
The original string return register, text interpolation and
elapsed-session counter are evaluated by the native script VM.

The numbered save/load commands use an explicit, bounded numeric
schema inside the client's Save capability. No legacy `.sd` contents
are opened, generated or imported. First and second launches use the
original `FILEINFO`, save and load paths as script-level names, and
foreign/unsupported filenames are rejected. The write acknowledges
the host's atomic commit before the original script advances.

The stock Runtime run reaches the original first-start message, writes the
numbered integer, then detects the original Z key rather than substituting
a button. It rejects a transparent click, changes both original map
layers on opaque hover, admits an opaque left click, and reaches the
original ending and `END`. A second launch on the same isolated save
mount reads the prior value and prints the authored second-start
message. All 12 stock release Runtime tests and 19 unit tests passed.

The [official YST input guide](https://yu-ris.net/manual/yu-ris/html/basic/input.html)
describes positive frame age while a key is down and negative frame age
while it is up. The earlier neutral counter decayed to zero and thus
could bypass 001's exact `IF[@_KEY_Z<0]` gate. The corrected test holds
at original line 873 with no Z and no clickable-map layers before feeding
an actual press. Existing shooters still read the pressed edge as 1.

The exact `33b1de06` Metal release independently completed this
unchanged route. At frame 3300 with no Z, the original keyboard gate
is still active and the map is absent. After real Z input and a
transparent click, opaque hover has switched both native layers at
frame 3630. An opaque click removes the map; at frame 3800 the original
ending caption is visible and line 1052's authored `END[]` has halted
the VM. A second launch on the same save capability reaches the Z gate
again and writes value 2 to slot 1. These four 640 × 480 captures used
1 ms wall pacing to accommodate the asynchronous storage acknowledgement
without changing game-frame time or the input track.

## Original 010: native monitor-sized game window

The original `RX=0 RY=0` marker now requires a sole client's real
native desktop window. The 1 × 1 launcher allocation is only an internal
bootstrap, never a reported size or a fallback. A virtual or unavailable
display is refused. The active macOS game-window owner provided its actual
monitor resolution (3456 × 2234); the VM resized its logical canvas to that
size, queried it with the original `WINDOWINFO`, requested the game's
native topmost level and preserved the original no-confirmation close
policy. It does not create or register a system screensaver.

The unedited 010 script calls its own nested standard-library random
subroutine, reads character bounds with indexed geometry queries, and
moves both player/enemy pairs from the stock PNGs. The bounded native
Metal replay observed all four original sprites moving at the authored
speed, a 2976 × 2234 bilinear background on the actual logical target,
and a full 3456 × 2234 Metal readback. Normal pointer movement advanced
the original exit condition and halted at source completion (simulation
tick 109 in the verifier). The presenter applied the native topmost setter.

The background WindowServer admitted a 3456 × 1932 physical inner
surface but delivered zero swapchain presentations in this run; unchanged
005 also did not present a swapchain frame under the same session.
The attached image is a native Metal logical-canvas readback from the
actual monitored window session, not an on-screen screenshot or proof
of unoccluded presentation. This is a scoped macOS route, not native OS
screensaver interoperability or Windows parity. The exact release suite
passed 13/13 stock tests (including 010's intentional headless refusal)
and 19/19 units.

## Loose YST Flash commands: SWF and scoped FLV companions

On supported desktop targets `FLASH`, `FLASHINFO` and `FLASHEND` now
use the existing CrySirror Ruffle worker, not an installed Flash Player.
The movie is loaded only through the current client's asset capability.
Embedded navigation refuses file, network and socket access. The one
exception is the exact owner-scoped `.flv` sibling for an inline
`.flv.swf` wrapper. Plain FWS
and bounded zlib CWS are admitted; protected tags and unsupported
encodings are rejected. Output is an owner-scoped top layer at the
scripted rectangle; its frame count, position and play state come from
Ruffle. Ending the movie removes the layer and releases its surface.

Original 009 expects the user to supply a SWF; original 011 ships a
small SWF wrapper and expects the user to supply the identically named
FLV. Neither video asset comes in the stock demo bundle. The existing
Ruffle worker uses the same [shared FLV/Spark decoder](shared-flv.md) as
the native media layer for supported companion FLV1 pictures. It does not
fall back to filesystem paths or substitute another asset.

`official_flash_routes_run_with_author_supplied_companions` runs the stock
009 and 011 YST sources using a separate self-authored SWF and two FLVs
(MP3 and AAC), as the author instructions allow. The 011 SWF wrapper is
unchanged. Set `CRYSIRROR_YST_0276_BUNDLE` to the original 11-demo directory
and run:

```sh
cargo test --locked --offline --release -p crysirror-yuris --test official_yst \
  official_flash_routes_run_with_author_supplied_companions -- --ignored
```

The macOS arm64 release suite passed 14/14, including 010's intentional
headless refusal. On the two Flash routes, original 009 displayed its frame
counter, and the original 011 wrapper rendered the supplied FLV and delivered
non-silent host PCM with both MP3 and AAC. Each original script reached
its `終了.` caption after releasing its video surface. The guard check also
confirmed that a same-name FLV elsewhere in the asset root does not count as a
companion. The `$@NAME` decimal counter conversion, zero-alpha clears of text
canvases, and `WAIT[FRAME=10000000]` are exercised without altering the
original scripts. No hardware audio playback is claimed.

The self-authored offscreen Runtime check is self-contained:

```sh
cargo test -p crysirror-yuris --release --offline --test inline_swf -- --ignored
```

On macOS arm64 this passed: the actual SWF rendered blue pixels in a
32 × 24 native texture displayed in the authored (17,13) 80 × 60
rectangle; multiple actual timeline frames were observed; the declared
eight frames and queried X coordinate matched; frame 8 stopped through
its real AVM1 Stop action. The YST script then removed the movie and its
texture and exposed its post-movie background color. No stock Flash clip,
physical audio or interactive SWF input is claimed.

The rebuilt CrySirror desktop player also detected the authored loose YST
folder and rendered the layer through `play --headless --capture` on M4
Max Metal. In the 160 × 120 image at tick 140, pixels outside and inside
the SWF rectangle were respectively (17,68,34,255) and (32,96,240,255).
At tick 400 both were the authored final (34,85,17,255), and the VM had
halted after removing the layer. The bounded replay used a 10 ms wall
pause between simulated ticks to let the asynchronous GPU worker start
and render. These are offscreen readbacks, not on-screen presentation.
An authored CWS conversion stopped on the same frame 8 and gave byte-for-byte
identical RGBA capture; a version with a one-byte declared-size mismatch
failed with `inline SWF length mismatch` and produced no image.
