# Uncharted 3 front end and London script checks, 2026-12-18

The adapter reads the local PS3 installation. These checks use the original
`bin.psarc`, `pak23.psarc` and loose frontend textures. They do not create
a campaign save, launch the title or verify a complete fight.

## What changed

The UI follows `PAGE_ROOT_MAIN` → `PAGE_ROOTPROFILE` → the active or fresh
profile. The middle page has one kind-44 `FRONT_END` widget. The constructor
at 0x221228 loads the color and monochrome variants of the three panels.
The host draws them in a 1280×720 layout. Focus uses the original color
variant. Arrow keys change focus, Esc or C backs out, and Enter or Space confirms
campaign. Multiplayer and co-op remain unavailable. The host layout and
transitions have no pixel-parity claim.

With a fresh profile, press Enter at the title, then press and release Space
separately for campaign, New Game and Normal. The difficulty list includes
the locked final row. An existing checkpoint provides Continue. The title
camera and effect visibility now use the same authored position.

The earlier player trace reached `pub-upstairs-single-thug-fight` at script
time 46.368 s. Its 32 recorded script errors included 19 unbound calls across
five symbols, 12 unresolved civilian state scripts and a health setter that
could not resolve Cutter. That trace predates this change.

| Script native | Original evidence | Adapter behavior |
| --- | --- | --- |
| `npc-add-combat-contact` | 0x13bb28 → 0x159394, class 5 and source 6 | Uses the shared confirmed-contact slot and enters combat on admission. Does not synthesize a visual hit. |
| `npc-set-meleeable-state` | 0x602250, inverted focusable bit | Controls player melee targeting independently from damage and attack initiative. |
| `npc-set-can-initiate-melee` | 0x137258, adjacent bits at actor +1400 | Tracks explicit initiative permission. Autonomous selection and execution of UC3 paired attacks remain open. |
| `npc-set-ai-mode-off`, `npc-set-ai-mode-default` | 0x13add0 and 0x13ac94 → 0xde300 | Suspend and resume autonomous patrol and combat decisions. Explicit scripted movement still advances. |

The spawner process `EuroThug` (0x8903c8c5) can own an agent before its
render entity loads. Background props with the same art group stay props.
The script VM still lacks `sync-vox-igc-meta-data` (0xaf922c78). The original
uses 0x1b0194 to refresh voice metadata.

## Reproduction

Run from the repository root on a machine with the original local disc.

```sh
export ND_UC3_MAIN="/path/to/disc/PS3_GAME/USRDIR/build/main"
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime -- --include-ignored uc3_ --test-threads=1
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime
cargo run --offline --locked --release -p crysirror-naughty-dog --example script_run -- "/path/to/disc" pub-upstairs 1
```

The separate `script_run` harness has a stub world. Its process count measures
script loading. Its contact handling and party state cannot establish real
player behavior.

## Evidence

- The original title package supplied `menu-camera-3`. Injecting a conflicting
  camera 1 in the test did not change the UC3 eye or the UC2 selection rule.
- The menu test decoded six distinct paired 512×256 textures, checked focus
  bindings for all three panels and verified the profile and difficulty rows.
- The original pub package distinguishes `npc-pub-bar-4` from
  `fake-bar-thug-4` with identical art. The test checks a contact and an
  intermediate scripted walk position with AI off, then destruction and
  a fresh spawn with no stale permissions or contacts.
- The UC3 module index contains 1,258 records keyed by full path. Only 258
  records have identical path and basename hashes. The loader maps unique
  paths to installed modules and consults unambiguous exports. The test
  loads `ss-yemen-civilian-simple` twice through its owner
  `ss/ss-yemen-civilian`, checks one module load and creates a process.
- The `pub-upstairs` continue record places Sullivan and Cutter at +0x20
  and +0x24. The task and office package test resolves `npc-sullivan-21`
  and `npc-cutter-1`, leaves `npc-cutter-62` inactive, then sets and reads
  Cutter's health through the role. Other UC3 party slots remain unverified.

The release run with the `uc3_` filter passed all eight tests, including
four opt-in original-data tests. The focused run requires the local files.

## Results

The default release library suite passed 280 tests, with 334 ignored. The
eight focused tests above overlap with this suite. Four are opt-in.

The one-tick `pub-upstairs` script harness used the same 19 packages and
659 spawners before and after. The baseline was the pre-existing local
release example. It may predate other pending adapter work.

| Example | Loaded modules | Started processes | Reported errors |
| --- | ---: | ---: | ---: |
| Pre-existing release executable | 114 | 41 | 62 |
| Rebuilt release executable | 115 | 53 | 34 |

All twelve formerly unresolved civilian processes now appear in the process
list. The harness only prints the first twenty errors. These include voice
metadata, lookup of Cutter and the player, `self` in a move request, missing
tags and a missing locator. Its stub only creates Soldier agents and does
not run the player's party binding. The separate Stage test above covers
Cutter, without establishing a continuous campaign run. The totals cannot
be interpreted as missing native counts. That first harness run did not cover the desktop player or a full fight.

## Movie input, playback and title rendering

In the original desktop build, Enter with row 2 highlighted logged
`Exit(Resume)`. START takes the resume branch before selected-row dispatch.
The menu now maps a physical keyboard Enter edge to CROSS while open,
and Esc to CIRCLE. Outside a menu, Esc can open a pausable campaign movie's
controls. Controller START and raw button history keep their original roles.
The movie menu darkens the picture behind its labels.

The player can admit a campaign movie before its task enters. An accepted
skip retires the video and companion voice, with the completion receipt
held until the correct script task enters. The original first-picture check
still guards against skipping an unopened decoder.

The MPEG elementary stream reader keeps its 256 KiB input blocks but
feeds the decoder through one picture delimiter at a time. Program streams
retain their prior packet path. The short installed stream matched bulk
decoding on all 510 frames, including the expected index-based timestamps.
The 372,936,107-byte opening passed the first 12 frames and rewind comparison
between the memory and seekable readers.

During desktop campaign preload, CPU workers read the next package and
build the static model. At most one pending package job and one independent
animation directory scan can run per session. The owner thread publishes the
results in queue order. A missing animation index entry uses normal lookup.
Only a successfully parsed directory can rule out a package.

The menu's lighting comes from the typed `render-settings` export referenced
by `pak23.txt`. The title sky's ARGB descriptor uses selector 0xaa1b.
The corrected mean RGB agrees with the smaller reflection map within three
byte levels per channel. Packed font masks use the storage planes directly.
The original post-processing pipeline has not been verified.

### Reproduction

Run from the workspace root, with a separate writable data directory per run.

```sh
game="$HOME/Downloads/game-Uncharted3 2"
export ND_UC3_MAIN="$game/PS3_GAME/USRDIR/build/main"
export CRYSIRROR_SHORT_M2V="$ND_UC3_MAIN/movie1/sce-ndi-logos.m2v"
export CRYSIRROR_SWITCH_M2V="$ND_UC3_MAIN/movie1/ldn-montage-opening.m2v"
cargo test --locked --offline --release -p crysirror-video --lib -- --include-ignored streaming_mpeg_tests --test-threads=1
cargo test --locked --offline --release -p crysirror-naughty-dog --lib --features runtime -- --include-ignored uc3_ story_movie_ --test-threads=1
cargo build --locked --offline --release -p crysirror-desktop --bin crysirror
qa=$(mktemp -d)
python3 - "$qa/keys.json" <<'PY'
import json, sys
keys = [(135,'enter'),(1300,'enter'),(1560,'enter'),(1590,'space'),
        (1620,'space'),(1650,'space'),(2390,'enter'),(2405,'escape'),
        (2430,'enter'),(2445,'down'),(2460,'down'),(2475,'enter')]
with open(sys.argv[1], 'w') as f:
    json.dump([dict(frame=n, pressed=[button]) for n,button in keys], f)
PY
ND_LOG=1 ND_TRACE_MOVIE_PAUSE=1 ND_TRACE_TASK_WINDOW=0:3100 \
  ./target/release/crysirror play "$game" --headless --no-audio --frames 3100 \
  --data-dir "$qa/state" --input-track "$qa/keys.json" >"$qa/output.json" 2>"$qa/trace.log"
```

### Desktop release results

The local macOS release player ran with isolated storage and muted
headless output. The first return after campaign selection showed the
three mode panels. The second returned to the title prompt. In the movie,
Esc at frame 2405 resumed playback. After reopening, two Down presses
highlighted Skip Movie. Enter at frame 2475 recorded `Exit(Skip)`. The
first boundary with the movie layer off was 2477. The opening was still
loading. The owner reported `Skipped` and switched to `pub-upstairs`
about 3.43 wall seconds after confirmation. The next level needed another
5.25 seconds to place the player. The 3100-frame image showed ceiling
beams under animated camera b6fbd576. Camera parity and playable combat
remain unverified. Repeating the skip after preload with Esc at 3850,
Down at 3865 and 3880 and Enter at 3895 also reported `Skipped` and changed
to the pub task, before its own load completed.

For timing, omit all input from frame 2390 onward and use 3500 frames.
The title comparison stops at frame 1540. Timestamp consecutive
`nd-boundary` lines at receipt with a monotonic clock and group intervals
by the preceding task and `movie=true`. Align the first 1842 opening
intervals at movie admission. The previous release entered the movie
30 ticks earlier because it lacked the new campaign chooser. These are
single runs with local compilation activity. They measure VM boundary
spacing including CPU loading and decoder work. They do not measure
window presentation, hardware audio or GPU frame time.

| Segment | Intervals | P95 ms | P99 ms | Max ms | Over 50 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Logo before | 1065 | 12.80 | 52.16 | 134.02 | 11 |
| Logo after | 1065 | 5.82 | 7.81 | 9.01 | 0 |
| London opening before | 1842 | 29.62 | 67.11 | 1100.13 | 28 |
| London opening after | 1842 | 8.87 | 24.44 | 130.34 | 11 |

The old col-square load blocked one boundary for 1100 ms. The new
publication boundary took 81 ms. During an intermediate run the first
script animation boundary still took 670 ms. Of 417 samples in the
dominant animation-library branch, 413 were under read_all in the PSARC
reader. The indexed build executed the same three animations in an
18.7 ms boundary. Remaining spikes include actor loads for Cutter and
Sullivan, sky conversion and model publication. Player rig creation
before the movie also remains synchronous.

The final desktop release build passed. The adapter's default release
library suite passed 283 tests with 336 ignored. The focused run above
passed 15 tests, including the opt-in disc checks. These counts overlap.
All four selected MPEG tests passed.

## Colour comparison

The title and the London movie use different colour paths.

- In the title level export, the sky group starts at +0x2e0. The colour
  multiplier is (1, 1.035, 1.6), intensity 15 and rotation 80 degrees.
  The sky package's first pass samples one 2048×2048 image. Its spherical
  mapping uses 1/(2π) and 2/π. FP 54 applies the sky strength (1.306)
  and FP 59 applies the in-game RGB intensity. The earlier aspect-ratio
  check rejected this hemisphere and the player logged `show_sky=false`.
  The adapter now reads the constants before package upload and passes
  the hemisphere through the shared HDR environment path.
- The menu's standard filmic curve is selected by +0x70c and +0x730.
  The white point is 11.2, A–F are (3, 0.2, 0.2, 1, 0.01, 0.1) and
  exposure bias is approximately −2.4 stops. Other curve modes and
  automatic exposure metering remain unverified.
- The frame, wood and barrel groups use the same base map on unit 3.
  Their layer 1 tints and brightness vary. The adapter applies the gain
  in linear light to separate albedo copies while retaining the mask.
  The normalized texture representation clips values over one. The
  slope-dependent coat, secondary dune layers, native specular response,
  atmospheric scattering, sun and flare terms remain open. The sign of
  the sky rotation still needs a matching native capture.
- Both installed MPEG-2 streams in the reproduction report limited-range
  BT.709 with ffprobe. Their sequence display extensions specify matrix
  code 1. The AV pipeline now carries that tag through picture reordering
  and flush. Untagged sources and the explicitly BT.601 conversion API
  retain their previous behaviour.

For the London opening, a local probe fed 256 KiB chunks to the raw
decoder and AV pipeline. It compared every tenth picture from 0 through
149 against a floating-point conversion of the same decoded planes
(Y offset 16 and divisor 219, Cb/Cr offset 128 and divisor 224, Kr 0.2126,
Kb 0.0722). Across 41,472,000 RGB channel samples the maximum error was
one byte level and the mean absolute error was 0.000760. 26,292,125
channel samples differed from the old BT.601 conversion. This checks
matrix selection and conversion independently of the display compositor.

### Observed desktop output

The optimized macOS player ran headless with audio disabled and separate
QA storage on M4 Max / Metal at 1280×720. Use the command above with
the following frame limits and input edges.

| Frames | Keys | Last frame |
| --- | --- | --- |
| 1540 | Enter at 135 and 1300 | Title prompt, sky and gun |
| 2430 | Add Enter at 1560, 1590, 1620 and 1650, Esc at 2390, Down at 2405 and 2420 | Book and movie pause menu |
| 3340 | Only the six Enter presses | London quotation during playback |
| 3380 | Six Enter presses, Esc at 3340 and Down at 3355 and 3370 | London quotation with Skip Movie selected |

The title run logged `show_sky=true` with the curve above. At (640,150)
the sky changed from RGB (74,103,130) to (42,75,175). At (640,538)
the sand changed from (177,160,128) to (111,81,87). The sand still has
a purple cast. A native same-frame reference is needed to quantify
colour accuracy. The menu's existing full-screen black contrast layer
(alpha 165/255) changes the London quotation's peak red from 255 to 160
in the central text area. This dimming is specific to the pause UI.

The release desktop build passed. The release adapter suite passed 284
tests and skipped 336. The overlapping focused UC3/movie run passed 15
including the original-data sky channel and radiance assertions. The
stored sky intensity and exposure bias are 14.99984 and −2.400002.
All five streaming MPEG tests passed, including 510 frames compared
against bulk AV decode and the delayed-picture matrix-change test.
No windowed, console, hardware audio or full fight run was performed
for this colour comparison.

## Title wind and camera follow-up

The earlier colour run predates the UC3 wind and meter changes below.
The user supplied a reference showing the foreground prop on the right,
the dune crest on the left and a pale daytime sky. The reference is
used for comparison only. The player reads the installed title packages.

### Installed data and adapter changes

- The 37 `ParticleSpawner` records in `title-screen-ingame12.pak` carry
  `particle-group` strings. Their export owner in the module index is
  `part-menu-screen`. The five definitions there refer to eight v14
  descriptors. Four groups are placed by this level. The 26 ridge
  placements contribute three emitters each, the nine projected wind
  placements one each, the close wind two and the weapon gust one.
  This gives 90 emitter instances, below the existing 96-system limit.
  Fixed menu views retain distant placements outside the mobile camera
  radius. UC2 still uses the v8 reader and its normal range policy.
- V14 has its header at +0x0c, symbol at +0x14, material at +0x34,
  emission at +0x44, array counts at +0x120, arrays at +0x134 and
  volume pointer at +0x160. Group membership is at +0x18. The CPU
  regression checks two knots of the 16.633 s ridge rate curve, a
  repeating birth schedule integrated at 60 Hz, fading alpha and actual
  particle displacement over simulation steps. The +0x58 directional
  term follows the placed volume basis. The implementation does not
  claim the full v14 force, orientation or sort modes.
- The first desktop wind run showed vertical streaks at the weapon and
  a bright wall across the horizon. Individual emitter-family exclusion
  isolated both defects. The directed swirl now aligns to motion.
  The projected swirl uses a local tangent plane. Both swirl passes
  multiply two coverage samples before composition. The depth-based
  surface reconstruction and animated normal-map UV warp remain
  approximations. The fixed view converts camera, static meshes, winding,
  tangent signs, environment, sunlight and VFX at the renderer boundary.
  Gameplay coordinates and menu text are unchanged.
- UC3 PPU 0x77acf0 computes log base two. At 0x77af1c the meter uses
  log2 luminance plus 6. The mode 1 path at 0x77aff8 approaches the set
  point minus this quantity, then clamps exposure before exponentiation
  at 0x77b0c0. The title uses set point 7, limits 0.5 and 2.25 and
  adaptation time 1 s. The shared meter has the same steady-state gain
  for a matching luminance input. Its sampling grid and exponential
  time response differ from the native filter and Euler update.

### Reproduction with separate QA storage

```sh
game="$HOME/Downloads/game-Uncharted3 2"
export ND_UC3_MAIN="$game/PS3_GAME/USRDIR/build/main"
qa=$(mktemp -d)
printf '%s\n' '[{"frame":135,"pressed":["enter"]},{"frame":1300,"pressed":["enter"]}]' >"$qa/keys.json"
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
for n in 1540 1850; do
  ND_TRACE_PARTICLE_LOAD=1 target/release/crysirror play "$game" \
    --headless --no-audio --frames "$n" --input-track "$qa/keys.json" \
    --data-dir "$qa/$n" >"$qa/$n.json" 2>"$qa/$n.log"
done
ND_DIAGNOSTIC_EXCLUDE_VFX_MATCH='*' target/release/crysirror play "$game" \
  --headless --no-audio --frames 1540 --input-track "$qa/keys.json" \
  --data-dir "$qa/without" >"$qa/without.json" 2>"$qa/without.log"
cargo test --offline --locked --release -p crysirror-naughty-dog --lib \
  --features runtime -- --include-ignored uc3_ story_movie_ --test-threads=1
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime
```

### Isolation and corrections

The first aligned run removed the weapon streaks. In that run, disabling
only the close fog emitter revealed the ridge again. Its authored RGB
is 5 and the directed dust reaches 25 before tint. The adapter converts
the continuous volume colours into the scene buffer using the meter's
six-stop offset. This is a calibration, not proof of the exact RSX
tint upload. Coverage still comes from the effect program and textures.
The menu passes with ONE / ONE_MINUS_SRC_ALPHA use premultiplied output.

The dune material has no diffuse map. The three non-placeholder inputs
in pass 0 are grain height, specular response and displaced height.
The two no-VFX captures before and after an attempted change to textured
albedo were byte-identical. That change was removed. The height-program
variant now uses the shared baked-vertex diffuse resolve to combine its
first layer tint, stored irradiance and direct light without the generic
environment specular term. Height weights, secondary lobes, bloom, sky
haze and the native edge grade have not been validated.

For the motion check, repeat the no-VFX command at 1850 with a distinct
data directory. Compare 8-bit RGB at identical positions in the two
1280×720 captures. A changed pixel has at least one absolute channel
difference above 6. The ridge box starts at (32,314) and measures
416×216, excluding the blinking prompt. The weapon box starts at
(850,352) and measures 325×207. This measures changing output in
addition to the independent CPU displacement test. Metering can also
change when particle coverage changes.

### Final desktop release evidence

The release build succeeded. The original-data and movie subset passed
16 tests including the new menu wind test, material tint, diffuse path,
mesh winding, camera and metering assertions. Running that same test
binary without filters passed 284 tests and skipped 337. The two sets
overlap. All four muted headless runs returned exit code 0. The first
trace registered 37 groups of placements and 90 emitter instances.
The final runs used Metal at 1280×720 with the original game directory
read-only and four separate writable directories.

| Two-frame comparison | Pixels in box | Changed with VFX | Changed without VFX |
|---|---:|---:|---:|
| Dune ridge | 89,856 | 71,050 | 0 |
| Around weapon | 67,275 | 1,740 | 0 |
| Sky above logo | 43,520 | 0 | 0 |

The 11×11 mean around (219,425) went from (138,123,139) before the
diffuse correction to (191,167,107) at frame 1540 and (204,185,124) at
1850. The supplied reference, sampled at the same normalized position,
is (184,159,129). This is a visual comparison across captures with
different framing, not synchronized ground truth. The simulated wind
still reads more like changing density than detailed sand curling off
the ridge. The sky is bluer near the horizon, the display edges are
darker, and the foreground still lacks the native ripple contrast.
This run covers the title only. No new UC1 script, campaign, audio or
console claim follows from it.

## Start screen lighting follow-up

### Implementation and scope

- UC2's menu routine at 0x431e18 tests bit 1 of the flags before
  compositing the edge board. Applying that test to UC3's 0x50802001
  Start page put a dark ring around the desert. The UC3 front end now
  leaves that page clear, based on the supplied reference. Other pages
  retain the previous policy. The remaining UC3 flag meanings are open.
- The UC3 settings copy at 0x26c2f0 loads +0xb64, the misc group's
  vertex light scalar (7.00043 in the installed level). Both the dune
  and prop programs bind g_basis3InGameScalar. The diagnostic path
  publishes the scalar and cancels the irradiance importer's pi in
  the resolved dune shader, which multiplies RGB directly.
- UC3 0x730500 onwards reads the near bank at +0x230, including
  distance start 4, range 250, density 0.05 and RGB (9,6,4).
- The second bank starts at +0x4a0 (0x730788). The particle edge
  coefficient comes from +0xbd8 (0x7307e0). The two-bank path is
  available for diagnosis with ND_DIAG_NATIVE_PARTICLE_COMPOSITE=1.
  On the installed post-98 package the f16-resolve-fog pass 3 reads
  packed depth and compares against 0.998046875. Applying that cutoff
  directly to the current host projection produced a hard stripe
  across the sky and yellow distant geometry. The 11×11 ridge patch
  averaged (244,236,110) in this experiment. The default excludes this
  resolve pending matching packed depth, projection and compositing.
  It does not reproduce the full remote atmosphere.

### Rejected alternatives

An intermediate test applied just the near bank via Gaussian view-depth
fog. The sky took the camera far distance of 20000, producing a step
of 38.42 code values between adjacent rows at y=122. Using forward depth
1000 from pass 3 instructions 34–37 brought that step below one code
value, but exaggerated the haze. The sky above the logo was much too
pale and the prop was overexposed. The shared sky shader change was
discarded. The default keeps the previous scene lighting with the
erroneous menu overlay removed. Neither full sky scatter nor the native
weapon material response has been matched.

### Final local playback

Built with `cargo build --release --offline --locked -p crysirror-desktop --bin crysirror`.
At 1280×720 on Metal the four runs above (1540 and 1850, default and
VFX excluded) and an additional diagnostic resolve at 1540 all exited 0.
Use an isolated data directory for each invocation.

```sh
qa=$(mktemp -d)
printf '%s\n' '[{"frame":135,"pressed":["enter"]},{"frame":1300,"pressed":["enter"]}]' > "$qa/keys.json"
ND_LOG=1 target/release/crysirror play "$HOME/Downloads/game-Uncharted3 2" \
  --headless --no-audio --frames 1540 --data-dir "$qa/state" --input-track "$qa/keys.json"
```

For the motion comparison above, 74,392 pixels changed on the ridge
and 2,358 in the weapon box. Both counts were zero with VFX excluded.
The maximum adjacent-row channel change in the mean of columns 10–49
over rows 24–365 was 0.60 on the final default path.

Frame 1540 mean absolute 8-bit RGB differences from the supplied reference,
sampling every third pixel on both axes from each box origin and mapping
pixel centers by normalized coordinates without alignment or color correction:

| Crop (x,y,width,height) | Previous | Default | Diagnostic bank |
|---|---:|---:|---:|
| Whole image | 44.7 | 34.2 | 37.7 |
| Left sky (0,0,80,350) | 80.7 | 29.8 | 36.1 |
| Top center (440,0,440,80) | 18.7 | 31.3 | 20.1 |
| Ridge (70,403,270,86) | 23.3 | 18.7 | 42.2 |
| Foreground (16,660,1248,56) | 62.8 | 17.3 | 16.7 |
| Prop (1070,88,126,372) | 35.2 | 38.5 | 45.3 |

The reference has different framing, compression and particle timing.
The comparison includes UI. The center sky and weapon still diverge,
and the default increased the error in both boxes despite reducing
the full-frame difference. The directional sheen, slope-based sand
coat and secondary dune layers remain unresolved.

Final release library tests passed 284 with 337 ignored. The separate
18-test filter passed with installed UC3 archives and the UC2 tanker
volume and temple placed-light regressions. These sets overlap.

```sh
export ND_UC3_MAIN="$HOME/Downloads/game-Uncharted3 2/PS3_GAME/USRDIR/build/main"
export UNCHARTED2_ROOT="$HOME/Downloads/game-Uncharted2"
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime -- \
  --include-ignored uc3_ story_movie_ installed_temple_uses_placed_lighting \
  installed_tanker_volume_binds --test-threads=1
```

## London pub and sky follow-up

The new-game track below uses the same local disc and no chapter override.
Use a new temporary directory for each capture. The short title track above
still applies. The player reads the original animation packages, so the
data directory only needs to hold QA output.

```sh
qa=$(mktemp -d)
python3 - >"$qa/keys.json" <<'PY'
import json, sys
buttons = [(135, "enter"), (1300, "enter"), (1560, "enter"),
           (1590, "space"), (1620, "space"), (1650, "space"),
           (2390, "enter"), (2405, "escape"), (2430, "enter"),
           (2445, "down"), (2460, "down"), (2475, "enter")]
events = [dict(frame=t, pressed=[k]) for t,k in buttons]
def hold(t, k, length):
    events.extend([dict(frame=t, down=[k], pressed=[k]), dict(frame=t+length, down=[])])
for start,end in [(3650, 3747), (3880, 4049), (4190, 4599)]:
    for t in range(start, end, 24):
        hold(t, "z", 4)
hold(3780, "w", 75)
hold(4100, "d", 75)
json.dump(sorted(events, key=lambda e: e["frame"]), sys.stdout)
PY
ND_LOG=1 ND_TRACE_GROUND_PAIR=1 ND_TRACE_NATIVES='' ND_TRACE_TASK_WINDOW=3230:4680 \
  target/release/crysirror play "$HOME/Downloads/game-Uncharted3 2" \
  --headless --no-audio --frames 4680 --data-dir "$qa/live" \
  --input-track "$qa/keys.json" >"$qa/state.json" 2>"$qa/trace.log"
```

- The fixed look selection reads the individual prototype pointers rather
  than drawing every alternative from the package. The separate garment
  uses its owner's rig and the original FMA anchors. Weights for unbound
  cloth vertices are spatially interpolated. Cloth collision and dynamic
  simulation are absent from this binding. Conditional alternatives
  remain unverified.
- During gameplay the floor position still selects the distance along the
  rail. The framing target uses the torso. During directed sequences the
  camera comes from channel `306c3455`. In the installed upstairs bank the
  127-frame finisher has flag 0xc0, 2,036 bytes and a varying 50–55.875 mm
  lens. Its 8-half records were being advanced by 7, reading focal length
  back into the next quaternion. The 136-frame follow-up is 0x140 with
  4,900 bytes and 9 floats per key after the full first transform.
- The script forces player list `cac67fb8`. The paired action is chosen
  from the installed list and two live animation tracks after evaluating
  the original facing and range predicate. It dispatches the source lambda
  once on completion, with replacement and failure checks on both tracks.
  Foreground animation ownership blocks new ordinary punches. Known
  friendly and neutral actors are excluded from this target query.
- The installed NPC attack list is retained, but autonomous move selection
  and general multi-event melee action dispatch remain open. The pub
  script at `ss-london.bin +0x1ff14` counts transitions into logical
  animation `63570647`, which `*grapple-bear-hug*` resolves to the elbow.
  At +0x1ff44 it tests for at least three, then +0x1ff5c checks command
  `e4553477` (default joypad mask 0x80) and requests action `a67803e8`.
  Reading the current physical clip alone cannot supply those logical
  state transitions. The two-role grapple controller, its struggle input
  and the scripted release still require implementation.

### Playback observations

At 1280×720 on Metal, offscreen with audio disabled, the 3,710-frame
capture before this change showed the floor. After the paired action
was first wired up, the shifted camera records produced an eye Y of
3.505 with up Y 0.164, below the alignment locator at Y 4.001. Correct
stride places the eye at Y 5.106 with up Y 0.990 at 0.352 s in the
same shot. The 3,662-frame run exercises the rail before that cut.
The jacket hem still intersects the trousers and the eyes are too bright.

In the 4,680-frame replay the accepted predicate at 57.808 s starts
both tracks. The original lambda sends event `3b06e89f` to `b6fbd576`
once at 58.016 s. The script selects state `67ee43e3` and plays the
4.20 s sequence. At 62.224 s the next directed camera takes over.
The hero kick starts at 68.704 s. The script then waits on boolean
`9dc77e7f` and no elbow is counted. The last reported task remains
`pub-upstairs-single-thug-fight`. This replay exercises the first
opponent and the transition into the second encounter. It does not
clear the room. A second run extended to 4,900 frames with additional C presses
(Circle, held four frames, every 24 frames starting at 4,442 through
4,826). C reached the pad and caused a normal evade. Both tracks saw
zero elbow increments and zero writes setting the release boolean. The run still reports missing tag queries, group operations and
voice metadata synchronization. The missing-native counter alone does
not capture unbound symbols.

The release test invocations above passed 285 ordinary tests with 342
ignored, and 24 in the separate filter including local disc tests.
They overlap. These tests preceded the final WGSL luminance change. The desktop
release was rebuilt and the 1,540, 3,710, 4,680 and 4,900 frame runs
used that executable. The 3,662 frame capture predates that shader change. No window, physical gamepad, audio or console checks.

### Title colour

Use the same frame 1540 command and comparison boxes above. The camera
background now evaluates the remote fog bank in the sky shader. Only
background pixels receive it. Reflection captures and the lighting source
map keep their original radiance. The full two-bank reduced pass remains
diagnostic. The single-pass path normalizes the reciprocal height response
and limits scatter luminance to the local sky. This is an approximation
pending validation of the original HDR composite.

| Frame 1540 | Left sky | Top | Ridge | Foreground | Prop | Whole |
|---|---:|---:|---:|---:|---:|---:|
| Previous default | 29.8 | 31.3 | 18.7 | 17.3 | 38.5 | 34.2 |
| Unbounded scatter, rejected | 30.6 | 26.1 | 17.8 | 17.0 | 43.8 | 36.4 |
| Single pass | 29.0 | 31.3 | 18.7 | 17.3 | 37.2 | 33.2 |

The maximum left-sky row step fell from 14.45 in the rejected run to
0.60, matching the earlier default. The upper sky is still bluer and
the metal cooler than the reference. Sand detail remains unmatched.

## London eye materials

The UC2 hero in `hero-dirty-beatup.pak` uses colour states 0xf380
(eye water) and 0xf280 (lashes). The UC3 London hero uses 0x7280 for
both. Each UC3 coverage pass binds one map at unit 1. Its TEX reads
green and its saturated MUL writes alpha using `g_transparencyScale`.
Two different lash maps have the same filename. The coverage pass
binds 0x7fb458f0, whose maximum green value is 142.

The adapter resolves the pass binding and applies saturation separately
to each texel. The exported lash coverage peaks at 119 for the hero
(0.84 scale) and 199 for Sullivan (1.4 scale). Both retain 9,581 clear
texels. The hero's eye film has 17,431 clear texels out of 32,768.
The opaque eyeballs use the shared eye reflection effect with the
local six-face cube and UC3's split pupil, diffuse, environment and
highlight constants. This does not reproduce the separate UC3 darkening
curve or the film's secondary specular lobe.

To check the actual packages, set `ND_UC3_MAIN` to the UC3
`PS3_GAME/USRDIR/build/main` directory and `UNCHARTED2_ROOT` to the
UC2 disc root. Run from the repository root.

```sh
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime -- \
  --include-ignored uc3_disc_eye_layers installed_recovery_cast_binds_authored_eye \
  installed_injured_face_keeps_its_eyes eye_program_requires_a_complete_parameter_family
```

The offline Metal release replay used the London input track above with
`--frames 3710`. The previous and new frames have identical camera and
cast track records. In the 26×15 eye region at (887,438) of the 1280×720
image, 101 pixels previously exceeded 180 in 8-bit luma. None did after
the fix. With `CRYSIRROR_HEADLESS_CAPTURE_AT=3980` and `--frames 4280`,
the subsequent frontal shot shows both irises, pupils and highlights.
This verifies the visible defect in these shots only. Sullivan's facial
hair still shows a separate flat grey patch.

## London interior and actor lighting

The camera in the frontal shot lies in `regionshape-ldn-pub-10`. The
region references `*ldn-pub-office*` (0x99d05967) exported by the
London render-settings module. Looking up the menu module during gameplay
lost this record. The adapter now resolves region owners through module
exports and uses the camera region or scripted override. The office
record supplies a sun intensity of 0.00049, a baked vertex gain of 2,
a filmic bias of −3 and the automatic meter. The scene receives
the curve and meter through the existing environment operation.

The office light table contains 547 probes. Skinned materials identified
by the scattering or cloth parameters and a specular lobe receive the
moving model's irradiance field. The lighting group stores ambient scale
at +0xcc, character directionality at +0xd0 and character scale at +0xd4.
The approximation weights the spherical mean by 2 × 1 and the directional
bands by 2 × 1 × 0.5 here. Crossing a camera region also refreshes
stationary actors. The shared opaque material uses the green AO channel,
a coloured scattering approximation and two masked highlights. The hero
head's specular exponent maxima are 220 and 25. The suit retains its
authored brightness factor of 0.4.

Use the London input generation above in a fresh QA directory. Set both
disc environment variables as in the eye tests.

```sh
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
ND_LOG=1 ND_TRACE_BOUND_MODEL_AMBIENT=1 ND_TRACE_ART_MATERIALS=hero-london \
  CRYSIRROR_HEADLESS_CAPTURE_AT=3710,3980 \
  target/release/crysirror play "$HOME/Downloads/game-Uncharted3 2" \
  --headless --no-audio --frames 4280 --data-dir "$qa/lighting" \
  --input-track "$qa/keys.json" >"$qa/state.json" 2>"$qa/trace.log"
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime -- \
  --include-ignored uc3_ installed_title_foreground_probe installed_title_willow_resolves \
  installed_temple_uses_placed_lighting installed_recovery_cast_binds_authored_eye \
  installed_injured_face_keeps_its_eyes installed_recovery_fringe_and_hair --test-threads=1
cargo test --offline --locked --release -p crysirror-naughty-dog --lib --features runtime
```

The 1280×720 offscreen Metal release run reached
`pub-upstairs-single-thug-fight` at frame 4280. Comparing the native
state with the pre-lighting run, only the loaded modules changed. The
camera, player state and cast tracks at the end matched. The trace
recorded 175 probe updates for the active hero (875 in this run).

Frame 3980 mean 8-bit luma, using half-open rectangles from the top left.

| Lighting | Face (799,93)–(955,310) | Suit (584,429)–(718,555) | Wall (33,47)–(252,312) |
|---|---:|---:|---:|
| Earlier generic environment | 118.4 | 88.9 | 180.3 |
| Region and unscaled probes | 32.8 | 6.3 | 92.0 |
| Region and character-scaled probes | 65.7 | 18.6 | 92.0 |

At frame 3710 the eye rectangle from the earlier test still had zero
pixels brighter than 180. These are comparisons between player builds.
No matched PS3 frame was available for calibration. The face is still
warm, and hair and suit shadows remain dark. The shader approximates
the original extracted light and skin scattering. It does not reconstruct
the original wrinkle blend or every light-buffer pass.

The desktop release built successfully. The selected tests with disc
access passed 28/28, including the office-region and actor-material
assertions. The ordinary release suite passed 287 tests with 344
ignored. These groups overlap. Naga parsed and validated the shared
PBR and sun-shadow-mask modules.
