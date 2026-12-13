# BCAS20097 — story compatibility ledger

## Standing investigation rule: source first, replay second

For **every chapter and every issue**, trace the installed original script/data and
PPU code against the CrySirror code **before editing**. Identify the owner, order,
conditions and observable effect. Record the original addresses or data offsets and
the corresponding engine functions, separating demonstrated mismatches, existing
fixes and unknowns. A symptom, a screenshot or a plausible guess is not sufficient
evidence for a patch. Do not cycle through candidate settings or replay variants.
Change only behavior supported by that audit. Then verify with a narrowly scoped,
matched input/state comparison and preserve the build identity and remaining gaps.
An isolated checkpoint is never proof of ordinary progression.

The original disc has **26 displayed chapter labels** (`U2_TASK_TITLE_1…26`, English names verified from `text1.psarc/2.common`). The task loader/storage splits them differently: **24 top-level records, 494 subtask records** including boot, online, bonus and test content. A BFS includes one unresolved edge destination (0x0e54a145); it is not a 25th node. This inventory is not 494 accepted or playable tasks. The chapter-25 entrance is not chapter 20.

Reproduce the machine-readable graph with `python3 tools/audit_nd_campaign_tasks.py tasks.bin catalog.json --common 2.common`, using extracted local `text1.psarc/2.common` and `dc1.psarc/tasks.bin` (SHA-256 `ffaefb3e5c8b4689b8890010a812f0dadf894915851d5ac2dcb5d1569539f1c3`). The inventory retains raw edges, archive chapter label, original named continuation and camera, level, script ID and movie for each subtask. A title number can repeat across branches: a graph entry or playable-looking checkpoint is **not** evidence of a real player crossing it. The first/last column below follows graph traversal order, not elapsed play. All names retain the original game spelling.

| # | On-screen chapter | Tagged records | Earliest tagged task (graph order) | First named player continuation on a level | Last tagged task (graph order) | Evidence so far |
|--:|---|--:|---|---|---|---|
| 1 | A Rock and a Hard Place | 14 | `train-wreck-first/movie-intro-cliffhanger` | `train-wreck-climb-fg`: `continue-player-climb-1` | `train-wreck-first/movie-wrk-find-dagger` | Continuous New Game→museum replay; full manual play/near-camera snow, hands and PS3 comparators not signed off. |
| 2 | Breaking and Entering | 30 | `museum/museum-start` | `museum-sewer-start`: `continue-player-start-1` | `museum/movie-mus-drake-busted` | True Ch1 save → sewer room completion → opposing raised shelf → first fixed yellow pipe via ordinary keyboard. Full museum/inmate exit not accepted. |
| 3 | Borneo | 16 | `dig/dig-pre-approach` | `dig-01-pre-approach`: `continue-player-dig-01-start-5` | `dig/dig-dropdown-post-pit-fight-post-boost-up` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 4 | The Dig | 19 | `dig/dig-ship-starting-traversal` | `dig-02-ship`: `continue-player-dig-ship-starting-traversal-1` | `dig/movie-dig-outro` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 5 | Urban Warfare | 19 | `warzone/movie-kiosk-warzone-intro` | `war-1-start`: `continue-player-warzone-market-12` | `warzone/warzone-inside-load` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 6 | Desperate Times | 30 | `warzone/warzone-highrise-opening-sequence` | `war-3-inside`: `continue-player-warzone-inside-4` | `warzone/warzone-war-to-temple-start` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 7 | They're Coming With Us | 9 | `warzone/movie-elena-reunion` | `war-to-temple-1`: `continue-player-warzone-to-temple-5` | `warzone/warzone-war-to-temple-before-temple` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 8 | The City's Secret | 11 | `warzone/movie-war-temple-arrival` | `war-temple-1-entrance`: `continue-player-start-position-57` | `temple/war-temple-1-after-trap` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 9 | Path of Light | 9 | `temple/war-temple-1-inside-main-room` | `war-temple-1-mainroom`: `continue-player-start-position-61` | `temple/war-temple-1-puzzle-solved` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 10 | Only One Way Out | 14 | `temple/movie-tem-discovery` | `war-temple-1-mainroom`: `continue-player-start-position-175` | `temple/war-temple-courtyard-fight-post-combat` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 11 | Keep Moving | 9 | `temple/movie-war-cameraman-wounded` | `war-escape-alleyways`: `continue-player-start-position-1` | `war-escape/war-escape-alleyways-ambush` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 12 | A Train to Catch | 9 | `war-escape/movie-war-nepal-refuge` | `war-escape-watertower`: `continue-player-start-position-3` | `war-escape/war-escape-trainyard-fight` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 13 | Locomotion | 10 | `war-escape/movie-war-board-train` | `train-wide`: `continue-player-train-start-valley-1` | `train/lake-mid` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 14 | Tunnel Vision | 11 | `train/tunnel-start` | `train-wide`: `continue-player-train-tunnel-1` | `train/movie-tra-confront-chloe` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 15 | Train-wrecked | 11 | `train-wreck/train-wreck-climb` | `train-wreck-climb-fg`: `continue-player-climb-1` | `train-wreck/train-wreck-battle-end` | Separate original return-train/checkpoint evidence only. Never substitute it for chapter 1. |
| 16 | Where Am I? | 5 | `village-pre/village-2-rescuers-house` | `village-pre-2-a`: `continue-player-start-position-12` | `village-pre/movie-meeting-elena-and-schafer` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 17 | Mountaineering | 18 | `ice-cave/ice-cave-0-outside` | `ice-cave-0`: `continue-player-ice-cave-0-outside-1` | `ice-cave/ice-cave-2-after-swing` | P137–138: from first-swing checkpoint, free rope, far bank, 15 ladder descents and rescuer's one-metre drop to the first squeeze. Outdoor black opening, onward traversal, NPC/edge probe and collapse catch still open. |
| 18 | Heart of Ice | 23 | `ice-cave/ice-cave-temple` | `ice-cave-temple`: `continue-player-ice-cave-temple-cp-1` | `ice-cave/ice-cave-temple-chamber-lift-ride-combat` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 19 | Siege | 12 | `ice-cave/movie-ice-outro` | `village-2-ice-cave`: `continue-player-start-position-165` | `village-war/village-2-battle-rooftops` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 20 | Cat and Mouse | 19 | `village-war/movie-rescuers-house` | `village-3-a-1`: `continue-player-start-position-35` | `village-war/village-4-tank-hit-three-times` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 21 | Convoy | 4 | `village-war/movie-con-chase-convoy` | `con-game-const`: `continue-player-convoy-2` | `convoy/convoy-turret` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 22 | The Monastery | 33 | `convoy/movie-con-outro` | `gompa-zero`: `continue-player-gompa-zero-cp1` | `gompa/gompa-main-study-end` | Monastery wheel/controller spot checks only; full route and foot placement not signed off. |
| 23 | Reunion | 30 | `gompa/gompa-main-schafer-building-start` | `gompa-main-a-1-interior`: `continue-player-gompa-main-schafer-building-start-1` | `gompa/gompa-main-cliff-courtyard-return` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 24 | The Road to Shambhala | 11 | `gompa/gompa-tunnel-start` | `gompa-tunnel-1`: `continue-player-start-position-157` | `gompa-tunnel/gompa-tunnel-guardian-fight-start` | Indexed only; ordinary entry-to-next-chapter verification pending. |
| 25 | Broken Paradise | 22 | `shambhala/sham-vista-intro` | `sham-vista`: `continue-player-sham-1` | `shambhala/sham-temple-courtyard-intro` | Continuous vista entrance with ordinary inputs now triggers original collapse; both companions traverse half-metre and one-metre links. Second platform clip world placement verified. Only historical P97 ordinary runs (p97-organic-control/log and p97-organic-followthrough/log) reached collapse-post on the courtyard map at 82.192 s and courtyard-intro at 97.120 s. P102 tested companion contact. At 65.728 s P127/P128 had a +16.20 cm pre-step root gap; isolated P129 +17.81 cm and P131 boots +18.43/+17.06 cm. P129 runs stopped at 65.744 s. P132 original-function tests are conditional, not console captures. P135 (830278b0) restored integer HP recovery; the ordinary and continued-motion traces still died from damage at 69.74 s, and neutral direct was at 10 HP at tick 864. No current survival to courtyard; see platform-passengers notes. Mid-slide live passenger support, exit under player control, full AI and HUD not accepted. |
| 26 | Tree of Life | 11 | `shambhala/movie-sha-elena-chloe-escape` | `sham-temple-courtyard`: `continue-player-sham-23` | `shambhala/movie-credits` | Raw final bridge/pools and ending/credits present. No accepted continuous ending route. |

## Gates applied independently to every chapter

1. **Entry / exit:** stable New Game/profile, ordered task/level/continue identities, autosave/reload, actual next chapter reached and movement restored. Alternate first/later train titles require both chapter and startup event.
2. **Story and input:** for actual reached segments log original task-state and relevant native results, observed errors, controls and ordinary keyboard/pad movement, climbing, interaction, camera, sound, AI and companions, structural destruction, death and reset. Do not count controller-event injection as a person independently playing; no direct task-select as evidence of a full crossing.
3. **Visual/audio parity:** keep unmodified game asset/PPU/SPU/RSX evidence, original PS3 references and same-input/date captures distinct. At least one representative stable and moving witness per scene; note versions, resolution, camera, time, controller conditions and contradictory results. Record absent or approximate hints, HUD, characters and effects. Missing reference = unknown; no appearance-matching knobs.
4. **Performance:** same quality and route phase before/after; retained time series of CPU/GPU frame times p50/p95/p99 and memory (including bursts). Offscreen as-fast-as-possible timings do not establish on-screen frame rate.

## Recovery points

- Chapter 1: `crates/crysirror-naughty-dog/tests/data/train-wreck-first-newgame-to-museum.json`, P34 84,200 ticks, real intro-cliffhanger → car → flashback → snowy wreck → tanker → dagger → controllable museum-sewer-start. Automatic replay covers specific inputs only. See opening validation for clip/pose and still-unidentified close snow flash while looking upward.
- Chapter 2: continue from the same end-state/profile or replay, rather than replacing the test with `--start-task museum-start`. Continue the sewer through entrance, water/traversal/partner cues and later exit.
- Chapter 25: see shambhala-cast ledger; checkpoint-only platform motion 20.27 m, true entrance route last hung at #67; ordinary soldiers/clothing and Sla actors recorded separately. Death-camera native 0x6731bc unimplemented on P39 replay. Visible actor skin/pose, gunplay, route, collapse and full HUD are distinct acceptance gates.
- Current priorities: reported default hand pose in chapter 25 separately from chapter-1 pipe finger contact; chapter-1 under-carriage snow in upward camera; then ordinary chapter-2 traversal. All novel fixes require before/after controlled proof. No chapter is declared 1:1 with PS3 by this ledger.

### Drake's default standing hands: chapter 25 versus chapter 1

The reproducible chapter-25 checkpoint is `sham-vista-building-collapse` (not a complete
chapter playthrough). Immediately after scripted control hands off, the retail player
idle tree at 0x1001d208 selected movement `run-mo` (index 9), pistol (index 2).
Of 102 observed idle evaluations, 97 required `idle-mo`, SID 0x906559fc.
The old rig admitted five archives; `actor27.psarc/anim-proto-mo.pak` was missing.
That also hid its additive flag from the blend evaluator, which incorrectly attenuated
the ordinary idle to zero and discarded the missing leaf. The visible player thus
had no submitted layers, not a wrong hand texture or an NPC collision failure.

The player rig now loads the native archive (both runtime and deferred scene recipes
use the common list). `installed_shambhala_mo_idle_retains_base_and_delta` tests the
actual BCAS20097 tree and clips. Release captures on the same checkpoint, tick 180,
2.864 seconds share the exact eye/target/FOV; same hero mesh 289 retains both native
clips. In the final GPU palette (rest-relative, measured as inverse(parent global)
times child global after cancelling each original inverse-bind), left/right wrist
deflections changed from 0/0 to 16.95/14.42 degrees, and left/right middle-finger
second joints from 0/0 to 14.56/22.31. Before and after actual captures and palettes
are in `opening-manual-1212/chapter-audit/hand-contact` (`vista2-000180.png`,
`mo-at180-000180.png`, `vista-pal`, `mo-at180-pal`). This verifies the frozen
pose cause for this shot; it does not validate all cinematics, gait, or original
PS3 pixel parity. The regular soldier outfit correction is a different entity.

On the original-input chapter-1 pipe sequence on hero 1280, final fingers *are*
animated at ticks 13600/13700 and later 13898/13932. At 13834/13866 the measured
left/right fingers fall to their defaults; the supplied under-layer in the injured
transition (`idle-base-noarms`) contains neutral finger values, and both the
original five-frame `ledge-grab^wall-pipe-idle` and six-frame hurt idle→climb
delta carry **no** finger rotation channels. The steady injured hold and moving
climb respectively carry 30 and 32. Inspect with the `hand_channels` example
against the original `proto.pak` and `anim-proto-hurt.pak`. Native blending,
possible independently driven layers, close-up contact and reference finger detail
in the corresponding PS3 passage are still under investigation. Do not force the
index fingers shut, assume the whole climb is bind pose, or treat the chapter-25
fix as a repair of this separate transition.

**Pipe negative controls.** All five archived clips above decode without unknown ICE
commands. Retail CD group-0 joint-validity masks (native PPU `0x93245c`, used by
tree dispatcher `0x2e0c14`) differ: the moving hurt climb is
`fffffffffffffffffffeff0000000000`, while the transition into it is
`ffdbffe000000001fff8ff0000000000`. Do not synthesize hand rotations for the
missing native range. In the original state's static graph, `1p-idle-fingers`
is reachable only from `idle-pistol-out-part` and its scripted counterpart, and
`fists` is reachable only via `fight-hands`. Neither occurs in the injured
climbing state's own tree. These checks do not rule out other controllers,
external layers or interpolation across state transitions.

### Saved-game route from the title to Chapter 2

The normal retail button dispatcher (`0x435b84`) distinguishes demo/beta, then
reads the profile slot (+0x180). Sentinel −1 opens page SID `0x11fefb39`
(PAGE_NEWPROFILE); an existing slot opens `0x82d5c00b` (PAGE_PROFILE).
In the original menu data, the new-profile page begins with New Game; the
profile page starts with Continue. The native adapter previously *always* used
the new-profile page. Its installed one-campaign profile now distinguishes a
readable progress save; demo/beta and arbitrary external profile formats are
not covered by this change.

Copy (do not edit) the actual Chapter-1 completion's `uc2-progress.json`
to a separate play data directory. That file records museum / museum-start
(1702340186 / 487567023). Use regular `play` (without `--start-task`) with
Enter at frames 200, 500, 800, 1100 then W from 2000–2200. Before: difficulty
selection stack [0,1,6], no player, title world. After: at 17.600 seconds the
real saved checkpoint is restored; player loads at the sewer entrance, crosses
`rs-hint-x-climb-1` at 32.464 s, walks 4.15 m, finishes at
(−115.204,−29.498,71.678) without script errors. Regression
`title_routes_new_and_existing_profiles_to_different_retail_pages`; baseline
and release captures `opening-manual-1212/chapter-audit/museum-continue/`.
This validates the resume handoff and entrance movement, not the full chapter,
access to all menu actions, the original loading indicators, or exact PS3 pixels.

### P112: the blank first option and the opening film

Using one private copy of a version-2 museum checkpoint for each binary,
P41 entered the fresh page and played the film; P42 correctly entered the
profile page and restored the museum, but its first label was empty. A fresh
version-3 save written by the current first chapter reproduced this: the
selected marker had no text and Load Game fell below 720p. The retail list
contains two separators, **not** two extra focus positions.

BCAS20097 `0x434a28 → 0x4330c8` builds a provider from button +0x1c.
Provider 15 gets the caption dynamically via `0x41fc38`: the serialized
text key is null. `0x8c6af4 → 0x7e4d58` identifies the story entry
(train-wreck-first / movie-intro-cliffhanger). Its label is Play; later
checkpoints use Continue. A file alone does not validate a checkpoint.
Provider 29 uses the ordinary caption for Very Easy. Provider 19, selector
zero, exposes Crushing even while locked (`0x4205e8`); a checkpoint is not
the independent Hard-clear flag. Rendering, navigation and activation now
share the same filtered row sequence.

Release identities (main worktree based on `11cee63f`, separate uncommitted
builds; SHA-256 prefixes, not commit IDs): P41 `fa972ad16f95c69f`, P42
`3365cc489d1d536b`, P111 `561498d05ebcbd4f`, P112 `bdee5296f08c9718`.
At 890 the first-label rectangle [145,400;112×32], excluding its focus
marker, has one pixel with R>228 and G>192 on both broken builds (P42/v2
and P111/v3), and 558 on both repaired v2 and v3 runs.

Reproduce using a different temporary data directory per run, normal
`play --headless --no-audio`, no task override, BCAS20097, 16 ms ticks:

* Empty profile with `train-wreck-first-newgame-to-museum.json`: at tick
  1150 Normal is selected, the film starts at 19.184 s and hands off at
  88.752 s to train-wreck-climb. At 6550 there is a save and no script errors.
  Extended run (8150): A at tick 7250 starts ledge-shimmy-left at 115.984 s.
  Space at 8050 triggers ledge-jump-begin at 128.784 s, then mid, end and
  ledge-grab at 129.936 s. The save remains present, no script errors.
  This establishes real controls after playback, not just level allocation.
* Copy this test save into fresh test directories. At 890 the six rows are
  Continue, Multiplayer, Options, Bonuses, New Game and Load Game. With
  Enter at 1100, Continue restores the climb (v2 museum restores museum-start).
  It must **not** rewind a saved game to the film.
* Instead use `title-existing-profile-new-game.json` (two Up presses before
  confirming). At 1030 row 4 is New Game. At 1150 Normal is selected. Both
  the fresh and the explicit existing-profile New Game paths at 2560 show
  21.744 s of `intro-cliffhanger.m2v`, matching decoded frame 652 at a mean
  absolute RGB channel error of 2.18/255 (96×54 comparison). A separate bounded
  silent window test of the pre-fix fresh path showed the train interior in
  the presented swapchain, not just an advancing video clock.

The fix is to label and route the menu, not to override Continue, force a
movie, or touch real saves. This does not validate audio output, every
subtitle locale, full chapter selection, locked achievements, arbitrary
movie-skipping input or a multi-slot load screen. See the installed test
`installed_title_profile_labels_and_prologue_targets`.

### Chapter 2: ordinary sewer entry to the first higher platform

Pinned P42, real Chapter-1 completion profile copied into a private play data
directory, ordinary menu Continue (no task-start override). Reproducible
keyboard inputs: `chapter-audit/museum-continue/high-platform-west/input.json`.
At 34.240 s Drake jumps onto the first low step; at 37.440 he catches an authored
ledge and by 39.968 climbs onto the second platform. At 43.840 an actual falling
grab catches the next rim, followed by the mantle at 47.200–48.512. At 55.488
the player, not a debug event, enters `tasks-complete-region-1` and changes from
`museum-start` to `museum-start-pipe-room`. The run ends at
(−123.601, −24.647, 72.517) and writes that task into the same profile (SID
0x771952f5). This verifies the first sewer checkpoint, not the whole museum.

A **real outstanding script error** appears immediately after this handoff.
The concurrently streamed, non-displayed courtyard starts the original
`ss-cover-transition-tutorial-1` at (−106.71, 6.01, 54.49) upstairs. At 55.81 s
it tests `levels-fully-spawned?(museum-courtyard-1)`, then enters its waiting
state. At 56.32 it asks Flynn to override contact with `npc-courtyard-3`
and the guard to become preoccupied; both fail because this guard is absent.
The actual authored guard is at (−101.86, 6.00, 49.96), has flags 0x40240000,
and is not an auto-birth NPC. No guard should be artificially spawned in the
sewer to make this pass. See `native-courtyard/run.log`, `tutorial-owner/run.log`.
Retail PPU 0x140e50 calls 0x1384c8, which finds each real level and calls
0xb6a30; the latter checks word +0x30 equals 7, bit 0 of byte +0x10, and, if
present, the state of the object at +0x4e4. Current adapter answers from the
requested level-name set. The two contracts differ; the original's hot
streaming transitions and whether original ever emits the same two warnings
at this exact checkpoint have not been verified. No evidence that this issue
blocks the next pipe room handoff.

The original no-display bit now has an explicit end-to-end producer, rather
than an inference from visibility. `0xBA258` sets bit 31 of each matching
12-byte request's +8 word. In `0xC11F8` its sign becomes byte +12 of a
16-byte request merged via `0xBABF0`. A nonzero byte calls `0xB51D0(level,0)`,
which clears the exact +0x10 bit tested by `0xB6A30`; a displayed request
calls it with 1. The level manager `0xB93E8` also respects that inactive bit
at the transition to state 7. This is a script eligibility signal in addition
to render visibility. In this real sewer region, both
`museum-courtyard-1` and `sky-museum` appear in the resident AND no-display
lists of `regionshape-7252`, scheme 2. At 55.808 s the host's package queue
was already empty: a generic "wait until the queue drains" would not fix it.
The shared stage query now excludes the active scheme's disabled **level IDs**
(the render visibility path continues to work on **package names**). It does
not attempt to fake the original asynchronous per-spawner job; this portion
of retail readiness remains separate. Targeted regression:
`resident_no_display_level_does_not_wake_its_gameplay_script`.

**P43 acceptance:** identical high-platform-west recorded input and independently
copied real save, 3,600 ticks. Both runs switch at 55.488 s, finish at identical
coordinates and write the same progress. P42 had the two courtyard errors; P43
has zero. Full resolution GPU captures at ticks 3470/3510 are byte-identical
before/after: fixing premature gameplay activation did not hide rendering or
change locomotion. `p43-checkpoint/run.log`; runtime-feature unit suite 126
passed/0 failed, 107 installed-disc tests ignored in that unit command.


**P43 continuation, first pipe:** with the same Chapter 1 profile and without
forcing a checkpoint, ordinary keyboard CROSS from the right platform reaches
the opposite shelf (static handhold 889, catch at 64.192 s). Mantling and
walking into the next camera volume wakes the original
`rs-cam-path-sewer-pipe-climb-1` at 70.064 s. A diagonal standing jump
reaches a real yellow pipe attached to the far wall. At 72.720 s the player's
state is `ledge-grab`, original `museum-sewer-start-ingame10.pak` static
feature 850 (the horizontal span from Z 69.771 to 70.793); normal renderer
capture `pipe-850/state-004615.png` confirms both the wall fixture and
the character hanging from it. `pipe-850/input.json` and `run.log`; zero
script errors. This is a physical traversal/camera checkpoint, **not** proof
of PS3 finger poses, full player/companion AI, complete museum progression,
or a matched original frame.

**P44, Chapter 2 Continue from the genuine Chapter 1 profile:** lateral
jumps from original yellow feature 850 to 851 and 839, followed by
the actual ledge-to-pipe transition at 95.040 s, reach fixed pipe
0xa398c017. Near its top the original region displays HINT_180_JUMP.
In P43 the appropriate camera-relative stick and CROSS left Drake hanging
in place. Retail player code has distinct fixed-vine departure classes:
0x6e96f8 registers them, 0x6e81d0/0x6eba48 choose an aimed clear ledge,
0x6e9b84/0x6e7fc4 choose the back-facing long subtype, 0x6e8588 gates
release, and 0x6ea0f4 selects the receiving two-hand contact. Implemented
that subtype, not all jumps. The landing uses the authored contact/AP,
and the two hand-contact animations return through the retail state table.

Same player input/camera/profile: at 100.800 s cross the space, 101.808 s
catch the opposite original stone feature 798, 102.896 s second contact,
104.000 s stable hang. Continue using directional input without a second
forced jump: 106.400 s normal mantle begins; 108.096 s Drake runs on the
platform. The new input track enters the same sequence through PLAY and
CONTINUE, never a location/teleport load. Main fixtures in
`museum-continue/p44-opposite-camera-left` and `p44-straight-up`; the
former includes the original-size gameplay captures and a four-frame sheet.
Installed-disc fixture independently checks that wrong direction does
not jump, both true clip-join positions differ by <1 mm, actual landing AP
fits the real lip, and all 126 regular adapter tests passed. A matched
PS3 capture of this chapter section, hand-by-hand mesh comparison, lateral
fixed-vine exits, and moving target jumps remain unaccepted.

**Independent companion regression at the next well:** the script emits
`wait-npc-move-to` with Flynn's original spot-ladder locator. Before this
order the real rendered Flynn root was (−138.887, −21.119, 78.876), just
outside the raw navigation polygons. The intended destination (−134.241,
−20.660, 89.056) itself is on navshape-2385 and has a legal 3.97 m path to
the subsequent boost. Do not confuse the later scripted camera/animation
placing Flynn by the ladder with completing his walk there. The original
0x226ad8 calls 0x1a66d8/0x1a6588 to validate the destination (0.1 m XZ,
2 m Y), and 0x2aef88 can project the off-polygon start to its current
mesh within 1 m planar distance; a strict `find(start) && find(goal)`
incorrectly reported a bad goal. Installed replay fixture distinguishes
this from an actually disconnected island; pending player verification.

**P45 confirmation:** the new normal player takes the same Chapter 2 save
and input as P44. At 98.128 s, Flynn's rendered root starts at
(−138.887,−21.119,78.876), more than 10 m from his authored ladder locator.
On frame 6195 he is at (−138.110,−20.578,81.714); on frame 6300 at
(−135.204,−20.567,86.304). He plays the original spot-ladder wait clip
only at 101.568 s, not 98.128 s. This distinguishes actual walking from
the previous erroneous instantaneous placement at the destination.
0 script errors, 126 ordinary adapter checks + 3 installed Museum checks
pass. From the stone lip the normal active player can mantle, cross the
raised stone walkway and reach the original well events at 112.656 and
113.312 s. Independent limitation: current recovery infers the active mesh
from the destination instead of modelling the retail NPC's cached mesh ID.

**Next well blocker, separately identified:** entering the well itself
posts 0x16c79a03 to rs-flynn-well-climb-1; the original controller posts
start to rgn-control-hint-1, which turns on hint-well-ladder-1. Its authored
slot is *hud-look*, with NO message string, camera-look-at-ladder-1 and
callback 0x82f7d6a2 = rs-flynn-well-climb-1. The old HUD/input code
discarded the entire process if either message-type or message was missing.
The original A556C binds callback at +0xc4; A6368 checks the filtered
player pad through 577B1C and dispatches the one-shot 0x38375bec with
zero arguments to that process, not to all nearby regions. The installed
test uses the actual spawner and covers inactive, blocked, wrong-button,
held and disarmed states. No claim at this point that the original camera
blend, letterboxing or button texture is presented faithfully.

P46 same-input ordinary player now acknowledges the authored look interaction,
without substituting a text popup or forcing the well trigger. At 135.98 s the
old build was still in process state 0x16c79a03. With the identical UP input
the current one reaches 0xad5dbe42; at 137.056 s Flynn plays
boost-enter-1-flynn, and at 140.064 s boost-idle-1-flynn. The original second
action waits inside rs-flynn-well-climb-1. Before doing any input tests this
gate exposed another structural defect: PPU 1429e8 -> 710c58 -> 709b3c
reads the named object's **native active process class**, but CrySirror only
queried the state-script process list and returned 0 for the actual standing
player. First fixed for the real player, preserving other SS targets. Native
process classes beyond the player and state-script processes are still not
modelled in general. The original script-user-funcs.bin lambda 0xf8d3b056
compares player class with Move or IdleAmbient before displaying prompt
0x6aa81a8a; its success is a *different* check inside script-funcs.bin.
Independent test runs these exact retail lambdas (no synthetic button test):
for active grounded classes HUD displays, no button and TRIANGLE do not
satisfy the raw argument 1, UP does; for Falling even UP fails. Note that
the authored visual record for that prompt uses the triangle-button texture.
Do not infer the players' observed PS3 button or a parity result from the
texture or the port alone. Spot/route and chapter progression are separate.

P47 actual Museum Continue, identical input tracks through frame 10771
and three variants of the single response. No input and TRIANGLE leave Drake
at (−131.868,−20.637,88.862), Flynn waiting, script state a5657e1d and
contextual HUD 6aa81a8a live. UP starts sewer-boost-1-drake,
sewer-boost-1-flynn and boost-1-ladder-2 together at 172.352 s. At
178.352 s Drake's cinematic and gameplay roots agree (−131.01,−17.65,89.04);
without further input he catches authored boost-ladder-1, body 560, rung
11 at (−131.335,−18.916,89.090). Script state b4e4034e and zero script
errors. Actual inputs, screenshots and owner/contact telemetry in
museum-continue/p47-boost-{none,triangle,up}. This confirms the cooperative
interaction and physical ladder grab, not yet the whole ascent or PS3 HUD parity.

From the lower rung, ordinary climb inputs carry Drake up the moving ladder
and then the fixed authored handholds in the cylinder. The actual
rs-drake-up-tube-1 condition crosses at 210.416 s and Flynn plays
flynn-well-climb-1 at 211.536 s, followed by its idle at 216.336 s.
At 234 s the player's grip is fixed masonry #426 (root Y−10.94), not a
save/position override. No script errors. The upper shaft and museum
exterior are not yet accepted by this result. Evidence:
museum-continue/p47-well-{top,upper-wall}/run.log and probe/contact.json.
Retained portable input track:
`crates/crysirror-naughty-dog/tests/data/museum-continue-first-well.json`.
Prerequisite: copy the actual New Game Chapter 1→2 user-data directory to a
fresh test data directory. Run the normal player (not a checkpoint launch),
with --headless --frames 18900 --input-track pointing to that track,
--data-dir pointing to the copy, and ND_TRACE_TRAIN_ROUTE=1. Final player
state and first region/animation timestamps above are the acceptance signals.

The ordinary input route then circles the shaft using lateral ledge jumps,
reaches fixed upper ladder #355, triggers regionshape-4700 and Flynn's
second original climbing clip at 255.776 s, and reaches rgn-manhole-igc-1
at 268.384 s (last rung #370; root −132.88,−4.01,87.53). Retail
manhole region lambda 0x16cac calls the same prompt predicate with
(6aa81a8a,1,0), not the grounded boost variant (6aa81a8a,1,ffff).
The rendered triangle / script action identity remains under diagnosis;
the opening sequence and subsequent storage route are distinct. Runtime
also reports player-force-no-stealth as an unbound native as of this build.

### P48: why the triangle prompt did not match P47 (retail input ABI)
The P47 observations above describe a port bug, **not** the physical PS3
binding. The two interactions use different retail controller actions, and
the prompt was right. Source-based chain on BCAS20097:
- PPU AE318 calls CellPadGetData and reads DIGITAL1 and DIGITAL2 with the
  physical mask table rooted at E0FE8C → D9D508 → D955E0 → E12F50.
  DIGITAL1 mask 0x10 (d-pad up) sets Naughty Dog physical bit 0x01;
  DIGITAL2 mask 0x10 (triangle) sets physical bit 0x10. These physical bits
  are **not** packed like two raw CellPad digital bytes.
- 93448 drives the physical samples into AFCD8. After physical/option
  masking, current vs previous yields +0x94 rising, +0x98 falling and
  +0x9C held. Primary slot 1 starts at pad state E60200 + 1920 + 276;
  therefore +0x94 is E60200 + 0x928.
- First visual observation: 577B1C checks primary +0x928 bit 0 directly:
  a **fresh d-pad Up**. The non-text hint's one-shot callback is separate
  from button HUD 6aa81a8a.
- Second, ground-level cooperation, and third, the manhole: 1459E8 reads
  the same three event fields but translates each through 137B28. For this
  DC script word, physical 0x10 becomes script 1 (triangle); physical Up
  becomes script 0x4000. 0x1d28c calls (6aa81a8a,1,ffff) for the grounded
  boost; 0x16cac calls (6aa81a8a,1,0) for the hanging manhole. Both read
  word zero of pad-get-info(1), the rising edge; merely holding the button
  before becoming eligible does not qualify. The native slot has a triangle
  texture. No single-scene button substitution or shared gamepad change.
- `tools/audit_nd_pad_actions.py` prints original physical and script
  mappings from the user's own EBOOT. Actual physical PS3 hardware replay
  and the look hint's original camera/letterboxing remain separate checks.


P48 release validation (real installed data, normal Continue profile, isolated
headless Metal gameplay renderer, no visible window, 16 ms ticks): the portable track above now uses
only the correct inputs: fresh Up at frame 7525 for look, fresh Triangle
(keyboard V) at 10772 for the ground boost, and fresh Triangle at 17155 for
the manhole. All three actors/props run their three original exit stages at
274.480, 277.088, 289.456; at 291.936 the task enters museum-steam/storage.
At 302.4 s control is back. An otherwise identical negative control with Up
at the ground boost stays at the original spot, the triangle hint still active
at 190.4 s. 128 ordinary tests and 5 installed Museum tests passed. The
post-shaft storage reports two errors regarding npc-courtyard-3 and a missing
player-force-no-stealth native; the steam room is not accepted by this result.
Evidence: museum-continue/p48-retail-{triangle,up}/{input.json,run.log,state.png}.

### P49: storage native and timing; first chapter regression remains open
In the first authentic museum-steam Continue, the original
rs-force-no-stealth-2 contains the player. 67350C initializes the boolean at
F5047D (E10674/DBE42C) and sets it true via 15F480, priority 100 with
zero extra ticks. It is neither player-force-stealth (F5047C) nor the other
force-stealth-off setting. 15F480 marks expiry at current frame+9+extra,
so the default false resumes after the last refresh. Same save, inputs,
position and 2,350 ticks: P48 1195 unbound calls; P49 zero. Both versions
still report the two original-name npc-courtyard-3 errors after loading
this room. No claim of full stealth locomotion or full room parity.
P49 also repairs 14685C: script mask is translated to the first physical
button in its priority chain; AFCD8 writes the most recent rising-edge time at
controller+0xB8 + 4*physical_index, B02F0 initializes this array to zero,
ACDF0 reads it; result is current controller time minus that timestamp. It
is not the gap between two presses as previously implemented. 130 ordinary
tests and 5 installed museum tests passed. Evidence: p49-{all,installed}.log,
museum-continue/p{48,49}-first-storage/{run.log,state.png}.

Do not claim the earlier full-gameplay P34 success for the current release.
On a fresh P45 New Game, the recorded path reached the burning tree with
the right chapter and entered the cattle-car task. At the same input and
730.880s and 732.272s the two builds reported identical positions/yaw. P45
entered rs-tree-burn-4 at 734.064s rather than P34's 734.096s. On P34
the next frame has a 180-degree turn while P45 keeps walking into the oil
fire region. At 754.464s their positions already differ by over 5m; P45
misses the carriage door before the later timed input. This does not prove
the door itself is inoperable. P45 stays in cattle-car instead of reaching
chapter 2 in that replay. The cause and corrected normal-input route are being
checked using pinned builds and the preceding chapter/scene-specific start;
a diagnostic checkpoint cannot replace the fresh New Game replay.

Independent acceptance command: `python3 tools/verify_nd_museum_well.py <positive-run-dir> <negative-run-dir>`. Both logs must contain complete final player state and native task/actor events; a screenshot alone is insufficient.

### P50: two different ladders, two different Triangle inputs

The first well, upper cover, and next boiler room must not be collapsed
into a single prompt. In `museum-steam`, normal Continue with the save
actually written after the first well, then movement and Cross over the
low obstacle, reaches `rgn-boost-2` at 29.936s. In the original state
script 0xdb6573c3 the inside event (FD1C5374) runs lambda 1D41C:
C90BB032 requests HUD D78C3223 and tests action 1, via DAC1AE79
(`pad-get-info(1)`, word +8: held). Once the preparation starts, the
update lambda 1D4EC uses 65295647, the negation of that SAME held test,
to cancel. This differs from the fresh press used at the first well.

On the same approach, both a tap and a hold start `boost-enter-2-drake`
at 33.136s. Releasing after two ticks cancels at 33.168; the hold prompt
returns. Holding starts three original performances together at 34.336:
`sewer-boost-2-drake`, `sewer-boost-2-flynn`, `boost-2-ladder-1`.
The real screen shows Flynn go up. At 39.984 Drake is handed back to
ground control at Y=-2.48; Flynn continues the end clip, then
`flynn-traversal-to-gas-leak` at 44.144. This is not acceptance of
Drake's subsequent ladder ascent or the appearance of the entire room.
See `tools/verify_nd_museum_steam.py HOLD_RUN TAP_RUN`. Uses ordinary
key input, not a physical controller or a recording from a PS3.

**Cross-slot HUD resource error.** Original 8A18D8 and 8A21B0: frame
count at definition +0x18; frame table at +0x20, stride 16 with base and
secondary paths at +0/+4 and per-frame floats at +8/+12. +0x48 is a
separate optional string inspected only on activation, NOT a texture
array. The previous decoder read past an empty string into the next HUD
definition's resources, then presented the first path it found. Second
boost D78C3223 owns HINT_HOLD and triangle-button-DOWN, whereas its
neighbor ED3FCC8F owns L1. P50 reads each own base material, including
original order in multi-frame definitions; optional secondary layers and
retail animation timing remain separate, not claimed as fixed.

**Flynn approach NOT accepted.** The engine warned the target is off
the navmesh. Opt-in tracing proves both source (−139.5818,−2.499996,
93.10525) and target (−148.1444,−2.492263,89.33457) belong to original
walkable polygons: storage navshape-2393 #3 and navshape-2394 #5. The
two meshes declare zero direct links. Our path search returned None
at 34.336; because the script continued anyway, the paired animation
started without proof of the real approach. There is a separate speaker
lookup failure (3B6FA41C; line BDD87938), plus the two earlier courtyard
guard warnings. Neither is masked or part of an acceptance count.

**Chapter 1 recording divergence isolated.** Same burning-tree fixture,
P37/P38 turn, P39/P40/P49 do not turn with old absolute input. The later
group's first active region tick and restored control are 16 fixed ticks
later. On P49 align ONLY ordinary recorded input by those 16 ticks:
`rs-tree-burn-4` at 54.720 vs P38 54.464, then `run-180` at 54.736
vs 54.480 from the same position (−0.90,2.45,−30.72). The uncontrolled
P49 input never took that turn. This separates an input/stream-ready
timing difference from a claim that the carriage door cannot work; only
a separately qualified fresh New Game proves present end-to-end progress.

**P51 native button UV.** Selecting the correct material alone exposed
another independent bug: the triangle pointed down and the old shoulder
glyph was inverted too. Original 8A1C20 -> 8A2CE8 -> 8B3390 assembles
the corners; 8B3328 -> 8B32D0 -> 8B2B78 writes (u,1-v), as it does for
ammunition. Reuse the proven row mapping only on the button material
and preserve screen-space positions and localized text. P49, P50, P51
at the same real frame 2070: wrong shoulder, inverted triangle, upright
green triangle + HOLD, respectively. P50/P51 pixels differing >8/255
are confined to (1049,593)..(1120,654). 130 ordinary and 5 installed
tests passed; the real hold-vs-tap verifier passed. No PS3 video
comparison or multi-frame button flashing parity is implied.

A sixth original-disc fixture locates the missing Flynn approach: nav
shapes 2393 and 2394 have no planar links. Traversal placements 1611 and
1612 point from 2393 into 2394; 1613 points back. Their ai.bin definition
and actual anim-soldier.pak clip are both 9DF013C5, `vault-1m-1m`. A
planar route exists before and after each forward traversal; the previously
supported `run-drop-down-0-5m` is not this action. This is a geometry and
resource proof, not live gameplay acceptance of walking/vaulting yet.

**P52 live second-boost approach.** Preserve the script's pending walk
across its actual AP, use the retail actor root drive, and continue
walking only after verifying the landing navmesh (no forced placement).
Same Continue save and hold-△ track: begin normal approach at 34.336,
start vault at 35.264, measured landing at 36.992 on the exit mesh
(-144.262,-2.496,91.262), and resume walking. The two actors and ladder
now start together at 38.592, not immediately at 34.336; return control
at 44.240 and Flynn starts his gas-leak traversal at 48.400. The prior
off-nav warning is gone; two inactive guard and two dialogue warnings
remain. The missing speaker 3B6FA41C is the name drake, the original vox
BDD87938 contains mus-drk-n-second-boost-002 with an any-character track.
That identifies the missing line but not a global alias rule. This is
not the first well's ladder, not natural chapter completion and not a
synchronized PS3 video comparison.

Ordinary recorded play following the second boost: after Flynn starts the
ladder's second track at 50.880 s, turn the camera towards it; move and
press Cross. Drake catches body 583 above the floor, alternates left and
right grips, pulls up, and is on the actual upper platform at 69.168 s
(final root -150.70,2.99,89.23). The checkpoint is a normal Continue
save produced by the first museum-well route, not a task-start launch.
Track: crates/crysirror-naughty-dog/tests/data/museum-steam-storage-to-upper-ladder.json.
The hold/tap verifier accepts --ascent to check the handoff, climb
and controllable platform. Follow-on normal inputs reached the next two
higher ledges at y=6.03 and y=9.01. The valve is not covered by this check.

**P52 valve, ordinary input and controlled negative.** The same saved
sewer Continue, same approach, reaches rs-drake-close-to-steam-1 (87.872;
Flynn's warning 88.240) then climbs the authored steps. Edges 633–637
and 658–662 of museum-sewer-storage-ingame10 carry the five handholds on
the valve platform's +X face (around x=-157.01, z=97.66, y=11.41–13.42).
A normal approach, jump and pull-up enter rs-valve-cam-1 (100.320).
The actual interact region is **regionshape-4163**, not the camera
volume: its original script 22D2A4DB calls F8D3B056(527AE032,1,0);
state lambdas 163BC/163CC check repeated triangle / its last-press
interval (14685C). One fresh press at 110.240 starts turn 1; no further
press leaves the prompt active at 132 s. Same approach and keyboard V
every ten input ticks instead: Drake/valve turn tracks start together at
110.240/112.512/113.888, exit at 115.216, normal operation and original
museum-steam-vault objective at 115.504. Flynn plays his after-gas move
at 118.368. Frozen P52 + ordinary input, not a full-chapter or a PS3
capture comparison. See tests/data/museum-steam-storage-to-valve.json
and tools/verify_nd_museum_steam.py --valve --one-press.

**Fresh regression safeguard.** The old documented assignments for the
opening seat and cattle-car script are superseded by the retail input
ABI. The perch handler asks for script mask 0x4, which is Cross; D-pad
Right is 0x2000. The unaltered old recording therefore missed the
322.144 drake-bench-side clip on P50. Prior hurt-dyno-jump at 186.816
is an unrelated true branch; 200–314.880 character positions/events
reconverged. The failed phase-adjusted New Game was stopped upon finding
the pre-window miss. A fresh physical-action-corrected run is separate.

**P53, chapter 2: storage swing to catwalk (no checkpoint substitution).**
The original collision bar is storage-ingame mesh feature 70, across
from static rim 176/540. On the P52 free release, the correct action-pack
position followed the launch/fall align track but the model and hand
probe rotated independently towards the walking stick: yaw 1.57→0.71
in 0.192 s. The nearest receiving hand proxy remained 0.465 m from the
rim (normal grab radius 0.45 m). Measured final posed wrists stayed still
farther away. Both attempts signalled museum-catwalk at 47.760 s; the old
held-forward run actually entered a death volume and respawned at 51.584.
Releasing only the direction after launch restored the catch on the *old*
build, isolating the unwanted turning. Retail 0x6EE100 builds both AP
frames and sends position **and rotation** to 0x2E4B5C. For those two
driven states the port now composes edge × inverse(AP) × align when
setting both position and yaw, without altering grab range, clip speed,
gravity or other character movement. Same frozen source save, held-forward
track and surface: real catch 47.840, stable hang 49.936, pull-up to
Y=11 at 51.264, ground run 54.640, no reload. Neutral stick leaves Drake
on the actual static rim 540 instead. This proves ordinary-input traversal,
not same-frame PS3 wrist/skin parity. 131 unit, six installed Museum and
one installed swing-clip test passed. Recording: tests/data/
museum-steam-overhead-bar-to-catwalk.json; verifier:
tools/verify_nd_museum_swing.py with p53-swing-held, p53-swing-neutral,
p52-steam-swing-over. Both NPC/contact warnings remain visible. A distinct
original force-uboat-collision override ran 244 times after reaching the
catwalk and is not counted as supported from this result.

**First chapter second checkpoint.** Fresh P50 ordinary New Game proved
the physical Cross triggers drake-bench-side at 322.144 on exactly the
former failing input frame. The *later* timed-reach lambda 14AC8 needs a
new Cross while the reach has been established: script-funcs helper
35DF9F5C(1,4) dereferences the primary pad's pressed field, then checks
F6CB5A5B. Holding that Cross only from the start of the idle clip is not
sufficient on the newer pad ABI. Keep the negative log separate and
test a correctly timed fresh physical press; do not count the first
window alone as qualifying the rest of the level.

**P54 partial: chapter 2 catwalk collision override.** Original SS's
`force-uboat-collision` call (PPU 0x6723cc -> 0x15f480) refreshes a
priority-100, owner 0x97e5fdab, boolean override for frame + 9 + 30.
Implemented the exact producer and covered overlap/expiry in a runtime unit
test (132 passed). Original readers including 0x5409fc and 0x5432c8 read
0.50 while active instead of member +0xe4; 0x541d5c initializes that member
to 0.50 anyway. The legacy portable player collision casts do **not** yet
implement that whole consumer. Do not equate eliminating an unbound dispatch
with making the subsequent jump playable. 18 ordinary input state/region
records from 47.8–65.8s remain identical across the old/new builds.

The next, distinct jump toward Flynn's window is still **failing**:
from the catwalk lip (z 96.31, y 10.95) the correct movement enters
rs-flynn-to-window-1 and starts Flynn's second traversal, but Drake falls
past the original structure's lip (z 91.90, y 11.34–11.38) rather than
grabbing it. Aligned takeoff moves to x -137.48, z 91.70, y 7.33 at frame
4056 (foot, not hand). PPU 0x6c7740 selects idle-jump-long/run-jump-long
at native threshold 2.0; the current port always uses run-jump-long on
directional input. Exact native takeoff targeting, impact and velocity
producers still need proof before changing physics; do not extend grab reach.

**First chapter, subsequent fresh run:** after the bench window, moving
toward the bend and pressing physical Cross anew at frame 23764 triggers
shift-03-drake-jump-state-1 at 380.224, returns to a live rail at 382.352.
This is a real continuation, not a checkpoint. Later chapter handoffs in
this particular replay are a separate acceptance.

### P54/P55: the second window jump and the later, independent Circle input

The P54 left takeoff failure above was a **real solid**, not proof of a
broken jump. At x −137.929 the original museum-sewer-storage collision
triangles 18452/18437 (PAT 13) clip the head sweep while ascending: the
portable replay contact and original-asset query independently return
fraction 0.7348, normal (0.593, −0.805, 0). The right side is clear.
Ordinary forward/Cross starting at x −136.47 triggers Flynn's window route
at 64.224 s, catches the far structure at 64.912, pulls up from rail 494
at 71.520 and actually stands at y 11.37. No acceleration, grip threshold,
collision flag, or region was changed. The test starts at a real Continue
save written at the prior section, not a spawn on the balcony.

The genuine subsequent bug: the Circle hint at 73.104 tells the player
to go down over the facing edge, but physical Circle at 76.000 previously
entered corner-cover-right-enter-close. PPU 62C300 queries the Evade
action, 62AB18 tests the ledge feature, 62BBF8 binds a real ledge and
selects a rooted drop motion; 58DBC0 chooses the hanging/no-brace variant
if the rear brace tests do not both hit. anim-player's two forward drop
states automatically request 11E3B022 -> ledge-grab. Both proto clips
turn about 180 degrees and end 1.5 m below their action point. Implemented
the supported outward-facing **top-lip** case before ordinary cover; not a
claim to cover the native running/backwards variants or all candidate
ranking. The installed test reads the actual two packages and two real
clips: standing, facing out selects #499; standing facing in or 0.7 m
inside does not. Same real input as before: now run-ledge-hang-drop
at 76.000, hint-clearing region at 76.224, reverse-side rail camera at
76.352 and a physical ledge-grab at 77.296 [-137.97,9.87,89.79]. The
first P55 old static swing heuristic then enters overhead swing at 77.312
even on a neutral stick; that's a separate issue, not a finished catwalk.

Replay: tests/data/museum-steam-through-window-lip.json (begin at the
unmodified museum-steam-vault Continue save). Compare complete
p55-window-physical-circle-drop and p54-window-physical-circle-drop using
tools/verify_nd_museum_window_lip.py. Includes the two outstanding
npc-courtyard-3 warnings; no unbound natives or new fatal error.

**P56:** holding no stick after that same Circle no longer promotes an
ordinary hang to swing at 77.312. Retail overhead controller vtable
slots d74b00 (5acd88; magnitude >.3 and the forward 45° gate) and d74b08
(5a91e0; the only code site with the ledge-overhead-swing-enter SID)
distinguish intentional entry from merely being on a suitable rail. The
portable used that directional gate for directed grips, not static ones.
Use the same gate to initiate a swing on a static grip. Releasing the
stick *during an already accepted swing* does not restart it. At 81.44s
P56 is quietly hanging #499 at [-137.963, 9.945, 89.791], with no reload;
P55 on the identical recording would already be swinging. Use
verify_nd_museum_window_lip.py --require-neutral-hold. Replayed the prior
actual overhead bar as a positive and release-neutral control, too:
46.784 launch, 47.840 physical catch, settled 49.936 in both; the held
case still pulls up normally, and neither reloads. This qualifies static
entry and does not imply perfect sideways traversal on the outside bend.

### 2026-12-12 P57: two independent controller-level regressions

**Chapter 1, cattle-car exit.** The retail kickable gate's closed-state update
in ss-global accepts either `falling` or `14ec5aab` on its configured gate-lock
process. The lock and chain animation alone never establish that the door has
opened. The player has to hit the lock, then interact with the door. In the
earlier P50 fresh-New-Game recording, the shot passed another surface instead.
To isolate input, we used the ordinary aiming control for 13 fewer ticks to
match the prior successful contact direction. This makes the one shot hit
the original lock entity (307), without any change to aiming or collision.

That exposed a separate regression in P47: while splitting native character
move-state from script state, the implementation of the adjacent independent
`get-script-state` was inadvertently removed. It was present in HEAD.
PPU 7D578C uses 710C58 then 7C733C to resolve either an object with an
attached SS component or an SS process; returned value is its actual state
symbol. An unresolved target returns zero. Restored the distinct binding;
did not override the gate or force the objective. An installed ss-global
test covers explicit lock/self queries and the process reaching state
14ec5aab; 132 normal tests also pass. In two same-input checkpoint runs
using the true first train-wreck world, the initial locked kick fails on
both. The lock is hit at 125.040, its chain runs at 125.056/125.856, and
the next real Triangle at 126.640 originally repeats the failed kick.
After restoration it plays both cattle-car-exit-door-anim-b and
cattle-car-exit-drake-success. See tools/verify_nd_cattle_gate_state.py,
chapter-audit/cattle-transition/{p56-door-manual-reticle,p57-door-same-reticle}.
Separate uninterrupted P57 fresh New Game: chapter-audit/p57-native-gate-full-newgame.
Do not count full Chapter 1 unless its final verifier succeeds.

**Chapter 2, exterior gallery to storeroom.** On ordinary keyboard-pad
inputs from the earned steam-vault Continue, Drake shimmies the outside,
drops to supported lower floor, goes down the narrow staircase, and enters
the reveal without a task skip. The paired original courtyard-reveal-flynn
and courtyard-reveal-drake performances both start at 112.048, last
14.5 s, and return Drake to real ground at 126.560. The companion's
next original navigation request targets pos-flynn-in-storage-1. Continuing
on foot via rs-task-catwalk-complete-1 changes to museum-storage-room at
145.424 and writes a loadable storeroom save. The normal Continue on that
save places Drake at [-115.685,8.641,77.348]. Walking to rs-lock-pick-igc-1
and making a new Triangle press at 69.760 starts the 23.17 s synchronized
original lock-pick-drake, lock-pick-flynn and lock-pick-lock-pick tracks.
This is **not** the subsequent alarm-panel interaction, nor a claim of
finishing the museum. NPC warnings for records cb820b4d/86a3d188 are open.

One visible failure persisted on P57: the courtyard camera remained fixed at
[-131.141,7.441,82.012], forward +Z, *after* control had returned. Retail
ss-museum: ss-courtyard-reveal 88d27aac / animating state +3514,
track 0 waits on the 14.5 s Drake clip; parallel track 3 +1aa5c waits
for exactly **435 frames**, then +1aa6c explicitly disables the same
animated camera. The diagnostic native trace sees the 435-frame wait but
no camera disable: the coroutine stopping the old state retires its
already-due timer. Native 7D6914 registers a timed script thread through
7DA8C0. P58 checks these already-due timers in the same dispatch as
already-due animation callbacks. It does not special-case the museum or
speculatively start later tracks. The neutral, identical route is saved
as tests/data/museum-steam-through-courtyard-reveal.json. Compare with
tools/verify_nd_museum_courtyard_reveal.py; changing the source without a
successful real player A/B is not acceptance.

P57 short gate verifier **passed**: the next original task,
train-wreck-flaming-boxcar, starts at 135.680. That longer activity newly
exercises is-japan? once and retains disable-low-cover-exit-around (177),
a null vox warning and gate's missing optional tag a3cb433d; not a clean
all-natives result. P58 same-input, neutral courtyard-camera verifier
**passed**: release and player handoff both at 126.560. The new actual
eye is [-126.119,10.195,81.101], 58.716° vertical FOV, vs the old stuck
46.692° locator; identical player position and dialogue sequence start.
132 ordinary unit tests pass. No same-frame original PS3 optical comparison
of the lens is claimed.

P58 after camera release changes the axes of later ordinary inputs. Re-recorded
that short part using the visible free camera: the outdoor sequence now
naturally writes its museum-storage-room Continue at 147.424, not by
teleporting or pretending the previous stuck-camera inputs should still
work. tests/data/museum-steam-to-storage-room.json is this recording.
From the earned storeroom save, the next two different interactions also
share one recording, tests/data/museum-storage-lockpick-to-alarm.json:
fresh Triangle at the exit door runs all three 23.17 s lock-picking clips.
Then Drake physically returns to the other side, catches real edge #22
at the alarm crate (feet 7.50, top 9.495), and climbs onto it. From
underneath, the alarm is not interactable. Entry into rgn-hack-alarm-1
at 139.056 enables the prompt. Triangle at 144.080 runs both 7.60 s
original alarm-box-drake and alarm-box-deactivate clips. At 151.680 the
camera and player return normally; Flynn receives his original navigation
order, enters the door action at 152.400, then waits there. This is not
yet identical to actually opening the exit and reaching the outdoor guards.

On returning physically from the alarm, the second crossing of
`rgn-open-door-2` (170.368s) sends the original event to the waiting
Flynn. The retail actor `2d472105` and door `87179460` start the
three-second `door-open-flynn` and `door-open` tracks on that same tick.
This is independent of the earlier lock-picking performance. The
`--opening` option to `tools/verify_nd_museum_storage.py` checks both
performances and fails if the exit opens before returning; the input-only
fixture is `museum-storage-lockpick-to-open-door.json`. No task warp.

For the controls audit, the two ladders are different actual objects:
`06f4037a` plays `boost-1-ladder-2` in the first well (Flynn helps
Drake reach it, Flynn later climbs). The upper manhole is not this ladder:
it is `1c6ddefa` and has three stages with both actors. The subsequent
boiler-room ladder is `0f763814`, with the `boost-2-ladder-1` tracks
(Flynn goes up first, then Drake climbs). The first D-pad Up is the
look callback, distinct from the well/cover's fresh Triangle input;
the boiler preparation checks **held** Triangle and cancels on release.

### First courtyard: no more unearned guard takedown (P59/P60)

Same earned storeroom save, controller recording and player position: after the
workshop, crossing `rgn-enter-courtyard-1` at 216.768 s runs Drake's 9 s
animation, Flynn's 15 s performance and the 5 s door. Input has been released.
At 227.552 s the real `museum-courtyard-1-start` begins. P58 falsely changed
to `-first-guard-dead` at 228.816 s; P59 did not after 15,480 ticks. Independent
direct-task negative control: with no input at all, the 1.280 s false transition
also disappeared and the guard stage was still waiting at 8 s. A negative
control is not an accepted stealth takedown. The `npc-courtyard-3` contact
warnings concern a different original NPC and are not marked fixed.

Native `ss-museum.bin` process D28EEA51 spawns the single member of group
3DC17F29, `npc-courtyard-1`, at 831E2240. Its update at 1D01C checks
that the encounter has started **and the group has zero living members**.
The actor record in `museum-courtyard-1-ingame10.pak` is retail class
F7AC02F5 (`SecurityGuard`), which we neither registered nor retained as
alive independently of visible geometry. No kill or hit actually happened.
The new runtime records script-born NPC life even when a mesh is unavailable.
Installed-disc regression checks unspawned → live → actually dead → removed;
`tools/verify_nd_museum_first_guard.py` checks the real before/after window
with `tests/data/museum-storage-through-first-guard.json`.

P60 separate appearance test: variant `security-guard-01` in the original
guard spawner selects `sec-body-med-01` and one authored head, both skinned
visible sections, on `npc-normal-base` with `anim-security-guard`. Include
the animation-library set in the cache key; the same rig can be registered
with different guard vs soldier libraries. The installed test checks both
sections in their original actor packages. This does not by itself prove
that the actor is in frame, has the right pose or performs the tutorial.

### Chapter 1 tanker skylight: real mantle versus old spurious overhead bar

An updated fresh New Game reaches the native cattle door at 806.272 s,
flaming boxcar at 815.296 s and tanker at 877.456 s. A previous input then
left Drake hanging without pushing in at the skylight. P34's older route
had progressed because this edge was misclassified as an overhead bar.
Do not restore this accident to qualify a test. In the current scene the
same catch is at [0.61,18.31,-81.85] (15.040 s, direct tanker fixture).
Holding the ordinary stick toward the ledge at 15.200 s instead of letting
go starts the actual ledge climb. The native `rs-hill_slide-1` region at
16.320 s triggers the 3 railcar tracks and `drake-washing-machine`;
`tanker-explode-1` and cap enter at 19.120 s. Full-campaign merged-input
requalification is tracked separately from this local milestone.

### Museum guard approach, control mask, and native animation-set dispatch

P61: `player-disable-controls-explicit(0x8c)` is not a whole-pad disable.
5B67C4 / 5B67E0 / 5B6854 clear individual digital actions. Script action
order 137B28/14685C gives Cross, Square, R1; both analog sticks still work.
The old implementation treated the unrecognized 08 and 80 bits as a lockout.
Player A/B in the same storeroom Continue (P60 vs P61): the identical physical
right-stick turn and left-stick movement starting at 229.120 s moves Drake
from [-100.135,9.5,69.088] to [-98.837,9.5,66.087], versus exactly zero
on the old code. This enters `rs-setup-stealth-kill-1` at 230.688. Continuing
on the same input route enters `rs-stealth-kill-training-1` at 231.536.
An unchanged retail `melee-stealth-training` script in ss-global.bin
queries the region and `player-can-melee?` before starting its message
and eventually calling `player-initiate-melee`. The old adapter implements
both as unconditional zero. Fixing the sticks does not fix this tutorial.

P62: The actual body and head have external skeleton 6077142A
(npc-normal-base); neither has an embedded skeleton. Looking up an animation
set using that rig's *filename* selected no logical set, resulting in **zero**
NPC controller clips. Retail 1CF7A8 → 1E34B0 reads optional type-1 spawner
property 7A149B4C (zero by default) into spawn-data +90, absolute actor +1844.
The guard vtable D67568 selector at +204 → 1FCB94 reads that byte; 1FCE74
chooses C4DC5D0F (regular) or 08E2836B (flashlight) and registers it through
vtable +254 → 1B7BA4. First-guard's actual property is absent, so the regular
set must be used. It maps all three ambient tree inputs to actual
`null-add` / `grd-idle-c-nw` in the installed packages. This is a class/asset
binding, not a hand-authored pose; mixed regular/flashlight instances must
not accidentally share one logical clip library. Installed-disc asset test
and distinct setup both pass; moving/patrol/takedown and same-frame PS3
visual parity are separate checks.

P63 (Chapter 2, first courtyard): correcting the rig alone still switched
the first guard to an armed idle with zero of five compatible leaves. Retail
1E34B0 writes spawner properties 1D91F3E7 and 7C87FF22 to spawn-data
+4/+8; 1CF7A8 recognizes `ambient` and `holstered` and sets the animation
controller via vslots 5C/7C. 1EDA40 reads vslots 60/80 and indexes the six
retail idle states at B174EC as `3 * gunout + demeanor`; it does not read the
perception system's knowledge state. This guard's explicit column and row
are both zero. Separate the two animation selectors from knowledge instead
of selecting an unloaded gunout fight tree when Drake approaches. The
installed-disc test verifies all six known table entries. Normal storeroom
Continue, same real input, camera and frame 15480: P61 held both arms out;
P63 visibly holds them down, from `grd-idle-c-nw`. Files:
`museum-continue/p{61-first-approach-live-input,63-courtyard-guard-two-key-stance}/state.png`
and `museum-continue/uc2-first-courtyard-guard-p61-p63.png`. This is not
a same-input PS3 recording, a patrol verification, or a successful takedown.
NPCs without identified native selectors still have the older fallback.
The old autonomous sight/knowledge model, including the close-radius
shortcut, is not a faithful replacement for the retail knowledge controller.

**Next native gate, not falsely marked passed:** player-can-melee? (6748B8 →
5DC3B0 via vslot 50) caches a chosen action, actor-handle and asset/record
at controller +216/+220/+224 and sets +228; success means a compatible
handler exists, not just a nearby NPC. Query 5DB9E0 requests category 1.
5D4EE0 enumerates the registered handlers in that category, evaluates
individual vslot 28 predicates and ranks eligible choices; the initial
distance/visibility scan is not the whole predicate. 5FC04C installs the
paired open-back KO clips in this category. Original guard animation data
has both hero/NPC roles of those pairs; the prior generic default-combo
controller does not implement that choice. The native player-initiate-melee
(670DF0) sets byte F6359D: 5A13F0 and 64C69C consume/clear it and call
57F9D8, which requests an action from the controller. It does not directly
award a defeat. Definitions, original gates and positions are kept in
`museum-continue/p63-*-{selector,position,predicates,shared,setup}.c`.

**First guard, moving pose check (P63):** With camera eye/target and actor placement held identical on the same physical replay, GPU-skinned samples for body and head changed between 235.104 s and 242.784 s. Body: 30/32 sampled points exceeded 1 mm, maximum 12.15 cm. Head: 16/16, maximum 22.07 cm. This verifies idle motion, not locomotion or a patrol. Raw per-frame samples and differences: `museum-continue/p63-dynamic-guard-joints`, `museum-continue/p63-idle-joints.json`; 133 runtime unit tests and the installed Museum guard test passed (114 installed/long tests ignored by the normal run).
The melee query is not allowed simply to choose the punch-in-air handler: D7C2A8 vslot E4 returns true (5F594C), and 5D4EE0 excludes that action in query mode. The paired rear interactions use vslot E4 = 5C6E20 (false). Their immediate animation library is `actor27.psarc/anim-security-guard.pak` (not the fight-museum package). No takedown or first guard defeat has yet been accepted.

**Museum actor animation binding and paired-action audit (P64).** Retail actor animation lookup 2D3C88 → 2EAC18 → 2E95C8 matches both the ANIM bank (+34 from item) and compiled joint hierarchy. The receiving JOINT_HIERARCHY stores its animation bank separately at item+3C. In the extracted guard package six clips target Drake's bank 27E57F43/hierarchy EF94465D, while 61 target the NPC bank 2628A5DC/hierarchy 6077142A. The ordinary actor loader now checks both words. This is intentionally not applied to directed story animations with an explicit cross-rig retarget. Unit suite 133 passed; the installed museum guard test additionally checks both actors and mixed/wrong bank vs wrong hierarchy. Frame 15480 of normal Continue with physical walking still shows the correct three idle layers and a living first guard, not an automatic takedown. The last close approach reached 0.90 m. The two recorded missing-contact/preoccupation messages refer to the third courtyard guard, not the first.

`tools/replay_nd_paired_registry.py` runs two unmodified PPU action static initializers in a private QEMU guest (separate ELF loadable segments), then optionally the actual asset-compatibility predicate 5D7960. The two initializers collectively recorded 38 category-1 rows, not 38 actions available for this guard. The ordered rear sleeper and backhand registrations F4E790/F4E940 both have priority 23. For *each*, both real role-name/bank bindings accepted; either absent entry or either wrong bank rejected. All ten controlled native results are in `museum-continue/p64-retail-pair-controls.json`. This isolates only the resource gate, not target/facing eligibility or the handler actually selected in a PS3 session. Target selection and the first actual takedown remain open.

**P63 true New Game to next chapter (formal continuous route).** Starting with a new empty save, 84,466 ordinary-input frames passed the authored opening, flashbacks, wreck, tanker, later boxcars and dagger, then produced museum-start once and both retail sewer entry lines. After normal movement Drake traveled 4.15 m and settled idle; the 15 snow sequence checks passed, retained script errors and missing natives were empty. See `chapter-audit/p63-fresh-ch1-release-settle/acceptance.json`. This verifies this one first-to-second-chapter route, not all inputs or audiovisual parity.

**Museum first guard (P65/P66).** A real approach first invoked player-can-melee? at 231.536 s (1.694 m from C2003023, delta Y +0.064 m); closest observed sample 0.636 m. Fixed the known native-class faction defaults (SecurityGuard/Soldier = 2, SlaBeast = 3, player = 1), checked against all three unmodified PPU constructor writes and the original 85A58 matrix initialized at 86020. The player and Flynn now differ in faction from guard C2003023; the same approach still reached the gate but did not execute the takedown. The generic NPC awareness path rotates the guard on that approach. Do not mistake a hostile faction or passing animation-bank predicate for a successful rear attack. `museum-continue/p66-retail-type-factions.json` and `p66-first-guard-class-affiliation/run.log`; all 134 ordinary unit tests and separate installed guard test passed.

**P67 registered Square tutorial, independently of the still-blocked first guard.** The retail global script 133C4 enters its card after the region and the positive player-can-melee? query. D46D4 passes the first three script arguments to D45C4. D45C4/CF824/D0448 use the independently registered message.bin row, not a missing hud-settings element. The first guard calls 3F633210 (English text E8C5E1A8 with the original Square glyph). The zero-element path previously only logged a hex id. Parsed the 100-entry table and connected the two records with the verified, unconditional modal Square profile, preserving explicit text overrides. D1AF0 freezes clocks [1,0,5,6,2] while using independent clock 3 to advance the card. D0448 gives x=250, ordinary y=H-150, width=W-500, RGB E0/E0/E0, alpha increasing 4/s. D0E08 samples the rising raw controller mask 40, not held or the adapter's unrelated button encoding. D1AF0 latches an early press and enforces the record +30 minimum (1 second). Original-PPC controlled controls: six of six matched (Cross, Triangle, idle, held Square all rejected; fresh Square alone or together with Cross accepted): `tools/replay_nd_message_button.py`, `museum-continue/p67-original-card-input.json`. The installed-disc test drives real spawn-message and despawn-message, authored text/glyph, override, hold-vs-press and early/late timing; passed. No assertion that the normal first-guard approach entered this card yet; other menu/message profiles and conflict priority remain separate.

### Chapter 2, first courtyard: P67 card and P68 vision (not a takedown)

From the genuine storage Continue, the same player-input replay reproduced the
first tutorial query at 231.536 s (65 logged query samples in 15,480 frames).
The registered text/clock/Square predicate were independently exercised, not
mistaken for reaching the card or performing the attack on this playthrough.

The disc SecurityGuard vtable +0x1E0 returns 0xF19E22DC. The selector 2512E0
loads the group from ai.bin settings 5BFCA00E+12; 251490 takes the record in
slot 1 for knowledge 1, slot 2 for 3/4, and slot 0 otherwise. Sparse override
records fall back per slot. 252B80 builds the original 608-byte job. Its CPU
fallback 1E1E08 calls 1E0E28 on a 0.4 m contact sphere. The distance test is
against the centre and each horizontal/vertical plane is padded separately.
Inner candidates are outer candidates too. Rust vs original PPC: both mask bits
match at 278 controlled 3-D positions for each of five states (1,390 pairs).
The unaware guard rejects rear positions at 2 and 4 m but not at 1 m. Thus the
old 5 m all-around instant detection is not native. These masks do not
establish unobstructed sight, change the AI state, select a paired animation,
or defeat a guard.

1FA86C registers targEye on headb (+0.07 local Z, +π/2 about local X).
1B0748 caches its animated pose; 1A6B84 also uses the look target's pitch rather
than simply reusing the eye joint quaternion. Nine synthetic poses/angles were
run through the original getter with no scripted/per-weapon orientation
override. tools/replay_nd_vision.py reproduces this plus both visibility masks
offline from the owner's retail revision and extracted ai.bin. Angular/LOS
checks, suspicion accumulation, scripted overrides, and first-guard ordinary
button-through-defeat remain distinct acceptance criteria.
The actual P67/P68 normal-input replay from storage (identical 15,480 frames)
now distinguishes a real in-game outcome. At 231.536 s, Drake is at
[-98.664,9.500,65.244], 1.694291 m from C2003023. P67 had already turned the
guard (yaw +0.1672, knowledge 4); P68 keeps the authored away-facing heading
(-2.8798 rad) and knowledge 0. Both still reach combat later on that
uncorrected straight-through input. The host currently uses conservative
multi-contact rejection, not proven original slot selection or knowledge
accumulation. Ordinary paired takedown remains open. Fine-grained same-input
evidence: museum-continue/p68-same-input-guard-awareness.json.

**P69 stationary NPC pose handoff (independent of awareness/paired actions).**
P67 vs P68 at 14471 produced identical 1280×720 pixels despite different
simulation headings: it is not evidence of a visible turn. In the host update,
locomotion published only changes observed between its own entry/exit, whereas
the subsequent contact update wrote yaw directly. On the following tick that
new yaw was already the entry snapshot. A truly stationary actor's meshes and
script locator consequently retained the old transform. Both producers now
publish changed root poses through one function; a bound/ordered actor is
not forcibly turned. Regression checks every rendered piece, script locator,
unchanged position and no redundant transform on the next update. P68/P69
ordinary same-Continue route at frame 14562 now shows the guard (left of
Drake) turn from his back to looking toward Drake; 16,294 pixels differ by
at least 8/255. Evidence: museum-continue/p69-{before,after}-facing-14562,
p69-guard-facing-native-resolution.png and p69-host-tests.log (137 passed,
115 optional installed-data tests skipped). This fixes the visible *heading*;
it does not prove a native turn clip, native awareness timing, delivery of
the Square tutorial or the paired takedown.

**P70 paired first-guard eligibility; original-code fixture, not a takedown.**
The retail first-courtyard security guard and Drake were at 1.694 m during
the ordinary Continue replay (231.536 s). Replayed the actual common gate
`5D7134` and per-family virtual predicates `601B78` (sleeper) and `601D00`
(backhand) from the original executable on PowerPC. In a controlled fixture
using the actors' original animation-bank and skeleton signatures, live types,
recorded transforms and faction, **both** are eligible in the recorded unaware
state. Both reject states 4, 5 and 6; both accept exactly 0.5 m vertical
separation and reject 0.50001 m. Verified both signs, 11 controls per family.
This makes the stationary NPC's awareness behavior relevant downstream but
does not identify which of the two (or an alternative) the controller selects.
The selection also consults a world query, the actor/focus roster, paired
action priorities and prior-use history. Do not explicitly start these clips
based on range, manually kill the guard, or count this as the Square tutorial
working. Reproduction: `tools/replay_nd_paired_registry.py EBOOT.elf
--guard-pak anim-security-guard.pak`; `p70-two-retail-rear-predicates.json`
under `chapter-audit/museum-continue`. Original assets not distributed.

**P70–71 first courtyard, controller selection and visible tutorial.** A controlled
single-actor PPC fixture executes 5DC3B0 → 5DB9E0 → 5D4EE0, populated from the
two original category-1 initializers (38 registrations) and three real animation
packages. The first query is a 2 m radius, 1 m displacement swept sphere with
mask C0 (NPC/allied-NPC, not level). Either a controlled hit on C2003023 or a
miss followed by the one-guard roster produced backhand F4E940 for knowledge 0;
an invalid hit owner or alerted state did not. A competing ledge action was
excluded using its two actual 0.25 m radius sweep inputs and CrySirror's
ordinary-run measurements (horizontal clear, second downward sweep floor at
0.39500347, PAT1). These are **not** recorded PS3 broadphase results. The host
implements a deliberately limited single unambiguous rear, flat-ground branch.
Both parties' actual enter/follow assets and compatible skeletons must resolve;
the row tie uses native priority and last-use ordering. The binding locator
comes from the native guard root and relative heading, rather than warping
the guard to the player's guessed location. At 231.536 s on the genuine
storage Continue the original tutorial script now takes that branch. Frame
14540 shows its registered English instruction and original Square glyph
before the button is pressed; a fresh physical Square at 14660 closes it and
requests the paired action. Both role-specific enter animations started at
231.568 s. Artifact: museum-continue/Uncharted2-Museum-retail-stealth-tutorial.png.
This is not blanket qualification for the full HUD or any other fight.

**P72 first real courtyard defeat, positive and no-input controls.**
5F675C moves phase 1→2 when the original hero enter clip ends. In phase 2
5F5668 uses the initialized descriptor's frame count times 0.033333335:
55 for backhand, 150 for sleeper. The damage amount comes from 5F60BC /
5D77A4 and the guard's +234/+1B8 virtual dispatch; controlled execution of
1A4940 on a real health-component fixture confirmed the different zero/one HP
floors. This is independent of playback. In the genuine storage Continue,
both main clips start at 231.872 s; the actual damage marker occurs at 1.840 s
of the main clip, four listeners receive the NPC death, and the original
state script advances the task at 233.728 s. Without physical Square, the
same approach ends with the tutorial still visible, no paired clips and no
task transition. The captured P72 renderer still **returns the logically dead
guard to its living idle** after the main clip. Do not count corpse appearance
or the rest of the courtyard as passed. The two existing third-guard prep
errors (CB820B4D) remain explicit. See tools/verify_nd_museum_paired.py,
museum-continue/p72-positive-negative-acceptance.json and p72-native-action-marker.json.

**P73 terminal pose, actual route past the first guard.** The lethal paired
receiver's body (1105) and head (1125) are now held on the sampled terminal
3.50 s of the same native backhand clip that the living guard entered.
The last pose was previously overwritten by the living idle driver, despite
the earlier logical defeat. The original clip's terminal wrist is near the
ground (0.10 m; ankles 0.09 and 0.07 m). A matched, ordinary-input Metal
comparison shows the guard still down; the no-Square control does not start
the clip or advance the task. This is not a native ragdoll qualification.
See museum-continue/p73-terminal-acceptance.json and
Uncharted2-Museum-first-guard-terminal-A-B.png. After the defeat, ordinary
turns and walking around the doorway cross rs-task-courtyard-1-start-complete-1
at 252.432 s, start both roles of the 18.63 s tower-spotting animation,
advance to museum-courtyard-1-lower-balcony at 271.072 s and start Flynn’s
vault at 271.088 s. This does not certify the remaining guards, lower
balcony navigation or completion of chapter 2.

**P74 independent original AI task successors (not just the fork's seed).**
The actual task scheduler commits state 3 and releases its finished process
(7E6108), scans successors (7E6AB0) with 7E40B8 and its incoming-edge
callback at 7E1B78, then starts an eligible successor (7E68B0/7E63B0).
tools/replay_nd_task_prerequisites.py drives the real PPU code with Museum
tasks.bin edges and controlled in-memory runtime records. All 24 cases
confirm that every predecessor must be 3, and that a candidate already 2
or 3 is not started again. The host now remembers the genuinely finished
background arm across foreground advances and schedules its eligible next
script; a restart resets that transient state. On identical recorded physical
input reaching the lower balcony, the old build restarted start-ai and lost
both original start/move messages. The new build runs lower-balcony-ai:
the native script spawns guards 3, 22 and 23 (all six body/head entities
visible) and moves guard 3 by 2.85 m from its packaged placement. First guard
defeat, both spotting-tower clips and Flynn's vault retain their exact times.
The earlier two script warnings when guard 3 is not yet born still occur in
both runs. This is **not** proof that the balcony can yet be traversed or
that all three can be subdued. Reproduce with tools/verify_nd_museum_parallel_ai.py,
p73-walk-around-the-doorway vs p74-courtyard-exact-side-controller in
museum-continue; raw records p74-native-prerequisites.json and
p74-ordinary-controller-acceptance.json.

**P75 balcony vault to lower planter, original Circle instruction.** Normal
input cleared the diagonal railing and landed 3.5 m below it in
rgn-disable-controls-1. Drake then walked up to the original planter trigger,
rs-put-player-in-low-cover-1. The original ss-cover-transition-tutorial-1
(1C28C) spawns message 5E6C478B, whose message.bin flags 0x101 and unconditional
callbacks are distinct from the first courtyard Square card. D1AF0 uses bit
0 to freeze gameplay; D0E08 maps bit 0x100 to raw rising 0x80 (Circle).
Seven controls on the retail PPC code reject neutral, held Circle and the
other three face buttons; freshly pressed Circle works alone or with Square.
The actual English row is 9E52A078. The old build silently logged its ID;
the new ordinary player renders its glyph and stays paused at 302.688 s.
Same input plus one fresh Circle dismisses it, resumes game time and runs
the retail scripted walk towards pos-drake-cover-start-1. **Still open:**
the script next sends E0837C93 to the native player; actual host presently
logs it without entering the expected cover pose. The native receiver
5B4538 sets a one-shot request, consumed at 64BF28, which uses 5572D0 and
the original actor's 1914-component virtual slot +1C (5540B8). This is
a candidate selector, not evidence that every message should force cover.
See tools/replay_nd_cover_message_button.py, tools/verify_nd_museum_planter.py,
museum-continue/p75-{retail-circle-card-input,ordinary-circle-card}.json and
Uncharted2-Museum-original-circle-cover-card.png. The earlier presence of
the guard now also has an authored coordinate check: from its actual
pos-npc-courtyard-3-spawn-1 to the observed actor is approximately 5.84 m;
the end is 0.03 m or less from pos-move-to-1. The 2.85 m A/B number compares
the new actor against the separate placeholder mesh transform in the old run.

### Ch02 courtyard planter: stationary scripted cover request (P76)

The modal is not the cover input. On precisely the same earned-Continue,
Circle-dismissal input, the unmodified tutorial walks Drake to its starting
mark before asking the player actor for E0837C93 (defaults 0,1). Previously
the request was discarded. The binding queues it once for the grounded
controller. For the verified static straight low-wall case, select an
eligible active feature, check its outside floor, height (0.7–1.8 m),
crouch clearance probes and ground support, then use the actual player's
heading to choose the side. No actor is teleported behind the player or
killed, and no extra controller press is inserted.

Offline retail PPU check: tools/replay_nd_museum_low_cover.py. Capture the
output with --side front, back, west and east. 5572D0 queried the genuine
courtyard FEATURE_DB, and the 58 constructor-registered score virtuals ran
with original static collisions. Front selects only EdgeEnterLeft #1143,
back only EdgeEnterRight #1141, west only EdgeEnterRight #1142, and east
only EdgeEnterLeft #1144. The original front target from 56B9D8 is
(-103.950,6.000,52.749). The release player entered at 305.376 s at
(-103.925,6.000,52.749) and faced toward the wall, instead of standing
still on the approach side of it. The witness omits dynamic actors and
runtime spline registries, and is not a whole-scene console capture.
Neither all possible action scores nor the original continuous root/skin
alignment during the slide are implemented by the bounded host branch.
In P76 the actual game still did not settle into the visible crouch even
by 384.592 s. The enter state existed but the rig's requested-state list
excluded *all* cover trees, leaving its base animation duration at zero.
This is a separate integration omission, not a missing clip in proto.pak.

### Ch02 planter: actual animation, native starting phase and left-stick script (P77–P79)

P77 restored the 16 *requested* cover trees to the player-rig list; their
ANIM clips were on the disc. P78 corrected the selected near-ground state:
retail 56D288 actually sends the action's +128 state to 4FD72C, not a
close-enter state derived from the nearby target. P79 ran 56D288→2EC850→
2EB0F8 in an isolated PPC fixture with the actual proto.pak animation
reference channel. All four stationary fixture sides agreed with the new
Rust phase search: front/east use 0.51923096, back/west use 0.5625.
The source has the genuine actor geometry, animation, raw features and static
collision queries; dynamic actors/spline registries and ancillary notifications
are not emulated. This is not a frame-by-frame original-console capture.

On the identical earned Chapter 2 Continue + Circle route, regular Metal player
starts run^slide-3-5^cover-low-l at 305.376 s, then transitions to the
retail left low crouch, nw-cover-low-idle-l, at 306.064 s (formerly 306.768
without the source phase and never crouched before the rig fix). Final
measured position is within 0.03 m of the native target. Consuming a fresh
left stick unlocks the original scripted tutorial (process c3430824, wait
7befef34 → 83613a82); neutral stays waiting. The installed original lambda
4163dfd7 accepts absolute magnitude above 0.1 on either left axis. That
progress alone is NOT physical sideways cover movement, a corner transition
or defeating the next guard. The entry still aligns the world root up front,
so full sliding contact is unverified. See tools/verify_nd_museum_planter_pose.py,
tools/replay_nd_museum_low_cover.py --animation-pak, and captured p79
native/ordinary traces in the same museum-continue validation directory.

**P80 nonmodal cover tutorial, not a corner-movement claim.** Two zero-flag,
unconditional rows repeated in the P79 ordinary script output had never been
rendered. D1AF0 uses the normal clock on this path, not the modal real clock;
the original rows use duration 4 or -1, no repeat, and share the centered
style in D0448. An explicit despawn removes the matching id, not the other
hint. The registered raw input and player clock remain live. The player now
visibly draws the stick+Circle transition message (C514BF32) at 311.952 s;
compared to P79 at identical input and time, the only changed pixel bounds
are x379–900, y564–599 in the 1280×720 Metal capture. With neutral input the
separate move-along-an-edge reminder (E26D562F) is visible at 337.072 s and
absent again at 340.272 s in the still-waiting script. Installed-disc test
covers both exact strings, glyph tokens, the four-second expiry and targeted
despawn. These scoped source-free messages do not implement other conditional,
repeating or competing original message profiles.

**P81 straight low-cover motion: original action, animation and contact witnesses.**
P80 displayed the instructions but the host intentionally returned ground speed
zero during all cover states. In the post-entry front-wall pose on feature
#1143, BCAS20097 55F844 selects EdgeMoveLeft (0EC72786) for world +X,
EdgeMoveRight (233689C2) for −X, and remains EdgeLeft (17759BC8) for neutral
or a stick into the planter. 554DA8 saves the outgoing side 3, selects the
new action through its real registry, and reaches 561678→56140C→4FED6C
with goal 07BC6011 or 7AB8EECD. This is *not* the direct-state 4FD72C path.
The original player-settings symbol 76D51F47 was taken from its original
DC payload rather than guessing the timeout used by 55710C. See
`tools/replay_nd_museum_low_cover.py --movement-settings <player-settings.bin>
--animation-pak <proto.pak>` (the original static ground/feature packages;
no other actors or moving cover). Original footprint: side clearance,
dynamic-character mask, outside-floor support and a wall at the adjacent
anchor. A static-geometry-only replay cannot establish contact with other NPCs.

4FD03C's 2E7A30→2E398C command targets a state, not a named transition.
The original breadth-first 2DFB38 and 2DFD50 current-time guard on the
actual anim-player graph select the turn/step/stop edge, including the
0.50 normalized-phase gate from the left stop. Eight requests across both
directions match our test and the owner-ELF script
`tools/replay_nd_museum_cover_animation.py`. Prototyped movement applies
the captured clips' align delta relative to the authored AP rotation; the
two first-foot animations travel +1.057/−0.876 m over 0.4 s in this wall
frame, not at the generic floor locomotion speed. This is bounded to a
script-selected fixed/straight low edge, not full cover, corners or combat.

P81 normal Continue, frame 19700→19960: the only change to each genuine
input log was a 30-frame D or A hold then release. Against neutral
(-103.92485,6,52.74863), the final offsets were (+1.00943,0,0) and
(-0.39148,0,0) respectively, with left/right rest restored and the
lower-balcony task unchanged. The asymmetric travel includes the original
side reversal animation. `tools/verify_nd_museum_cover_travel.py` checks
input deltas, original native and animation witnesses, actual poses and
physical positions; see p81-final-gameplay.json. No transfer around the
perpendicular corner is implied by this straight-edge result.

### P82 · Chapter 2, the front planter's forward-Circle corner

The ordinary planter tutorial explicitly asks for forward plus Circle. Straight
lateral movement is independent. The static front edge is feature 1143 from
the courtyard's ingame10 package. Guest execution of the retail EdgeLeft
selector 55F844 with the two tutorial inhibits F50503/F5047E *set* distinguishes
neutral/forward alone, reaching the east endpoint and an additional independent
F50528 (exit-around) inhibit. In 12 controlled calls only forward plus the
input bit near that endpoint, without F50528, selected 551DC460. Three radius
0.2 m casts (side, floor, then inward) came from 55EC7C: clear, supported,
clear. The live straight move's active action supplies its own 0.8-m lateral
probe through vtable slot 5C, rather than the empty manager's 1.0-m default.

554DA8 selects 561D30, which posts 6E8988B8 / edge-cover-left^evade-side-fwd
through 4FD72C; it is not a generic sideways jump or an automatic neighbor
snap. Control input in the first actual Continue pass selected that state,
then its authored fwd-exit state. The first implementation incorrectly treated
the render clip's first align quaternion (13.85°) as the action-pack's frame.
Unlike that rotation alone, the actual align × apReference yaw is 180°. In
the same ordinary route, at transition onset this isolated correction moves
the root to (−97.20,6,52.31), instead of (−99.66,6,52.89) on the wrong side.

The next **controller** is independent from the moving skeleton. At the
second phase 56B894→56B438 reads the animation state's placement through
5534A8→2E2780. Without external pose-stack overrides, 2E67C0 carries forward
the prior state placement. From (−98.39568,6,52.74863), the retail program's
ground probe is offset to (−97.39568,6.5,52.24863). It scores the registered
SplineEnterRight, EdgeEnterLeft and CornerEnterRight against actual courtyard
collision, selects EdgeEnterLeft at **1144**, and posts **143CE67C** /
edge-cover-left-enter-steep at phase **0.50000018**. Its destination is
(−98.00233,6.00011,52.24863), facing −X. Without held Circle or tutorial
override the second phase produces no query; a new press during the action
cancels the unforced reacquire. With the actual F50503 tutorial override,
reacquire runs even when the button is released. This is not a PS3 video
frame or a complete AI/controller replay. Original fixed-placement witness:
`tools/replay_nd_museum_low_cover.py --corner-handoff`, output
`museum-continue/p82-original-handoff.json`. The second-state SID was fed at
the animation boundary; all queries, selection, dispatch and phase were run by
the original executable. New public-player validation for the eastern side
and subsequent guard is separate from this original-code witness.

**P82 public-player result:** the same unmodified approach plus normal W+C
at 20510 triggers the forward animation at 320.768 s and its second phase
at 321.152 s. Without re-acquisition the replay ends in free standing at
(−97.277,6,50.879). With the native-bounded re-acquisition it enters the
steep-left animation, then rests facing −X at (−98.002464,6,52.248634).
Euclidean error from the full-precision isolated native target, using its
actual four-control run, is 0.000229 m. This verifies one static front→east
transition on the live level, not dynamic/spline/corner contact in all
scenes. Two pre-existing warnings from guard 3's pre-spawn phase remain
in both controls. See tools/verify_nd_museum_cover_corner.py, p82-gameplay-handoff.json,
p82-real-ap and p82-normal-catch. The reversible AP-only product is retained
in the validation area as a control, not as the final accepted player.

### P83 · Chapter 2, why the lower-balcony tutorial exited early

Retail ss-cover-transition-tutorial-1 state 2477BD3D independently queries
whether guard CB820B4D died, whether that specific guard has confirmed **the
player**, and whether Drake entered region 482CBC7D. These are not three
names for combat. In the old normal Continue, the second predicate caused
go(done) at 320.992 s, before Drake entered rgn-low-cover-stealth-kill-1
at 329.200 s. The host ignored the queried target argument. The
original 227828→1D2A48 checks live handle, generation and target status==3;
a null target queries any. tools/replay_nd_confirmed_contact.py: 8 retail
PPC cases distinguish other-target-only, stale and missing targets.

The normal route then exposed two independent producer bugs. Against exactly
the same movement file, p83-target-contact-real first confirmed Drake at
309.040 s, 3.741 m behind the holstered, script-bound guard. 2275E8→299FAC
changes ownership of an NPC skill, not its eye volume. Restoring its retail
SecurityGuard ambient view volume removed that detection, but
p83-bound-sensor-real still confirmed at 320.768 s from **peripheral-only**
sight. 252040→1D6FE0 distinguishes outer sample 2 from central, unobstructed
sample 3; 1D9728→1D9010 integrates two confidence values. 1D60B8 does not
confirm an outer sample even at full suspicion. In
tools/replay_nd_sight_status.py, for each of 2, 8 and 14 m only the
central sample reached confirmed in the controlled 30-update window. This
is isolated original code with controlled focus/sensor inputs, not a
console video, an exact live AI confidence clock or entire NPC simulation.

p83-peripheral-real now reaches the stealth region at 329.200 s with no
false target confirmation. The real controller takes state 70BB9931 and
requests (2A5AD5FC,0,0,FFFF), then stays waiting for player/guard. The
previous two pre-spawn script errors are unchanged, missing natives 0 in
this replay. The P83 HUD still logged the request **without rendering the
card**. P83 does not establish a from-cover Square takedown, general AI
timing, the whole block or parity with PS3 images.

### P84 · Chapter 2, real from-cover hint rendering and difficulty encoding

The no-element 2A5AD5FC message resolves CBC6C766 in original English
2.common. Single-player D1AF0 evaluates the row's unconditional callback,
uses gameplay time (duration 10000 s) and shows flags & 4 only with
profile+1DEC on and 57040 != 4. 13B870 directly reads that same tutorial
hints word. The branch does not consume Square: a different input process
runs the action and the script later removes the message. The printed
Square within the text is from the game's UI glyph font. This is one
profile, not blanket registration of all messages and not implementation
of the complete settings/options menu.

435B84 dispatches the menu's BUTTON_NEWGAME_{ULTRAEASY,EASY,NORMAL,HARD,
ULTRAHARD} SIDs to pending profile+1DE4 values 0,1,2,3,4. The profile
copy moves pending +1DE4 to current +1DE0; 57040 reads +1DE0. The previous
local menu mislabeled those five codes [4,0,1,2,3], causing unrelated
script and hint queries to use the wrong difficulty. 140B0C identifies
very easy by testing raw zero. Now the ordinary menu and the getters agree;
v3 writes the retail codes and restores v1/2 according to the old menu
choice. Old raw 2 does not encode whether demo-reset was called and is
interpreted as the former menu's Hard. Ordinary saves, difficulty checks
and hints tests pass. Existing files were not manually rewritten.

At frame 21200, both release runs are at exactly the same pose/time,
331.792 s. The rendered hint is visible and the **only** changed pixels lie
within [391,564,890,600) at 1280×720. See p84-real-card/state.png,
p84-public-acceptance.json and tools/verify_nd_museum_cover_stealth_hint.py.
140 unit tests plus a separate installed-original HUD test passed. In an
additional same-route 1-frame Square press (p85-existing-square-control)
Drake still remains on the planter, without the original paired-from-cover
action. This is the next playability fault, independent from the successful
card. The verified open-ground rear handler cannot stand in for it.

### P85 — Second courtyard guard: verified selector boundary, not yet a defeat

Ordinary Continue at `museum-storage-room` → courtyard → eastern side of the
low planter. At input frame 21168 Drake is in `edge-cover-left` at
(-98.00,6.00,51.12); hostile `npc-courtyard-3` is at (-99.01,6.01,50.08),
100 HP. This first negative control recorded E, i.e. R1, **not** Square. It did not leave Cover or end the registered tutorial; it is not evidence of a failed Square. Square is keyboard Z (physical 0x200).
This is not the standing first guard or the button which dismisses his popup.
Controls and diagnostic trace: `p85-existing-square-control`,
`p85-cover-square-target-actual`. The similarly named `…-state-sampling`
directory used the wrong checkpoint and must *not* be used for this result.

The original fresh action path 55A268/57F9D8 reads the actor's live Cover class,
then D764D8+48 = 5DC7A8 tries category 3 before the fallback paths. Both role
gates of all eight registered pairs pass using the original player/target rigs
and the museum/soldier/security animation banks. Both deliberately mismatched
rig controls fail for each row. 55519C and the genuine constructed current
feature (manager+440, action+20) return EdgeLeft=3 and CornerLeft=0; 60807C
requires 0/1, excluding the first four entries at EdgeLeft. 603A30 handles
the other four. 552D28's +F8 return for the last two is not an unconditional
flag: the valid result must refer to the *current* side. Runnable:
`tools/audit_nd_cover_pair_rows.py` with original ELF and three PAKs.
Receipts `p85-cover-group-witness.json` and `p85-cover-ap.json`. At original
time zero, 2EDB20 returns distinct transforms for the four legitimate
0xEB87513F target markers, no marker for the absent control key. 5FFE08
checks 0.75 m from the transformed marker (first two low-wall rows). These
facts are not evidence any particular row must fire at this location. Remaining:
original animated root (manager +70), height and valid collision query, exact
target heading, original fallbacks/selection/marker effects; do not pull the
guard through the wall or claim the old generic Square combo fixes this.

### P85 — Hardware frame times, separate from campaign acceptance

M4 Max, 1280×720, Metal, pinned P84 production executable, Shambhala vista
direct task and identical D/S input. Two offscreen runs, ticks 239–293 after
warm-up, 55 samples each. CPU tick+submit median 10.956/11.853 ms, p95
12.255/12.722, p99 13.093/14.556; GPU median 6.314/6.490 ms. Same output PNG
hash between those two runs. Offscreen intervals do not measure displayed FPS,
and asynchronous GPU times are not added to host times. First render at
the profiling window's first tick 180 took 978/962 ms. A separate continuous
render run 0–293 measured that same tick at 12.773 ms; early loading ticks
7 and 44 were slow, 1055 and 726 ms, of which ~4/7 ms was rendering submit.
This last run has a different final PNG hash: not a visual A/B for image parity.
Full data under `p85-offscreen-fps.json` and `p85-offscreen-continuous`.
The present-day normal-window attempt had no active display and no valid
present intervals. Do not present the older 12/10 real-window 65.22 FPS
measurement as today's. No change to system display/power settings.

### P86: the retail cover prompt deliberately blocks movement, not Square

Correction to P85: E is R1, not Square. Using the genuine storeroom Continue
and exactly the same inputs except for one press at 21168, E vs **Z**, the
P84 player reached the same hint region at 329.200 s, at the same positions:
Drake (-98.00,6.00,51.12), npc-courtyard-3 (-99.01,6.01,50.08), HP 100.
The actual Square press also left the guard at 100 through 21672 with Drake
still at the low wall. The earlier mislabeled E case is a negative control
only. See `verify_nd_museum_cover_input.py` and `p85-real-square-control.json`.

The native script sends `player-disable-controls-explicit(0x41b7)` at
0x6603C2D4+3 immediately before the hint's request. CrySirror previously
turned off the **entire pad** for non-whitelisted bits. Executing BCAS20097
5B6750..5B693C for all sixteen singleton masks and two combined masks yields
separate +14/+15 axis flags and +16 digital AND word; game-loop 93448
applies ACD98/ACDA8 and ACD30. For 0x41b7 the word is 0xffeff04f:
native Square (0x40) survives, the left stick is cleared, the right stick
survives. `tools/replay_nd_explicit_player_controls.py` reproduces this
offline from the owner's disc; this is not an in-game PS3 recording.
UC2 now translates the two axis flags and each of its physical buttons
separately; no engine-level controller/default mapping change. This proves
an input bug, not that a successful contact or correct pair has been achieved.

**P86 normal-input result.** Identical P86 Continue runs reached the same
exact region/pose and differed only at 21168 (Z versus E). R1-negative:
guard 100 through 21672. Square: guard 100 at 21168, 66.67 by 21192 and
through 21672. Two pre-existing script warnings are the same, no unbound
native. Interaction reached the generic punch that moved the target onto
Drake's previous root, not the retail contextual pair; the lower balcony is
**not cleared**. All 141 non-ignored library tests pass (4 ignored). See
`p86-verified-effective-square.json`. Retail 580100 passes r9=1 to the
Cover slot-48 dispatcher, allowing fallback. In a *controlled* unmounted
single-target guest with static animation reference frames, the true
5DC7A8 calls groups 3→1→4→0. 5D5B2C checks the actor's support/rail-vehicle
type 0xdc984a89, **not** the equipped pistol; the no-rail selector flag 0/1
gives categories 1/10. No full PS3 recording, live F8 collision nor exact
reference frame at the button press was supplied; do not use that sequence
to invent a successful takedown animation.

**Cross-chapter acceptance addition: corner rotating phurba loading indicator.**
Keep separate from the narrative Chapter 1 dagger, a cinematic, a black
backdrop during ordinary pending asset loads and the kiosk's static
`boot1/cont.{eng,ger}.dds`. The existing host loading backdrop select
only establishes Clear/Black/kiosk image; this does not establish the
corner indicator, or that a fast SSD suppressed it. No identical original
PS3 frame/trigger at the Chapter 1 → playable Chapter 2 handoff has been
captured. Next: identify the retail UI emitter/animator, real wait reason
and show/hide conditions; validate where the original actually waits.
Do not add a spinner to every gameplay/task/camera transition.

P87 retail UI evidence: startup 0x25ca4 opens `boot1/coin.dds`; the
4096×128 DXT1 image is 32 rotating golden phurba frames, not a coin.
Original startup loop 0x27c80 and a separate in-game UI method 0xc6170
both reference the same texture object 0xe1c708. The latter is armed by
0xc62e8: an isolated original guest using a 300-Hz injected clock sets
10 s → 15 s visibility start; disarm at 11 s prevents that appearance;
disarm at 16 s closes at 17 s. Known callbacks include the net/cinema and
net/flow state machines. These timer measurements are not proof that this
delay applies to the separate boot loop or to every single-player loading
checkpoint. Receipts: p87-original-dagger-timer.json and four
nonconsecutive source atlas tiles p87-boot-coin-atlas.jpg (not host UI).

P87 paired-contact diagnostic: one optional `ND_TRACE_COVER_PAIR` sample
before generic melee rewrites actor positions records t=331.296s, EdgeLeft
1144, Drake x/z -98.00246/51.11665, NPC -99.01428/50.08027, yaw 1.495148,
unaware, ungrappled, bound, no current directed track, HP 100. Feeding the
actual two host locators to the ELF in the limited single-target fixture
still found no pair. On the real static courtyard geometry the original
East-EdgeLeft lateral selector permits movement at Z 51.373 but holds at
51.281 and 51.11665, matching the host; the limiting wall cast after the
floor test has no hit. Do not bypass that physical stop to force a match.
The original resting EdgeLeft's active-start 0x563668 (its +4) queues the
current base-layer placement; the adjacent but *different* EdgeEnterLeft
entry uses 0x56d288. Evidence p87-square-precontact.json,
p87-exact-host-query.json and p87-east-clearance.json.

### P88 — museum courtyard: distinguish incoming cover edges

2013 PS3 footage Q095iMbRsK8 at 8:00–8:11 shows the player circling the
western end of the long planter on two successive cover turns before the
second guard. This does not prove it is the sole way through. The P87 run
only reached the opposite end and never entered the second guard move
region. A genuine Continue from the locked storage checkpoint, using physical
inputs alone, reached cover edges 1143 → 1142 → 1141. The second turn entered
`rgn-move-npc-1` at t=319.072, then the authored script at 0x43f08 moved
`npc-courtyard-3` to `pos-move-to-2` (walk/stop). The hint appeared at
326.592. Before the physical Square input at 333.168 Drake was still attached
to back edge 1141 at (−98.5644,6.0000,50.7514), heading 0, and the guard was
at (−97.4083,6.0081,51.5954), heading .8145, health 100. Our current player
starts the generic clip rather than the retail paired action; **not passed**.
Replaying the original target query with that measured pair, real clip
rows, isolated target and a controlled visibility ray, even the side-cache
positive control has local z=.8441, outside the original upper z=.7000
for two rows. No matching threshold or health value was changed. The
fixture does not prove the original live actors' placement or collision
state. Resume from `p88-west-to-back-planter`, with the
`p57-storage-genuine-continue` save, and `p88-reference-precontact.json`.
`p88-west-reference-route` used a wrong source save and is **excluded**.

### P89 — startup phurba, not a chapter-boundary overlay

`tools/replay_nd_boot_dagger.py` runs the original startup producer from
0x27d34 to the exact second quad submission at 0x27e54, with supplied
millisecond timebase / nominal 720p aspect; earlier frame clear/draw is
stubbed and the RSX draw itself is intercepted. The seven samples in
`p89-original-startup-samples.json` confirm (1030,520,128,128),
floor(32×fraction(seconds)), horizontal atlas origin frame/32, width
1/32, height 1, fade in .5/s, and fade out .5/s from completion.
0x7301a0 programs equal R/G/B and a separate constant alpha; the host
uses RGB tint on the actual disc DDS against black, not an alpha animation.
Original E1C97E is set after texture initialization; E1C97F is signaled
when startup initialization completes. The adapter presents startup only
on normal boot and signals ready after its resident animation, menu and
font loading. Viewer and explicit task tools skip front-end startup; no
story task, movie, or single-player streaming transition sets the distinct
in-game five-second timer without evidence. Further command-stream and
visual results below as they are verified.

P89 release acceptance: ordinary cold boot, Apple M4 Max/Metal, 1280×720
offscreen capture (not an OS window). At frames 8/12/20/28/38/50/72/117,
correlation against each of the 32 original DDS frames independently
selected 4/6/10/14/19/25/4/27 respectively, exactly the clock-selected
IDs. Crop was [1030,520..1158,648), with no nonblack pixels outside
the tile. By frame 135 the tile was gone; the original `ndi` task and
movie were active, no script errors at the final sample (155 ticks).
Current binaries and captures: `p89-dagger-player`, `p89-startup-real`.
The new unit test passed. No Chapter 1/2 in-game loading-spinner trigger
is inferred from this. A separate material named `general/hud/spinner/default`
is looked up by menu init 0x428558; it is *not* the boot texture object.

### P90 — the second guard: animation stop request is not a final pose

On the P89 release, ordinary Continue, double western corner, back edge
1141, the second guard's location was the same whether Square was pressed
standing or on the **first tick after the hint while still scooting**.
The second route is `p90-moving-square` (Square at 326.592 s). The original
pair selector, supplied with those measured transforms and the real asset
banks but controlled contact inputs, still rejected the two applicable
box rows: local Z .84408 > .700. Don't enlarge the box.

There is an independently testable upstream omission. The original script
`npc-move-to-spawner` (226530 → 29A170 → 1A6000) says walk to the untagged
`pos-move-to-2`, goal 0. In the guard's original final adjusting state
2C89E0, the SecurityGuard controller's vslot 54 (219BE0) returns .25.
The state compares projected remaining travel to the supplied radius,
extra radius, the controller allowance, and .03; its outer moving-state
gate at 2CAD00 admits only the final leg near max(.5, allowance)+radius.
`tools/replay_nd_guard_nav_stop.py` executes the original branch and
actual guard vtable handler 219AD4: .281 m retains walk, .279 m clears
the requested movement, sets the stop byte and requests state 7,
**Playing Stop Animation**. Seven signed-projection/radius controls.
This is *not* evidence that the final root sits exactly .28 m short.
Afterwards 21C3C0/21A380 selects event 41C84248 (`idle`).
2DF508 resolves named transition groups (flag 400) recursively.
For `s_ambient-walk`, the actual group 4CEA0FAB contributes the idle
row, targeting `s_ambient-idle`, unconditional phase predicate and a
.8 s blend. The direct host force used a nominal .25 and passed the
post-change state as the start, preventing the animator from crossfading.

The host now presents this confirmed stop request for a scripted guard
walking to a spawner on its final leg and reads the authored unconditional
walk-to-idle row. It does not force a new final coordinate, declare the
script order complete early, or alter paired input eligibility.
Installed `anim-npc.bin` verified the four ambient/aware × holstered/drawn
pairs and excluded the reverse transition. Headless simulation-only and
geometry-complete original runs remain distinct.

**P90 release / P91 paired selection cross-check.** On the pinned release,
the genuine Continue route (20,900 ticks, `p90-physical-guard-stop/run.log`)
delivers the second courtyard guard's authored idle request at 320.400 s,
when his observed post-step position is (−97.56543,6.00815,51.44722);
the destination is (−97.38798,6.00815,51.61464). The walk-to-idle fade
is .8 s. At 326.592 s Square still chooses the wrong generic action.
The package tests report 143 passed, 119 ignored; this is not a successful
manual takedown. Correction to the P90 isolated selector setup: initialize
the original faction matrix (86020, 85A58(SecurityGuard,player)=2) and
distinguish a returned target handle from a selected pair. With the live
late transforms the native category-3 result is target-only, not a missing
target. In a *counterfactual* mixing the earlier guard pose with the
later player pose and a supplied side-valid flag of 2, it returns the
full pair F4D390 plus the same target. That positive control does not
establish either the original final guard placement or the real side flag.
See `p91-{move,stop-onset}-{positive,query}.json`.

P91 now exercises both the actual async cover probe producer 55BC40 and
its result consumer on edge 1141, using the measured t=326.592 player
placement, the original active edge direction, ordinary EdgeMoveRight
and the actual courtyard collider. Ray 0 goes down .75 m, hitting planter
top triangle 7943 at fraction .999989. Ray 1, a .15 m sphere, travels 1.3 m
toward the wall with X=−97.8141 and passes its end without hitting.
Importantly the native comparison is against **zero**, and the no-hit
sentinel is **−1**. The second result is a clearance test, not a requirement
to hit a wall. Feeding results through the actual native getters/branches
yields flags 1/1, current side 2 eligible; wrong cached side or a nearby
ordinary blocking triangle control both reject. Receipt: p91-side-actual.json;
reproduce with tools/replay_nd_museum_low_cover.py and --side back
--pair-query-frame p90-moving-contact.json. Asynchronous scheduling and
dynamic PS3 actor placement are not asserted.

With that side, initialized factions, original animations and the two
category-1 ground-clearance casts on the same static scene (first clear;
second hits floor triangle 16745 at .367935), the full retail selector on
the **measured** actor poses reports a target but no row in category 3,
then a target and row F4E940 in category 1. This is the backhand paired
entry, not a generic haymaker. Candidate timestamps here are initially
reset; the actual campaign's past rows can affect equal-priority choices.
The primary dynamic target capsule still has a supplied single hit, not
a captured retail broadphase. This is a branch witness, not a successful
over-the-planter move or a live PS3 recording. Receipt: p91-move-full-casts.json.

**P91 moving Square accepted, scoped to the registered alternative.**
On the same earned storage Continue and identical keys, the old generic
haymaker at 326.592 is now the two bound Sleeper entry clips. Both roles
start their own main at 326.896. The receiver crosses the 150/30-second
marker after 5.008 s, applying its actual death and notifying four original
listeners. Lower Balcony was already selected at 271.056 and is not a
newly earned task after this guard. The original selector with first guard's
previous Backhand timestamp now makes an independent selection of F4E790
(Sleeper) after no category-3 row, rather than F4E940 (Backhand) with
all histories reset. Both boxed and AP-sphere cover rows have to be
conservatively ruled out on this ordinary, straight moving edge before the
physical button can fall through. No placement is changed to manufacture
the positive over-wall move; it is not verified. 143 ordinary library
tests and the separate disc AP-marker test passed. Reproduce using
tools/verify_nd_museum_cover_pair.py, p90-moving-square, p91-physical-square,
and p91-move-campaign-history.json.

**P92 initial failure: distinguish a disconnected start from an invalid
destination.** At 331.920 Flynn (C85D3D2F) cannot walk from upper
[-107.400,9.477,60.958] to pos-flynn-at-c1-gate-2 [-92.617,7.010,37.203].
Both endpoints on the active scene have polygons, (3,12) and (2,4). His
earlier original SS state 70EA2AAE plays courtyard-1-vault-1 against
ap-hop-down-1 (2.70 s; 28 authored align samples, net Y -3.6434m).
State 00B03DF4 then passes a locator to **pos-flynn-cover-14** in
wait-npc-use-closest-cover, before the NPC-Courtyard-3 death boolean.
In 22B278 the required second argument is a bound frame, not a character
ID or threat. The waiting 29A538 and nonwaiting 299C14 both call 299B24;
it copies 80 original bytes into skill+48, selecting mode 5 with no
explicit third argument and mode 2/contact when one is provided. State 4
consumer 29B538 evaluates that bound frame with 29B6C before querying
and ranking cover objects. The old waiting implementation incorrectly
resolved the frame address as a character ID and searched about Flynn's
*current* feet, ignoring the authored location. The original request
writer has now been executed with two distinct frames and an explicit
contact control in tools/replay_nd_npc_cover_request.py. This is not
proof of complete PS3 cover ranking. Both prior CB820B4D prep warnings
predate that guard's spawn, not his later takedown.

**P92 real courtyard continuation and P93 scope.** P92's corrected bound-frame
request reaches the lower level using the actual Flynn vault animation and
runs a connected corridor to corner 663 (lower floor y=6). This exposes a
different bug: now Flynn is also close enough to make the host's conservative
two-actor swept-root selector return no rear pair; the same physical Square
takes the generic front branch instead. The second takedown and subsequent
gate cannot be counted as a pass on this build. The upper-floor approach's two
disconnected corridors remain unsolved.

On the same P92 museum Continue at t=326.592, Drake stands at
(-98.6141,6,50.7514) on edge 1141; the guard at (-97.4083,6.0081,51.5954)
with zero alert, and Flynn at corner 663. An isolated run of the intact retail
two-actor selector 5DC7A8 with these positions, two real factions, court
geometry, and prior Backhand history gives different decisions under the
**controlled**, not measured, result of the primary dynamic bodies query:
guard contact or miss → category 1 Sleeper F4E790; allied contact → category
4 covered stealth failure F4C010 (not a generic front haymaker). This is not
evidence that the live original hits one or the other body. Do not discard
all allies or always prefer the closest enemy.

Independent bug: Flynn's visible actual spawner is
`continue-flynn-courtyard-1-start-1` (6DC8A0B3); its type is CB383C80
(Flynn), and no positive 7E8C1423 radius override is present. Retail class
initializer 1F562C writes character alias C85D3D2F and calls the common
1CF7A8 without overriding radius. 1A59C4 zero-initializes actor+5924;
1B7854 fills zero with .375; 2AE090 maps the requested .375 through the
actual grid (.25) to .53027624. The feature corner encodes an additional
local .10 m positioning offset. Retail ranking 29B538 calls 192614 with
zero, whereas 2CBAB0 passes nav+124 for the actual destination. Distinct
values are proved with the owner's executable by
`tools/replay_nd_npc_cover_destination.py EBOOT.elf`: for lower-floor
feature 663 (over-only), raw Z 52.77899 → ranking Z 52.87899 → path
goal Z 53.409267. Three rotated/sided controls and six clearance classes
are included. This concerns the NPC path goal, not player collision or a
general patch to a physics radius. The new signed stand-off is enabled for
known NPC class radii or an explicit authored per-spawner override; other
class initialization paths are not claimed. Rerun of the full corridor and
actual physical Square on the new binary is an independent acceptance gate.

### P137 · Chapter 17, first free rope (checkpoint test, not chapter acceptance)

* The original `anim-player.bin` entry at +15E90 (`free-rope-grab`)
  automatically enters the +15FF8 state (`jump^free-rope-swing`, SID
  AB575AB9) via transition +B55FC. The seven attached forms retain
  +0x0C=0x44. The separate departure pair (+16088, +16118) instead has
  values 4 and 0. The local animation machine already performed the auto
  transition, but the mode table did not include its destination, and
  `adapter.rs` consequently took the existing rope out of the player.
  Reclassify the authored forms, not arbitrary states named "jump".
* PPU 0x617BD4 calls 0x613FC4; 0x617E2C–0x6180D8 and the +0x38
  `from-ups` (+49A44 in the animation module) update the five moving
  forms through info+592. +B5978 requests the front-to-mid quarter via
  0x41376CD9. The planar reduction of the phase helper matched ten
  nondegenerate calls to the installed PPU code within 0.0002. This does
  **not** establish the original 3D integrator, rope length or release
  velocity. Other users of `from-ups` were not unconditionally enabled.
* Reproduce from `ice-cave-0-first-swing`, empty temporary data directory,
  16 ms ticks, 1040 frames, with no task advance, debug input or pose writes.
  T650 left stick (0.159,0.987); T665 neutralize stick and hold W; tap Cross
  at T725 and T855 for one tick each; release W at T1000. Playback on P135
  incorrectly starts a **ground** jump at T855 even though the character
  is in midair. A landing alone would be a false positive. On the P137
  pinned release `932114c4`, T781 grab, T805 attached swing, T855 actual
  rope release, T873 release-mid, T911 landing at (22.65,10.14,-89.07),
  T967 ordinary run. Without the second tap the character is still attached
  at T989, not standing on the far bank. Separate checkpoint
  `ice-cave-0-pendulum-swing` grabs a **wall** rope and is not this test.
* Original `ice-cave-0-ingame10.pak` regionshape-3610 +14098 notifies
  Tenzin's controller with 2A1E8BD5. In `ss-ice-cave.bin` +19AD4–+19B34
  he moves to climb-down-ap-1, plays his own descent and waits for
  0C4141C1 from rgn-rescuer-squeeze-1 (+14A88). His 13.50 s descent
  starting at T965 is not the player's. The player faces a chain of
  ladder-flagged holds #1270/1271 at the top down to #1266.
* Evidence directory relative to the local validation workspace:
  `ultra-1210/opening-manual-1212/shambhala-follow-repro/collapse-controlled/p95-float/p96/p137`.
  Keep `initial-forward`, `initial-held`, `p135-forward` and
  `phase-replay.log` distinct. Crate tests: 168 default tests, 28 selected
  installed-data regression tests and the installed rope state/clip test
  passed. This check establishes only the free-rope handoff in this
  checkpoint, not the chapter start, whole companion path, or later events.

### P138 · Chapter 17, ladder and the rescuer's first approach

* Continue from the P137 free-swing input above, not a new checkpoint.
  At 16 ms/tick the player releases W at T1000. Set the left stick at
  T1037 (−.621,−.784), T1128 (−.62,−.785), T1209 (.09,−.89),
  T1215 (0,0); one-tick Circle taps at 1231, 1260. T1260 enters
  run-ledge-drop. T1330 A+W, replace at T1530 with stick (−.62,−.785),
  T1590 neutral stick + S, release T2390. Fifteen alternating player
  climb-down-lh/rh actions reach ledge-grab T2379. Circle T2410–2411
  releases it. At T2450 enter rgn-rescuer-squeeze-1; T2471 lands and
  T2520 stands at [21.04,−4.04,−86.20], HP 100. This is from
  ice-cave-0-first-swing and not a full chapter start. The need to change
  left-stick direction during the camera transition still needs a matched
  retail movement-frame comparison.
* ss-ice-cave.bin +19B04–+19B34 sends the rescuer to pos-rescuer-wait-1.
  After 0C4141C1, +19C04 waits for the walk to squeeze-ap-ref-1 **before**
  +19C14 releases rgn-awkward-trap-1 and +19CA4 starts the located clip.
  At 39.216 s the actor at [21.8421,−4.2385,−90.5106] and goal at
  [9.683,−8.526,−89.991] are on distinct mesh islands (1,6) and (5,4).
  No plain path exists. Two directed placements in ice-cave-0-ingame10.pak
  (1049 and 5027) each connect the islands with independently reachable
  approaches and exits. Both reference ai.bin 4B1B85A6 at property CEC340DB
  (local entry [.06,0,−.35], exit [−.015,−1,1.25]); the matching
  run-drop-down-1m ANIM exists in anim-rescuer-lite.pak.
* order_move already knows how to suspend and resume the caller across a
  located action. scripted_nav_crossing filtered out every clip except
  vault-1m-1m, wrongly reporting an off-mesh target and allowing the
  squeeze clip to start that same tick. Admit the audited drop family,
  preserving directed paths, reservation, disable and measured exit checks.
  The installed test isolates each placement by reserving the other one,
  rejects reverse and disabled paths, and checks the actor clip.
  Availability of the real links does not prove which of them the retail
  planner would select.
* Evidence: `ladder-bottom/track.json`, `squeeze-reference` (P137 35fa0c5e)
  and `squeeze-after` (P138) under the p137 directory above. The longer input adds T2580 stick
  (.835,.55), T2622 (.44,.895), T2655 neutral stick + W, T2705 release.
  Track SHA256 fc0679d1502951f66a09f7a14467d477b4decef9b6b252c0303ea09c5e403972.
  Runtime ND_TRACE_SCRIPTED_PATH=1 labels both traversals "scripted-vault";
  the clip ID, not this historic print label, differentiates the motion.
  Headless/no-audio P138 2ec54153 walks to 5027 (2CE04E1A) at 39.968 s,
  plays the 0.70 s drop and lands at [18.1054,−5.2942,−92.4355] at
  40.688 s. Exit island checked, walk resumed, first squeeze at 44.000 s,
  next island and walk at 52.000 s. The off-mesh error fell from 1 to 0;
  all 3649 reported player boundary rows matched exactly across 3650 ticks
  (not a claim of matching the retail simulation or images).
  Installed movement, vault, rope, vista and Shambhala regressions
  passed (31 installed tests and 168 default tests).
* Still separate: clear-path-2's inside callback +1C348 refreshes
  player-use-large-npc-edge-collision (1083 calls in the ladder replay).
  PPU 672B40 writes F50537; 594810/5948D8 changes the local probe's Y
  start from −.3 to +.5 m, not the ladder's grip height. Two probes feed
  5942B8 and byte +816 via 5956C0, read on the conditional feature path at
  59EBBC. No exact NPC collision/filter analogue demonstrated here; leave
  the missing native visible. This is not evidence it caused the missing
  scripted walk or that a normal player would press the same direction.

### P138 continuation · two squeezes, not a chapter pass

* Same private binary (2ec54153), first-swing checkpoint, normal controls,
  16 ms fixed tick and temporary saves. Evidence: p137/squeeze-next/track.json
  (SHA256 7b235193c9bfa34a4778c8374ffffb1c0d596478c4e57382b78d9def3c9f3ae9),
  4280 ticks. Retains the ladder and approach above and continues on foot.
  ss-global.bin +14034–+140A4 waits for E353B9C3, then requires the
  inside event, stick toward the far spawner and an allowed locomotion state.
  ss-ice-cave.bin +19CE4–+19D04 and +19D94–+19DB4 send the two enables
  after the rescuer signals, with their own 2 s and 2.5 s waits.
* Verified rescuer/player starts 44.000/48.128 and 53.728/58.656 s.
  Both player clips released the camera and handed off the matching root
  to the controller (56.128 and 65.664 s). The second exit triggered
  regionshape-3702 at 62.960 s, the rescuer's walk to stairs-ap-1 and
  rescuer-traversal-pre-camp at 67.008 s. No script errors. From T650 to
  the second release T4104, 55.264 s of continuous simulated play; this
  does not measure real-time performance, pose contact or rendered output.
* Outstanding: water-reflection-5 (+1EF28 in ice-cave-0-ingame10.pak)
  starts 57.440 s. Its use-visible-water-unit-for-reflection(1) was missing
  for 690 calls; the replay still reports fixed Unit(271) with 270 and 271
  resident. PPU 13ED38 → 84F850 enables mode 2, not mode 3 (84F86C).
  853E90 filters eligible visible units, then ranks them with a preferred
  view test and a nearest fallback. No claim that another plane must win
  this specific frame. A forced unit or unconditional first plane would
  not implement this contract. The separate edge-collision native above
  is still missing.

### Queued recheck · opening train, not the chapter 15 return

Use actual New Game through train-wreck-first. The earlier corrected wrist
anchor (opening-input ledger, tick 13866) and the remaining finger defaults
at T13834 and T13866 are distinct evidence. Audit original motion and layer
selection, root and anchor ownership on the moving carriage, hands, feet,
body and transition timing before isolating why the overall climb looks
awkward. This is not a diagnosis or a result for that new observation.

### P139 · first-swing continuation through camp, and the top lip

* Original ice-cave-0-ingame10.pak region-no-ledge-grab-1 inside event
  +1B0C8 invokes 7EE5039E. The registration at DBEBCC points to OPD
  DF9ED8 → 671FBC and DBEBD8 to B4FED8, player-disable-ledge-grab.
  DBE370 → F504F0, owner 4D95EDB1, priority 100, true, no extra time.
  15F480 records now+9+extra in 300 Hz ticks; 15ECB0 expires on < now.
  62C33C → DBBDE0 → F503FC (setting +F4 byte, 62C358) rejects the
  standing Evade query before 62B490. This is the drop from above
  (62BBF8), not the airborne catch or general jump enable.
* This native was unbound. It now refreshes a dedicated game-clock
  deadline on the Stage, tested by the actual standing-ledge dispatcher.
  The installed museum #499 test exercises a known-eligible outward lip:
  issue at 300, refresh at 305, suppressed through 314 and legal again
  at 315. The matched camp input does not press Circle in the volume:
  replay checks for accidental side effects, not a console/video A/B.
  168 ordinary and 32 installed tests passed.
* From the first-swing checkpoint, p137/camp-enter and p137/camp-repaired
  use private builds 2ec54153 and cf77033f with identical ordinary input
  234d4b95e46a0d674c98f6b76237fadaed154fb67fe79b52027566822294927c.
  Continue the two squeezes above: W T4140, Cross T4268/4390/4454,
  release T4548, stick (.092,.996) T4670, W T4690, release T4950.
  Enter the no-drop volume T4506, regionshape-3659 selects camp T4522
  (72.352 s). rgn-walk-mode-2's separate jump restriction follows.
  T4815 enters rgn-tent-movie-1, 77.360 s begins 22.60 s in-engine
  animation. See ss-ice-cave.bin +19244–+192E4: allowed locomotion,
  spawn, two one-frame waits, rope ready, camera and four actor commands;
  +192F4–+19324 follow camera, +19444–+19464 release/flag/task switch.
  At 99.984 s ice-cave-0-second-swing starts; at 100 s the rescuer and
  rope receive their 8.90 s throws. This does not reach the end of the
  throw, verify live sound/presentation or accept this chapter.
* Both logs contain 6,659 byte-identical nd-boundary rows (SHA-256
  9ba8a7f8c3dc477b6f955c34dc80f905bdd74c20f3dd9903c2c5f80d90869b0e).
  The repaired run reports 251 named calls, no unbound failures.
  The baseline capped its repeated errors at 32, not a call count.
* Outstanding actor ownership, unchanged at three points: T51 (0.816 s)
  ice-cave-1-ingame10.pak wolf-4 fd138a03/wolf-spot-3-a, T4835
  ice-cave-0a-ingame10.pak camp-wolf-1 2d2c7272/ice-find-campsite-wolf,
  T6250 ice-cave-1-ingame10.pak tmp-ice-expeditionist-1 35191a5b/
  ice-bridge-break-corpse. wolf-b has 8,238 skinned triangles but no
  rig, clip 9e64d37f shares F5766BB9 with wolf-a.pak. Expeditionist
  has 22,368 triangles but no rig, clip 95f736dd shares 6077142a with
  npc-normal-base. No spawn-character.bin mappings resolve the rig in
  load_actor. A matching layout alone does not establish rig ownership
  or when those levels should be active. No rig substitution.

### P140/P141 · Chapter 1 New Game, injured fixed-pipe transition

**Audit before editing.** The wrist anchor correction in the opening-input
ledger (T13866) is separate. The StiffVine owner in BCAS20097, PPU
686BA8 → 686D3C/44 → 4FED6C, requests a *goal*, 2984514E. 4FD03C and
2E7A30 → 2E398C → 2DFD08 walk the graph using the playing node's normalized
phase (+232, predicate 2DFD50). Replaying the retail selector in the isolated
PPU helper with the installed anim-player graph rejects phase 0, .005 and
.0999 and accepts .1, .1001 and 1 for the climb: the first edge is FBC9D5E6
→ DBE4EF80, not a direct substitution of the moving pose. The slide goal
likewise selects 3E0D0961 only from .1 onward in the sampled interval.
The settle and climbing-entry auto successors were unavailable at .99,
available at 1. This does not establish analog thresholds or the physical
input source for sliding. The adapter was dispatching a direct request and
omitting the gate.

2E3610 / 2E265C and 2E06E0 take the primary clip selected by the state
lambda, using CD fps × phase-per-frame for multi-key clips. 2EAD8C multiplies
the final sample index by seconds per sample. 2DCB18 uses ANIM flag bit 0
for looping. The 10 Hz entry and settle clips end at .6 and .4 s. In this
injured route the idle clock is idle-base-noarms (3.1 s), the entry to
climbing is hurt-wall-pipe-idle^climb (.5 s), then hurt-wall-pipe-climb
(1.8 s). The host had used N/fps and requested looping even for one-shots,
while its AP sampler clamped. In the installed skeleton test, comparing
just the outgoing settle at .416 s to its .4 s endpoint, the wrapped wrists
differ by 30.009/32.928 cm, the clamped wrists by zero. These are **not**
measured wrist-to-rail improvements on the final blended hero.

P140 gates the idle goals, uses authored phase periods on the audited
pipe sequence, and carries the loop flag through both the sensor and
presented layers. P141 also accounts for the +240 time remainder on auto
changes (2E2BB4/2E4318). 2E7FC8 evaluates explicit requests before weight
updates, automatic successors afterwards. 2E6C58 and 2E67C0 select the
fade type and duration; the .0/.4/.1/.0 s boundaries must not all take a
minimum .05 s. Replaying retail 2E291C → 2EBCE0 with dt passed through
lfs returned .0112191 and .5766402 at .016 and .16 s on the .4 s type-4
fade, .0686080 after .016 s on the .1 s type-2 fade, and 1 on a zero fade.
Isolated PPU observations, not live PS3 captures. Both builds: 168 ordinary
library tests and 6 + 28 selected installed-data tests passed. See
installed_wall_rope_and_hurt_jump_play_native_clips and
installed_injured_pipe_uses_presented_contact_plane, including both left
and right entries.

**Matched play.** Main 4e861bdb plus working-tree changes. All three use
the repository's train-wreck-first-newgame-to-museum.json (SHA-256
5b3d51f2929d536f154067468ea385effdd7c90f215863c37a846b4282a48e00),
16 ms ticks, fresh separate profiles, --headless --no-audio, no start task.
Times are train-route seconds, from New Game, not the later return train.

| Release | Grab | Settle | Idle | Start up | Moving | Idle samples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| P139 | 220.304 | 220.992 | 221.504 | 221.520 | 222.112 | 1 |
| P140 | 220.304 | 220.896 | 221.296 | 221.632 | 222.128 | 21 |
| P141 | 220.304 | 220.896 | 221.296 | 221.616 | 222.112 | 20 |

SHA-256, respectively:
`cf77033fc5222be701816b6a3fb1f6e5f3a2fd1f87ce91dd1df81030d86f7ede`,
`0fcfff21f8e34e2e76a5bf4ccb3f8fb814904997c38e8db52c3d1992edbb58af`,
`0b51629894eaac091608afdfcbada3d8569a37bc47addfa30e8f70744b86290f`.
P139 and P140 ended T13932. At that common tick the wrists were
20.68/6.96 and 22.40/7.22 cm from the pipe axis, respectively. This was
not the same pose phase. It does not prove better grip. P141's last idle
sample reached .100645; the earlier .095484 sample was still gated.
P141 continued to T15203; break-1 226.432, handoff 227.776, break-2
228.992, handoff 237.728, swing jump 240.016, fall-grab 240.784, stable
ledge-grab at 242.880 on body 1292 #220. No reported script error.

**Remaining audit.** Rechecked CD masks on bank 27E57F43 using 93245C:
the two grabs/settle and hurt climbing entry have wrist channels but no
finger bits (29–60). Injured idle and climb have 30 and 32 respectively.
No unknown commands in the nine checked clips. This confirms the earlier
negative control, not the absence of an external hand controller.
A controlled PPU probe on the three relevant nodes, using 2E2A5C,
2E5010, 2E61C0 and original CD descriptors, retained the settle for
five ticks as climbing began. First tick combined the two idle leaves
(additive 1), blended with the outgoing settle at .98048, combined the
two climb-entry leaves (additive 1), then blended at .068608. A flat
pair of weighted leaf lists is not this nested operation. The oldest
state's nominal residual is only ~1.82% then. The second handoff is
another candidate: the first frame at 237.744 still carried the prior
climb at .89 and the reported controller position moved from −15.46
to −14.80 on Y. Verify that script/hold ownership separately. No
acceptance of the complete climb, standing leg/hand solve, or chapter.

### P142 · Chapter 1 New Game, second bottom-rail break: release vs pose tail

**Original first.** BCAS20097 ss-train-wreck.bin +18128, +31F00 calls
`wait-animate(player, bottom-rail-break-2-drake, 7, locator, 9, 2, 2, 0, 4, .3)`
before +31F94 sends event DE62BAC4 / 0E80BD08. Actor 27 in
anim-train-wreck-climb.pak has 263 keys at 30 Hz (262 intervals). 2DA900
option 4 writes request+20, option 9 writes +36. 7C19B0 sets the
normalized release threshold at script-info+12 to 1 − .3/(262/30).
7C0A30 compares the live phase (7C09B8 / 2E2718), **not** the terminal key.

With those inputs, the isolated original PPU 7C19B0 → 7C0A30 → 7C35F0
still reports busy at local ticks 526 and 527 (8.416/8.432), but not
at 528 (8.448): +240 is A0000000 and the exit handler receives mode 2
and .3. This tests the actual decision routines with unrelated notification
and action side effects isolated, not a retail frame capture. 51E810
drives notification through 7BFFEC and 57E480 dispatches the player
exit via D7F188+20 → 66F364. Mode 2 selects live wrists (66E9F0 →
50C4A8, right then left); the ledge route requests 2113723F at phase
zero. 2E7B88 mask 2 clears pending requests, not playing layers.
2E7C38 installs type 1 fades. The original 2E291C probe gave incoming
.053333 at tick 1, .960000 at tick 18 and 1 at tick 19. The root mix
uses *live targets*, not velocities (52AF80 → 2D6B60 → 2D6408 →
2D60F8 / 2E2728 / E5A28). Script and ledge states both have flag 4.

**Mismatch.** The interpreter waited for the final key, sampled terminal
wrists and put an unposed reach under the next control tick. A bare
state change retained the old climb tree at .89. For the audited player
primary, located, non-looping/non-additive mode 2 exit with explicit
positive blend-out and unscaled time, release now samples wrists at
the live phase, acquires the moving support once, seeds the actual
ledge tree and lets control progress under the remaining script blend.
The tail no longer overwrites the controller or grabs again at the end.

**Matched verification.** Chapter 1 true title → New Game, fresh isolated
save, 15,204 × 16 ms, headless/no audio,
`crates/crysirror-naughty-dog/tests/data/train-wreck-first-newgame-to-museum.json`
(SHA256 5b3d51f2929d536f154067468ea385effdd7c90f215863c37a846b4282a48e00).
Private release P141 0b516298 → P142 c9d27d59, uncommitted main 4e861bdb.
The first 1,243 position samples T13600–14842 match at the logged 1 mm
precision. Controller first swing-entry log 237.744 → 237.456; ledge-grab
idle replaces the pre-break pipe beneath it. Over T14840–14874, the
+65.8/−71.6 cm vertical pair at T14860/61 becomes +10.6/+9.7 cm;
max 3D step .8282 → .1115 m. First grip body 1302 edge 2, final 1292
edge 220, route guard true, no script errors or missing natives. Debug:
`player_grip_release_is_a_controller_edge_not_the_terminal_key`, four
installed train/pipe/pose tests and 17 adjacent ordinary checks passed
(the last group includes the release check, six ignored).

**Still open.** The earlier, separate mode 4 break has a .8868 m step.
Immediately after this window the switch to shimmy now jumps 1.3412 m
instead of ~.83 m; the next two switches still jump .8272 and 1.8999 m.
This is a scoped handoff result, not a fix for those transitions, fingers,
moving-body leg solve, final visuals, or the campaign.

### P143 · Chapter 1 New Game, overhead swing entry, phase and live AP

**Retail chain, not source code.** BCAS20097: 57D13C → 5A9974 →
5A96C0 (skill actor+1A00), D74AD8+30 → 5A91E0. The negative request
at 5A9394 writes .7 to animation info+132 and requests C3C28A1F
(ledge-overhead-swing-enter) via 4FD6CC → 4FCF84 → 2E7B88(mask 2)
→ 2E7C38 with two .20 s linear fades. The positive branch at 5A9260
stores its input and requests 47C4BE15 (ledge-overhead-swing) directly.
The installed anim-player.bin state +15C08, field +52, points at +494F8
with bytecode +B51C8. This is an argument load, not a native call.
Isolated original 5A91E0 and 2DF794 → 158288 on that bytecode returned
.69999999 for input −1 and .27 for .27, with allocator/queue work isolated.
This does not establish the live original event tick. The explicit entry
state identifies the negative path, not every possible bar request.

+B5214 is the automatic swing request; +B525C/280 are eased shimmy
requests and +B5110 loops without reapplying the entry phase. 2E7FC8
schedules the automatic exit at the end, not on the earlier .75 predicate;
2E2BB4 retains overrun. Installed idle^swing: 34 keys/30 Hz, 1.1 s;
swing-bars-swing: 66 keys/30 Hz, 65/30 s. Their unblended end/start AP
relative positions differ by 1.90 m. 2D6408 → 2D60F8 → 2D5C80 samples
align and apReference (B21A80) at live phase via 2E1778, weighted by
2E2728 and E5A28. The attached target is not the highest-weight key.

**Counterpart.** In crates/crysirror-naughty-dog/src, anim_state.rs
had dropped the pure callback, player.rs Controller::step / Animator::present
used the wrong entry clock and adapter.rs follow_grip switched roots
while pose layers were still fading. The audited path now uses the callback
input, entry/loop distinction and weighted live AP via player::bar_grip_target
and clip_infos. The installed_wall_rope_and_hurt_jump_play_native_clips
test covers the .08 first weight, .7 start with overrun, live target and
self-wrap without .7. All four installed checks from P142 and the controller
release test passed.

**Matched verification.** P142 c9d27d59 → P143 8f9427ae on uncommitted
main 4e861bdb, same New Game input/hash and 15,204 headless ticks as
P142. T13600–14842 positions still match to the logged 1 mm. At T14875,
T14900, T14970, single-step 3D movement changed 1.3412/.8272/1.8999 m
→ .0569/.0670/.0253 m. Max over T14874–15001 fell 1.8999 → .2019 m,
not merely a shift to a neighboring tick. Still reached 1292#220 after
1302#2, train_route_verified=true, no reported script errors or missing
natives. Jump and catch moved from 240.016/240.784 s → 240.624/241.392 s,
38 ticks later. At the end P143 is catching, not yet settled in ledge-grab.
Jump and catch still step .3046 and .4739 m. The earlier .8868 m step
at T14239 is unchanged. No retail gameplay timing or visual pass claimed.

### P144 · Chapter 1 New Game, first broken rail: returning to the pipe

**Original evidence.** BCAS20097 dc1.psarc → ss-train-wreck.bin:
+31908 disables F850AB99, +31934 enables A4BD48BA, +31960 animates
the rail and +319BC/+31A24 waits for the player's 04ADDC27
(bottom-rail-break-1-drake; locator 3EB15A63, .30 in/out, mode 4).
This is not the next break's mode 2. In isolated EBOOT.elf calls
7C19B0 → 7C0A30 → 7C35F0 (20/15 s clip) the original was still busy
at 1.024 s and released at 1.040 s. With live actor/no pending exit,
66F364 at 66F9D8 dispatches through actor+1924, D7F328+38; a
breakpoint hit 6816C0 with f1=.30. This tests the handler, not a
complete live PS3 frame.

6816C0 queries from the actor (F39E0 → 3ADE0, 1 m broad query;
67F990), active fixed-rope only. 644F0C → 2D3C88 selected 9F3FC46E
(hurt-wall-pipe-idle) with walk-hurt or run-hurt and A6257C8C
otherwise in an isolated selector test. 2EDB20 reads EB87513F at
phase zero, 1CF54 transforms it by the scripted actor, 2A71E4 →
35DB8 → 35D74 projects it onto the spline, 681A24 accepts the closest
within 2 m. 67E930 installs the hold, 67F878 → 12350 derives facing
from the first segment in world XZ, not the segment at the hands.
2E4B5C sets the target and 681BA0 requests FB88BB97 (stiff-vine-idle).
The installed A4BD48BA is linear, four points, length 8.0346 m.
Idle AP [.02127,1.40656,.43349] differs from the outgoing climb
[−.03122,1.62467,.08867].

**Counterpart.** adapter.rs ScriptAnimation::releases_traversal and
script_animations previously skipped mode 4 until the last key, leaving
play() to reuse the previous climb. Stage::cinematic_pipe now rebuilds
the hold from the current scripted actor/parent and the active spline,
then installs the incoming idle and releases the wait at the fade boundary.
Only the audited linear case is supported here; the spatial index's
ordering, curved paths and pools above eight were not reproduced.
Two release tests and five installed checks passed, including projection
at distance 3.25 m, yaw .4402 and rejection after deactivation.

**Same-input verification.** Private P143 8f9427ae → P144 efebd969
on uncommitted main 4e861bdb. Same tracked New Game input (5b3d51f2),
fresh temporary profiles. No logged position changes from T13600 to
T14219 inclusive, first difference T14220. T14239 single-step movement
.8868 m → .0010 m, maximum over T14212–14251 .8868 → .0825 m.
Mode 4 acquired A4BD48BA at 5.8700 m. New first idle starts at
227.488 s, then idle^climb 227.808 and climb 228.304. Second break
trigger is later: 228.992 → 230.928 s. The same absolute input still
gets 1302#2 but now presses jump during the script, before 239.392 s
swing-entry, and ends T15361 on 1302#2 rather than taking 1292#220.
No script errors or missing natives; the route flag is true even then.
This is NOT evidence of full onward progress or exact PS3 timing.

### P145 · Chapter 1 New Game, second rail: long bar jump

**Static chain and isolated checks.** BCAS20097, EBOOT.elf addresses
and dc1.psarc/anim-player.bin offsets, not source symbols or a PS3
playthrough. 6ECC34 → 6EC94C registers FromBarJump (B53110).
D82C68+10 → 6ED7F4 takes the 58C088 action frame and passes it
to 2E4B5C. 4FED6C requests FE18A05C, then 4FD5E8 waits on 672D6EA1.
The other skill, FromBarJumpToBar at D82CF8+10, runs 6EE100 instead.

The first transition is 7A92466E (+B517C) from +15C08 to +15D70,
.10 s cubic fade. The predicate (+DF400 → +FCB58) was checked by
running the installed graph through 2E398C in isolation. It refused
.1999, accepted .20 (and later samples). Entry phase +15D70+34 →
+496E4 → +B5460 reads arg1+76+52, unlike the previous swing's +56.
Original 5AC10C → 2E2718 reads outgoing phase. 5AC118–5AC15C →
2D2BB8 writes info+128. Isolated PPU execution of that interval and
the original callback through 2DF794 → 158288 gave .0000, .277667,
.555333 and .8330 at .20, .25, .30, .35:
clamp((phase − .2) × 6.666667, 0, 1) × .833.

2E67C0 initializes this phase before 2E4318 advances it. Installed
swing-bars-jump has two 10 Hz keys (.10 s, not .20); +B5438 changes
in place to +15DB8 (^fall, 38 keys at 30 Hz) at phase one. On this
zero-fade path 2E6C58 → 2E6588 → 2E3E48 preserves the prior blend
weight. 2D6408 → 2D60F8 consumes AP targets; E5A28 combines weighted
targets. These three installed clips have identity relative rotations.
The host used a guessed duration and snapped to the full incoming AP.

**Counterpart.** anim_state.rs Machine::bar_jump_goal and the pure-load
callback whitelist, player.rs Animator::present / bar_grip_target,
adapter.rs play / clip_infos. Two player-grip tests and five installed
checks passed, including installed_wall_rope_and_hurt_jump_play_native_clips
which verifies the gate, clock, fade across ^fall, and weighted AP over
seven ticks. This fixes accepted requests, not every launch condition:
the host's geometric timing is still not the entire 5ABE90 skill.

**Matched inputs.** P144 efebd969 and P145 5396c8c6, uncommitted
main 4e861bdb, headless New Game, temporary profiles, 15,490 ticks,
16 ms. In the tracked train-wreck-first-newgame-to-museum.json
(5b3d51f2) delay all events at frame ≥14312 by 121 ticks, once, to
follow the measured shift in rs-rail-bend-bottom-2 (228.992 → 230.928).
Use this identical track d6a3df2e on both versions. P144 then catches
the next edge at 243.328 s and gets to 1292#139 by T15488. This is
not a success of the original absolute clock.

In 1,889 matched boundary samples, first changed position T15162.
Jump-long still at 242.560 s, ^fall 242.752 → 242.640 s, catch
243.328 → 243.200 s. First-step motion T15162 .3037 → .1577 m;
maximum T15160–15173 .3037 → .3179 m (now T15167); catch peak
.7150 → .7179 m (T15210 → T15202). Both runs finish in left shimmy
on 1292#139, zero script errors and zero missing native calls reported.
Only the clock/target mechanism is evidenced. Neither smoother movement
nor accurate receiving skill nor onward progression is established.

### P146 — A receiver, not an ordinary falling grab (Ch1 first New Game)

**What was actually reversed.** BCAS20097 original PPU executable
(SHA-256 dc31f822fc68e31f1afc2b99f77b389faacbdb5c7066fa203373cb877d43c8dd),
its player graph and the supplied animation packages. Not original
source, an original-console capture, or a recovered full jump dispatcher.
From the repository root, with qemu-system-ppc64 installed:

```sh
python3 tools/replay_nd_bar_hand_landing.py "$ELF"
```

The harness hash-checks the user's executable. It runs isolated original
instructions on synthetic actor and query data, **not** a CrySirror
reimplementation of the predicates. It checks the following chain:

- 6F12D8 consults 6EEE08 before 5C23F8 can run the general fall skill.
  D82C68+38 and D82CF8+38 both lead to 6C6C30 returning false (0, 0).
  The independent 5A83D8 phase window [.04, .70] is an input predicate,
  not proof of the launch tick.
- 6EFEEC → 6ED1B8: entering at 6ED250 and stopping before scene dispatch
  shows that jump-long and ^fall at .99999 leave +242 clear; ^fall at
  1.0 arms, returns, then reaches 6ED408 → 6FF790 on the next update.
- 6F5F24 registers 12 receivers. Index 7, HandLanding, has 6F82D8,
  6F4CB0, 6F9258, 6F8ABC at virtual offsets 4/8/C/10. 6F8ABC uses
  6F3230 (vertical launch plane vs feature, 20° tolerance outside the
  segment) and tests the 93DE9543 air AP facing the candidate, not
  HANG_REACH. 6F9258 accepts .649 m and rejects .651 m. 6F82D8 checks
  eligibility and clearance via 4F6BD8 (2.70 m) and 6F8114; these traces
  are static evidence, not a PS3 collision result.
- 6F7240 → 507C00 first checks foot bracing. For the fallback,
  507860 emits eight sweeps; replacing just their collision fractions
  gives 506F9C → 6F7344: all misses → 9ED142B2 (1-hand-grab-hang);
  one hit at .5 in any single slot → A6FBBD8B (2-hand-grab).
  The graph auto-edges are +B0470 (.80) or +B0BB0 (.95) then
  +B123C (.90). The native AP binding (2E4D78 → 2E57A8) and target
  mixing (2D6408) are separate from deciding to catch.

**CrySirror.** adapter.rs play used the ordinary reach test even for
a jump that still owned its controls. Now bar_hand_landing tests the
installed action reference, hand_landing_kind resolves contact and
hand_landing_pose mixes the old and receiving frames. player.rs
Animator::bar_fall_ready, Controller::step and Animator::present carry
the resulting state through the graph (anim_state.rs phase_start).
Three player_grip_release tests and five installed checks passed, including
installed_wall_rope_and_hurt_jump_play_native_clips (braced contact
ticks 0/59/115, unbraced 0/75). Unknowns include the other receiver
classes, exact collision filtering, skill ownership at contact +.1
phase, the complete launch skill and live retail timing.

**Matched run, 05:56 JST.** P145 5396c8c6 → P146 e74fc25a,
same base main 4e861bdb, 69 crate file hashes stable per build. Same
P145 event-aligned d6a3df2e, 15,490 headless New Game ticks, 16 ms,
separate temporary saves. 1,889 position pairs T13600–15488, first
difference T15170. Instead of fall-grab-edge at 243.200 s, at 242.688 s
P146 selected 1292#220 s=.0742 (rank 1.8878, braced), 2-hand-grab →
243.632 2-hand-grab-2 → 244.528 ledge-grab → 245.344 climb-out-90-lt
→ 246.656 left shimmy. Both finish at 1292#139, no script errors or
missing natives in either. From T15168 through T15488 peak single-tick
displacement fell .7179 → .1856 m. Over all T15161–15488 it fell
.7179 → .3179 m: the earlier ^fall step at T15167 is unchanged.
This verifies one receiving transition, not wrist/finger/foot placement,
the entire climb, or the original console's timing.

### P147 — bar target space, motion evidence, onward traversal

BCAS20097, same executable as P146. `6ED7F4 → F39A8 → 2A204 →
6ED9C0` writes the actor's normalized forward projected into XZ at the
launch, not the bar's unrotated +Z. In `adapter.rs`, `SwingFlight.forward`
now records the live facing. `landing_projection` now replicates
`6F3230`'s endpoint inset on **out-of-range** projections: 10% of the
3D span capped at 0.5 m (QEMU: 10 m edge → .5 and 9.5; on a 1 mm edge
an accepted outside projection uses the first point, but interior .0005
is unchanged). There is no blanket inset of valid contacts.

To reproduce the separate T15167 displacement check with the owner's
uncompressed actor27.psarc/proto.pak and executable:
```sh
python3 tools/replay_nd_bar_hand_landing.py "$ELF" --proto "$PROTO_PAK"
```
`2D6408 → 2D60F8 → 2D5C80 → 2E1778 → 2E149C → 2EB898` (including
`2EB0F8`, channels EB87513F and 76655CC5) along with `2E291C` provide
the AP samples and cubic fade. With reconstructed in-memory headers for
the three actual clips, the isolated PPU routines report a 0.175009 m
difference from the last jump AP to the opening ^fall AP. Given **host**
launch phase .233538684 and +128 = .1862515, the PPU weights after
80/96 ms are .89600015/.99532801. Mixing those samples on the host
predicts .317666 m vs .3179 measured. This is evidence *conditional on
launch timing*, not a retail frame trace or reason to smooth the motion.

P146 e74fc25a → P147 d1d8334b, main 4e861bdb, matching d6a3df2e
New Game track at 16 ms, distinct temporary profiles, no audio. All three
grip unit and five installed checks passed. All 1,889 comparable samples
through T15488: first change 1 mm at T15174. Both catch 1292#220 at
242.688 s (s=.07417 → .07389); peak movement T15168–15488 .1856 →
.1860 m, T15167 remains .3179 m. Extended P147 to T17337; left shimmy
→ up → rs-task-climb-complete-1 and train-wreck-bench-climb at 259.536 s
→ 1292#148 s=.12. No script errors or missing natives. **Historical
route only:** a Cross during swing entry at T15045 had been queued by
the host; P148 treats that request separately. This does not validate
the bench interaction or whole-chapter parity.

### P148 · Chapter 1, separate a Cross request from actual release

BCAS20097 supplied executable SHA-256 dc31f822fc68e31f1afc2b99f77b389faacbdb5c7066fa203373cb877d43c8dd.
Reproduce with P146's command above. This runs small portions of the original
PPU program in isolation against controlled inputs. It is not an original
source tree, RSX trace or a console playthrough.

* PPU 5ABE90 → 5AC160 (D74AD8+38 → 5A8130 → 2E77B0) requires primary
  47C4BE15, not C3C28A1F / 2CEEF889. 5AA904 → 5AAAA0 → 5A83D8 →
  2E2718 checks phase and the rising Cross bit 20h at E60200+928,
  not just held +930. 5AAAD0 writes request 1 to skill+64. QEMU
  `5AC160_5AAAA0_mode_phase_hit_held_request`: 0 in enter/turn,
  at .03999/.70001 or merely holding at .38, 1 at .04/.70. The
  direction query is controlled here. This is not a launch decision.
* CrySirror `player.rs Controller::step` formerly latched the press during
  swing entry. Now `bar_release_pending` admits a fresh edge only in the
  live window. The pending request survives until the launch or state exit.
  Four grip/release tests and five installed checks passed, including
  `installed_wall_rope_and_hurt_jump_play_native_clips`.

**Replay recipes.** From repository root, use the existing 5b3d51f2
train-wreck-first-newgame-to-museum.json, Python 3 json.dumps defaults.
The first adjustment follows P145's measured 121-tick displacement of
rs-rail-bend-bottom-2. The second moves only one fresh Cross event and its
release 100 ticks, not the simulation. All saves below are disposable.

```python
import json
from pathlib import Path
t = json.loads(Path("crates/crysirror-naughty-dog/tests/data/train-wreck-first-newgame-to-museum.json").read_text())
for k in t:
    if k["frame"] >= 14312:
        k["frame"] += 121
Path("early.json").write_text(json.dumps(t))    # d6a3df2e
for k in t:
    if k["frame"] in (15045,15046):
        k["frame"] += 100
Path("live.json").write_text(json.dumps(t))     # 03779996
```

```sh
ND_TRACE_GROUND_FROM=14130 ND_VERIFY_TRAIN_ROUTE=first ND_TRACE_TRAIN_ROUTE=1 \
ND_TRACE_TASK_WINDOW=13600:17336 ND_TRACE_PRESENT_STATE=ledge-overhead-swing-jump-long \
"$BUILD" play "$GAME" --headless --no-audio --frames 17338 \
  --input-track live.json --data-dir "$(mktemp -d)"
```

**Result.** Main 4e861bdb, private P147 d1d8334b → P148
1ae017585c60a1e07658f3559a0052ccc2eadfa6e18a03ab7ae8cb6ed4c1a597.
Same early.json (P148: 15,247 ticks, task window 13600:15245).
T15019 enter → T15045 press → T15087 live: P147 incorrectly jumped
at 242.560 s; P148 stayed on 1302#2 through 243.920 s. 1,646 position
pairs, first change T15162. In a **separate input control** P148 live.json
pressed at T15145, jumped 242.560 s, took 1292#220 at 242.688 s and
entered train-wreck-bench-climb at 259.536 s, ending on 1292#148.
All 3,737 position samples in this control match the old early run at
logged 1 mm resolution. Both P148 cases have no script errors or missing
natives. This result addresses request admission only, not release timing.

### P149 · Launch timing on the ordinary from-rest branch

**Original.** BCAS20097 PPU 5AA6B8 / 5AA72C → 5A91E0 → 5A9394
(initial direction −1): theta 0, velocity −3.4, fade .5 s. 5AC0C0,
5AC1C8 → ABC6C4, 5AC1F8 and 5AC20C advance the weight, angular
velocity and angle in that order. Only the **active** swing runs this
update. With request 1, 5AC454 → 5AC788 requires positive velocity,
positive blended angle and weight > .9. In this start branch velocity
first turns positive after the blend ends. 5AC774 writes the action
frame before the separate displayed rotation at 5AC324. The following
5AC880/888 decision either uses the predictor or requires phase > .2
before the receiver query (D82EE8+38 → 6F2FF4 → 6F2A78).

**Isolated original instructions.** Use P147's command. Controlled dt,
initial state and predictor result, no claim to own a console trace:
`5AC1C8_5AC788_only_tick_angle_velocity_weight_gate` shows dt=.016,
tick 68 −.017114306 (no release) → 69 +.037300423, velocity +3.4009204
(release). First crossing at 30/60 Hz is tick 33/66. With no predictor
.19999 skips the query, .20001 reaches it. A positive predictor reaches
it at .19999. 5AC10C → 2D2BB8 maps phase .204 to +128=.022213297.
Re-evaluating the original AP and fade functions in P147 with this
phase predicts a .27444 m step in the local launch frame; **host** sum,
conditional on reaching that phase, not another timing rule.

**Host.** `player.rs BarSweep::from_rest/step` and
`Controller::step` replace the nearest-animation match for entry from
ledge-grab via swing-enter. Five release tests and five installed checks
passed. Direct and alternate entries retain a fallback. Direction
classification (5AD4B4), request 3, damping, 180/re-grip, the complete
predictive receiver set and actual PS3 frame timing remain unverified.

**Matched New Game.** Main 4e861bdb, P148 1ae01758 → private P149
60d01d1135ae59bcce993c9a3964be97af31f89f2ca507db61a3e6eb385624e8.
P148 live.json on both, 17,338 ticks, separate profiles, 3,737 comparable
samples, first position change T15158. Swing T15087; release T15160 →
T15156 (69 live steps). P149 first displayed jump phase .18221454,
including .16 from this update. The transition to ^fall shifted
242.640 → 242.592 s; the step on T15167 → T15164 was .3179 → .2748 m.
**Not an overall smoothing result:** peak over T15161–15488 increased
.3179 → .3269 m (T15161), earlier in the launch. 1292#220 braced catch
242.688 → 242.624 s (s=.07389 → .06532). Both enter train-wreck-bench-climb
259.536 s, ending on 1292#148 s=.12. No script error or missing native.
No evidence for full contact, frame pacing or downstream route acceptance.

### P150 · Chapter 1 New Game, first rail break: entry from the moving grip

**Audit before editing.** Separate from P144's return and the second
break. Original BCAS20097 dc1.psarc ss-train-wreck.bin +319BC/+31A24:
player 04ADDC27 on locator 3EB15A63, options 2=.30, 4=.30, 9=4 after
F850AB99 is deactivated and A4BD48BA enabled. The later +31F00 explicitly
sets option 2=0, 4=.30, 9=2. Both clips are in actor27.psarc
anim-train-wreck-climb.pak (SHA-256 15f30fe86d797c16…). 2DA900
maps options 2,3,4 to +12,+16,+20. 7C0FB8 leaves +16 at FLT_MAX;
7C19B0 → **player** 66FD00 → 67000C preserves the playing state.
670028 → 7BFA10 resolves omitted motion from pose and 670058 → 2E7C38
queues type 1, with pose and motion both .30 s for break 1 and both
zero for break 2.

Run the owner-only, hash-checked isolated probes with:

```sh
python3 tools/replay_nd_pipe_entry.py "$ELF" --hurt "$HURT_PAK" --rail "$CLIMB_PAK"
```

HURT_PAK and CLIMB_PAK are the owner's optional unpacked
anim-proto-hurt.pak and anim-train-wreck-climb.pak respectively.
The first probe executes original request initialization and player
queueing with controlled metadata. The second uses the flags from
anim-player.bin +A778 (44) and +BC90 (1074). Given two live synthetic
APs, 2E2A5C → 2E5010 → 2D6408 yielded incoming pose and motion weights
0/.053333/.96/1 at 0/16/288/304 ms, removing the old node on update 19.
The blend is not a fixed world-space origin or cumulative smoothing.
2E7FC8 walks both live nodes through 2E4318. 67E930 and 67EF48 bind
the pipe AP via 2E4D28; 2E2780 → 29B6C → 2971C follows its own parent.
The new 2E4B5C locator request does not reparent that old node.
2D5C80 → 2E1778 → 2EB898 obtains the current align and apReference;
the local AP-relative transform here is inverse(apReference). Original
hurt-wall-pipe-climb in anim-proto-hurt.pak: at 0/.72 s the decoded
reference Y is 1.6247/1.3592 m, not constant.

**Host.** Previously adapter.rs applied the new world_root outright
both in play() and script_animations(). The pose side scaled whatever
the controller produced, even if it had switched spline. PipeEntry now
tracks the parent and old clip independently during a nonoverlapping,
unit-rate located mode-4 handoff from the single identified active
climb. The release/wait clock and zero-duration second entry are untouched.
The private build uses six passing grip tests and five installed checks,
including a moving-parent synthetic test and the two real AP samples.
The original probes do **not** establish a frame trace, contact geometry,
old attachment time, or full pose solve. Local support is reconstructed
from the current outgoing actor and its decoded reference.

**Matched verification.** Private release fcfcbb163924f939 vs P149
60d01d1135ae59bc, same 4e861bdb and New Game track 0377999697f6e393.
Of 3,737 root samples T13600–17336 only T14154–14172 changed. Entry
226.432 s, outgoing climb .732 → 1.020 s at 226.720 s, weight 1 → .04.
T14154 step .23748 → .03202 m. Peak T14154–14238 .23748 → .04412 m
(T14160); no deferred correction. Both reach 1292#220 and
train-wreck-bench-climb 1292#148 s=.12 without script errors or missing
natives. The public executable's hash did not change during this test.

**Negative controls.** Both still show T14435 .21223 m (zero entry;
placement unexplained), T14693 .28456 m and T15161 .32685 m. The latter
two agree closely with decoded motion using *host* phases. Original
2EB898 inside second break gives .28424 m. For T15159–15164 the local
displacements reconstructed from 2EB898 and 2E291C (see
tools/replay_nd_bar_hand_landing.py) agree in magnitude to .42 mm
including .32719 m at T15161. This does not prove live PS3 phase,
trigger timing, world direction or visual correctness. No generic
clamp or invented extra blend for these cases.

### P151 · Chapter 1 New Game, stopping a lateral shuffle

**Original before patch.** At 219.984 s and 258.144 s the injured player
exits a mirrored shuffle. The new ledge-grab contributes only .02 in
P150's skin on the first tick, yet the position switched immediately.
BCAS20097 anim-player.bin states +99B0/+9968 → +9890 use +6A514/+69FB4:
request=target 2113723F, flags 204, fade 1 s, shared motion duration -1.
2E6C58 → 2E6B20 → 2E67C0 → 2E3610 propagates 04 and curve 4 (200).
2E7FC8 → 2E2A5C propagates the hold flag to the older node; 2E4318
→ 2E2BB4 freezes its **phase**, not its weight. 2E291C and 2E29BC
→ 2EBCE0 give 1 - s^3(2.5 - 1.5s²), s=1-elapsed/duration.
2D5DE0 → 2E1778 → 2E149C passes the per-node mirror bit to 2EB898.

**Independent check.** Run tools/replay_nd_shimmy_stop.py with EBOOT.elf,
anim-player.bin and anim-proto-hurt.pak. Original phase write through
2E43F0, real channels and 2D6408 mixer; seeded flags, identity holder,
controlled outgoing phase .4. The 2D5C80 input is supplied as inverse AP
from the sampled identity-rotation channels, not a live console frame.
Left and right share the freeze. Left x −.045614 → idle +.045749 m;
first 16 ms incoming weight .001869, blended x −.045443 m. Weights at
20/40 ticks .432009/.892429. A separate controlled third node tests
the nested fade. This does not identify the actual console entry phase.

**Host.** anim_state.rs::Transition::holds_previous_phase,
player.rs::Animator::present and bar_grip_target now keep the outgoing
injured hand anchor and clock through the stop. ShimmyStop preserves
its two prior layers through the next interrupted pose, not an arbitrary
stack of interrupted actions. No changes to the camera, level, input,
or rail handoff. Both sides covered in the installed hurt-player test.

**Matched New Game.** P150 fcfcbb163924f939 → private P151
3cc1f567f3bdad9f, main 4e861bdb, same 0377999697f6e393 input, 16 ms,
fresh profiles. All 3,737 millimetre-rounded samples T13600–17336 read.
963 positions differ (including earlier handoffs before 219.984 s), so
these are same-input measurements, not an identical prior root pose.
Single-step displacement on stop:

| tick | P150 m | P151 m | following request |
|---:|---:|---:|---|
| 13751 | .09335 | .00224 | pipe +20 ticks |
| 15020 | .09220 | .00300 | overhead swing +1 tick |
| 16136 | .09122 | .00141 | climb-up-rh +40 ticks |

T13771–13784 peak .001 m, T15021 .0658 m, T15020–15034 peak
.09866 m at the swing, T16136–16175 peak .00316 m, T16176–16185
.00837 m. First and second rail break steps remain .03202 and
.21223 m. T15004 .19972 m during shimmy and T15419 .1056 m still
need separate triage. Both runs reach #220 and the 259.536 s seat
trigger, end #148 with no script errors or missing natives. Six local
and five installed tests passed. The shared target/release executable
changed independently 9f61b6f5 → 4450eeb7 during the run; the tested
private binary and all 69 monitored adapter source hashes match.

### P152 · Chapter 1 New Game, distinguish moving the hands from moving the body

**Static audit before editing.** BCAS20097 anim-player.bin +A6E8 idle,
+6FCAC (request FBC9D5E6, 80, .100 s, −1 motion override) → +A730
idle^climb, +70398 → +A778 climb. All three use AP flag 4. 2E7FC8
clears each prior delta (2E27D0). 2E4318 → 2E1778 → 2E149C → 2EB898
samples the old and new phases. 2EDBA0 → 2E2840 composes the node's
**changes** on align 76655CC5 and apReference EB87513F, then mixes
nodes by +228. In StiffVineSkill (D7F328+24 → 685CB8), 685E88 supplies
group 7339D08C, and through 685F9C it is the length of that blended
vector which advances the projected distance (37224) along the spline
(subject to its length 343FC). The holder then moves via 35A94 and
67EF48 → 2E4D28. Separately, 2D6408 → 2D60F8 → 2D5C80 computes the
actor using the inverse **current** apReference under that holder.

**Isolated check.** Run `python3 tools/replay_nd_pipe_step.py "$ELF" "$ANIM_PLAYER_BIN" "$ANIM_PROTO_HURT_PAK"`.
Original clock and channel routines, 2EDBA0, 2D6408 and the advancement
block 685E88–685F9C, under QEMU. Supplied leaf resolution, identity
holder, scalar projection/length and skipped events; **not** a full
retail frame, dispatch test or complete additive skin tree. Original
rotation channels on the tested leaves were identity. Checked 31 entry
ticks (16 ms), 100 separate climb phases at 16 ms and two projected
positions including near the cap. At the first tick the node weighs
.068608: path advances .000579 m and root offset y is −1.392185 m.
Starting at climb phase .40 the grip stays put as the body rises
.032661 m. At .45 the grip advances .089585 m and the offset becomes
−1.29164 m. Trigger audit: 577128 → F39E0 → 29B6C samples the actor;
577238 → 1180F0 → 114D60 uses 0 for **new** containment and a .01 m
margin for retained contacts. Do not invent a height threshold to delay
the second rail trigger. The holder's live console projection, timing
and the complete original action tree were not measured.

**Port.** adapter.rs used positive align Y of the dominant climb only,
and a fixed idle Y even with the live XZ plane. player.rs::injured_pipe_step
and the Mode::Pipe branch now use the two separate calculations for
the audited injured climb and idle/entry fade. Carry a looping key
boundary without counting the reset as another reach. Other moves,
slide, trigger volumes, and both breaks' authored fades unchanged.
Six local grip tests and five installed train/pose tests passed.

**Same input.** 2026-12-13 07:15:57 JST, main 4e861bdb, private P151
3cc1f567f3bdad9f → P152 f9df8591927cb8f690c5465cf40c494471bbcc04ad50f8222259433ee7a2db75,
0377999697f6e393 input, fresh temporary profiles, no task selection,
headless/no audio, 17,338 × 16 ms. All 69 monitored adapter sources and
public 4450eeb7 executable unchanged across the run. 3,737 logged
positions through T17336; first change T13853, last T15386 (1 mm
logs). T13884 y −14.009 → −13.763 m. Entry peak .08204 → .09455 m;
sustained climb peak .03303 → .03306 m. Not all steps are smaller.
Compare **same event**, not same frame:

| New Game event | P151 | P152 |
|---|---:|---:|
| Break 1 enter (s) | 226.432 | 226.160 |
| First script step | T14154 .03202 m | T14137 .00800 m |
| Break 1 85-sample peak | .04412 m | .01735 m |
| Break 2 enter (s) | 230.928 | 230.544 |
| Second script step | T14435 .21223 m | T14411 .20817 m |
| 2-hand-grab (s) | 242.624 | 242.624 |
| train-wreck-bench-climb (s) | 259.536 | 259.536 |

Both end hanging on moving body 1292 #148 s=.12, no reported script
errors or missing natives. No input retime. Still **open**: the second
entry step is not explained by the stale climb solver alone. The
T15419 corner-adjacent .10561 m step also persists. The swing→left
shuffle now begins after .896 instead of .512 s under the same input:
original 2EB898 / 2E291C on +B525C (.20 cubic) under the two supplied
clocks predicts local peaks .19279 at T15000 / .19553 at T15004 vs
world .19288 / .19972 m respectively. Not proof of console timing or
the moving parent. No invented easing. Bench interaction and independent
finger-layer issues remain outside this measurement.
### P153 · Chapter 1 rail 2: distinguish a triggered relocation from a bad climb step

**Static chain (BCAS20097).** Both rs-rail-bend-bottom-1/2 in
train-wreck-climb-fg-ingame10.pak (+B390/+B010, A53F5713/A87C71CA)
and the script locator ap-ref-train-car-1 (+1CEB0, 3EB15A63) have
the same train-wreck-car-b-1 parent (+19320, 6A05E564). Original
577128 → F39E0 → 29B6C samples the actor; 577238 → 1180F0 → 114D60
tests new contact at zero, using 114738 → FAED8 for the live parent.
14BF58 / 14C138 → 7FA3C resolve the locator. See P150 for the actual
script, 0.30 s / **zero** incoming motion weight durations respectively.
Compare adapter.rs::holds_point / region_frame, trigger.rs and
ScriptAnimation::world_root. Neither region is a test on the wrist.

**Measured in original functions, not an original frame.** Run with
owner-supplied EBOOT.elf, anim-player.bin, anim-train-wreck-climb.pak
and train-wreck-climb-fg-ingame10.pak:

```sh
python3 tools/replay_nd_pipe_regions.py "$ELF" "$PLAYER" "$CLIMB_PAK" "$FG"
```

At the common rigid parent, seed a resolved +BC90 node at phase 0
and full weight (target only, not the blended result). 2D6408 →
2D60F8 → 2D5C80 evaluates both original clip targets. 110CD0 constructs
the six planes. Face 6 is closest for both targets. 114D60 accepts the
target and the position 0.1 mm inside, rejects the one 0.1 mm outside:

| break | local target (m) | distance inside face (m) | P152 observed New Game step (m) |
|---|---|---:|---:|
| 1 | 1.86391, .84457, 2.49988 | .050768 | .00800 |
| 2 | 2.06662, .91439, .65031 | .202483 | .20817 |

This explains the **scale** of the second discontinuity if starting
at first contact. It is not a frame-for-frame comparison. Neither the
console's previous pose nor trigger-to-motion latency, secondary body
correction or camera is known. No edits to blend, movement or collision;
no new runtime build. Do not mark the visible transition accepted.


### P154–P155 · Chapter 1, distinguishing linked-edge rotation from hand placement

**Audit before edits.** BCAS20097 `528674→593150→593034` creates the
ledge controller (`player+190c`, vtable D74738, derivative +176).
`59F7F0:5A0FAC` fetches virtual +64; D7479C → DF5260 → **59086C**.
5A0FF4 calls it, 5A1010 → 59C078 stores the AP relative to its owner,
and 5A2770 → 2E4D28/2E4C70 binds it. In the type-2 controller,
59CC48 uses 59AA48 and 509B90 to update the point; 59CFC8 keeps
the frame orientation into 59CFF4 → 59C078. This is *not* equivalent
to recomputing a whole raw frame from each new surface normal.
59086C gets the resolved normal (378CBC), measures a signed horizontal
error, reads dt (46938) and the original 12.0 rate (590A80), and runs
373150 on that error at 590A90 with persistent angular velocity.

**Independent check.** Run `tools/replay_nd_linked_grip.py "$ELF"
--trace "$P154/first/run.log" --contact "$P154/first/contact.json"`
and repeat with `--dt 0.0333333333`. Use `ND_TRACE_GRIP=1` with
`ND_TRACE_TASK_WINDOW=15385:15484` for the baseline diagnostic.
These are 65 calls at each step size (positive, negative, wrap,
reversal and measured seam), not 130 live console frames. Only the
clock is supplied as a stub. The last case resolves *both* linked
faces in the same moving-car pose, rather than mixing two car clocks.
Given #153 → #139, raw target −2.03735281 rad, 59086C returns
−1.83370261 at 16 ms, −1.84313589 at 1/30 s on its first step.
This does not identify the real console tick or native edge selection.

**CrySirror.** Previously `adapter.rs::follow_grip` used the new raw
`edge_frame` immediately, rotating the ≈0.5 m AP offset as well as
the player's facing. At T15419 (246.704 s, 1292 #153 → #139) the
step was .104707 m despite .006097 m of actual anchor travel.
`player.rs::GripTurn::advance` carries the relative correction
across ordinary lateral link changes and return to ledge idle.
The same corrected grip frame drives placement and facing. No change
to anchor travel, camera, destination, input, pose keys or clip time.
The separate projection/midpoint question and finger layers are open.

**Matched validation.** Main 4e861bdb with uncommitted edits; private
release P154 `0f89e0af98b5` and P155 `2e3426300d12`, New Game
track `0377999697f6`, fresh profiles. All 68 available grip samples in
T15385–15484 have identical body, grip and anchor. T15419 first yaw
−1.833702, root step **.002950 m**. T15419–15484 peak .011603 m at
T15429, so the jump did not just move to the next frame.
Against the longer P152, 37/3,737 printed boundary rows differ, all
within T15419–15469. The two rail breaks remain T14137/14411, two-hand
sequence T15166/15225, bench T16223 (259.536 s), ending on #148
at T17336, no session script errors or missing natives. Eight focused
grip and five pipe tests passed. The 69-file input source manifest
matched through replay. Not proof of full climb or Chapter 1 parity.



### P156 · Injured pipe entry: finger masks versus actual joint values

This is a separate question from wrist reach and the climb anchor.
The P141 nested stack was replayed at its first seven samples in the
BCAS20097 PPU. 93245C resolves the first group mask for the actual
CD channels in the owner's `proto.pak` and `anim-proto-hurt.pak`.
A command from 2CFCA8 (type 7) dispatched by 2D13D8 via 2D15C4 goes
through 2D1B04 → 92F618. Inspecting 2D1B54, **24/24 operations still
carry all 32 finger channels in the destination mask**. The nested
idle-base-noarms + hurt-wall-pipe-idle additive call gives an emitted
0622 / 6F08 pair, versus 0622 / 6F04 for the ordinary crossfade. In
the next additive call, idle-base-noarms covers 32, but the
hurt-wall-pipe-idle^climb delta covers **zero** of those channels.

This rules out loss of the channels *in that PPU operation's output
mask*. It does not establish their angles on the console, nor whether
a separate solver modifies the resulting hand. 678EE8 → 66E9F0 →
50C4A8 reads wrists as part of grip selection, not a finger write.
The dispatch from the emitted commands to the actual IceAnimation
SPU pose consumer remains unproved. No invented finger rotations,
blanket mask preservation or runtime edits from this probe.

### P157 · Chapter 1: ordinary lateral movement at a hanging edge's limit

**Which decision.** The P155 live New Game route still animated a
left shuffle for 718 ticks (T15418–16135) after a corner put the
player on car 1292 #153. Eventually the grip was clamped at the end
of linked #139. The P155 turn correction concerns how to face on a
valid crossing; it does not decide whether to start a shuffle.

**Original first.** Type-2 ledge update 5A5A78 takes either a direct
599B40 query or the paired 59B7B8 → 59B268 queued path. Both use
directed distance to the end and eligible links (5072E4, 4FF51C,
flag mask 24 hex, normal comparison against .35 at DB840C).
A terminal linked extension reserves .05 m (DB81A8). After the
other movement/action checks, 5A62C8–DC compares available travel
with the actual float DB8634 = 3DD70A3E hex. Below it, 5A62F0
takes the hold branch. With unobstructed movement and full lateral
input, 5A794C or 5A7230 instead dispatches left or right. In
particular, 10.5 cm here is *not* a new hand placement offset.

**Isolated instructions.** Run `python3 tools/replay_nd_shimmy_reach.py
"$ELF" --contact "$P154/first/contact.json"`. Three adjacent f32
values, both directions, distinguish strict-less-than from equality;
84 paired direct/queued measurements include 36 on the three train
links and 48 on flag and bend controls. Query delivery is supplied
as unobstructed. The #153 midpoint has only .025765 m left and
.014246 m right. Neither is enough. This proves a necessary upper
bound, not the full retail collision sweeps, live input filtering or
the incidence of a particular action on console.

**CrySirror.** Previously `adapter.rs` passed raw lateral input to
`player.rs`'s hang decision even after `follow_grip` ran out of edge.
`collision.rs::has_shimmy_room` now gates just the ordinary shuffle,
after action selection. Leaps, corners, steps, bar targeting and
authored root movement retain their own independent inputs.

**Matched verification.** Main 4e861bdb with uncommitted edits, P155
2e3426300d12 → private P157 7bf375ec49de, track 0377999697f6,
17,338 ticks, fresh profiles, no retiming. T13600–13750: 151/151
samples previously shuffling at the end of #107 (s=0), now 151/151
holding (s=.10497914). The stop moves 219.984 → 212.064 s, 495 ticks
earlier. Pipe transfer starts at 220.304 s in both; both breaks still
226.160 and 230.544 s. Two-hand catch T15166 and T15225 unchanged.

T15417 same body 1292, same #153 at s=.014245598, same printed root.
Holding left through T16135 produced **718/718** shuffle frames before
(717 of them on #139), **0/718** after (all holding #153). The root
follows the car; the peak one-step travel in this interval falls
.01235 → .00258 m. On forward both take #144, #146 and #148 at
T16268, T16338 and T16408. The climb completion trigger and
`train-wreck-bench-climb` shifted by one tick, 259.536 → 259.552 s.
Last different printed boundary position T16255; both end #148 at
T17336. Ten focused and five installed tests passed. No session
script errors or missing natives. All 69 source checks and public
executable 4450eeb75165 unchanged. This does **not** test the actual
window exit or the rest of Chapter 1.

### P158 · Chapter 1: the two bench event paths are not interchangeable

**Static audit first.** BCAS20097 PPU 0059EAA8 sends A3375591 via
000820D0 when the actor *acquires* a feature on its owner. The
car C seat listener (2EE51D42) starts `bench-c-slide`. For the
window route 006D46F0 / 006D4B40 → 006CC6CC instead sends 68CA61F4
when a grounded obstacle action *targets* the owner. The response
for the B seat leads to 380E50B8, not a second C-seat grab. See
`adapter.rs` near 9047 and 9222 and `ss.rs::post_obstacle_targeted`
vs `post_hold_acquired`; installed positive / wrong-owner checks near
`adapter.rs:17226`. Prior script data in
`uncharted2-placement-and-probes-2026-12-10.md`, seat sections. An
end-of-run train flag does not count as a dispatched window animation.

**Fresh profile.** P157 player 7bf375ec49de / P148 0377999697f6,
16 ms ticks, normal title and New Game, no task override. Through
T24510 (392.160 s) the C seat slid at 313.616 s, but
`drake-bench-side` fired only at 331.136 s. Handoff at 335.136 s,
fall at 335.680 s, caught again; still on 1329 #1, bench-climb.
No window-seat-A action despite train_window_playable and
train_route_verified. No script errors or missing native calls.
The track sends D-pad right, *not* Cross, at T20255. No edit
based on this negative result. See P160 for the input control.

### P159 · Chapter 1: follow the P156 blend through the original SPU consumer

**Evidence.** BCAS20097 EBOOT table DD1C78 points to C2BD80
(size AA70, IceAnimation). 025698 → 8D4D90 installs the program,
2DA210:2DA304 → AB8F24 / 934E38 submits the job. 2D7058 names
the 22 operation CmdBlendJoints (B22050). In local store the
D46C..D4E8 dispatcher selects E850[22 hex] = 7540. For the P156
mode 2 operation, 6F08, the routine runs 4A60 via DF50+8, mask
handling at 7CC0. This is not 5550, the mode 1 crossfade.

Use `python3 tools/replay_nd_joint_blend.py /path/to/EBOOT.elf`
with SPU objdump and C++. Runs the user's original embedded job
instructions for the isolated group, not the whole console or its
scheduler. The scalar fixture approximates the reciprocal square
root, and checks a numeric tolerance, not bit identity. Both possible
destinations, sparse masks, a scaled and rotated base, ordinary
crossfade as a control, and two decoded pipe-root samples pass.

**Scope.** In anim-player.bin, stiff-vine-idle +A6E8 → +23944
(+10383C / +103984) and the climbing entry +A730 → +23994
have the 01000100 inner operation with idle-base-noarms 92F91FF5
on the left, the wall-pipe idle or entry on the right. On the
owner's decoded damaged clips the 77 and 47 delta keys both
overlap that base. For a full local offset the output mask remains
the base mask. Translation is `T + Q * (S * dT)`, rotation
`Q * dQ`, scale `S * dS`, *before* the ordinary fade. Given the
same keys the old parent-space addition disagreed on the local
root by .85597 / 1.29202 m. Local composition agrees to <0.000001 m.
Those are isolated local channels, **not** measured actor displacement.

Replaying the P141 instrumented stack and its P156 masks through
that program, the right index-b difference from idle-base-noarms
goes 16.886° to zero over the seven samples; the maximum across
32 finger joints goes 35.337° to zero. This is consistent with
no finger deltas on the incoming climb entry, not proof that the
final game displays straight fingers. Actual retail graph clock,
any later IK or hand overlay, and full presentation remain open.

### P160 · Chapter 1: window input control, then a *different* rail timer

P158 and P160 both use the unchanged private P157 player SHA256
`7bf375ec49dede0aef3d68888ba92860b99bcc074740d1769aeb8230012f4e63`
and the title → New Game route, not a direct task, 24512 frames.
P160 track SHA256 `383872f95a3df7fd33ca5ae2058d705f7a46666f680f9d6f30e72d3ffea9c660`
restores the old P63 controls after the common approach. Up to
T23824 the **only** changed event was T20255: Space (physical
Cross, pad 02) instead of Right (D-pad, 08). Same 1322 #1 at
[14.515, -7.846, .351] then. This starts `drake-bench-side`
at 324.064 rather than 331.136 s, reaches perch at 328.080 s,
then the next action actually starts `drake-bench-window-seat-a`
at 331.152 s. Shutter beats 0 → 3, exterior playable false → true.
Route-verified and window-playable by themselves were true in
**both** runs. This diagnoses an input issue, not a bench code fix.

The first `rs-shift-03` trigger is at 372.240 s. The retail train
script, state 47B03597, starts bend-1, runs 4DA9FEE0 with
`pos-reach-1` and then 35DF9F5C / F6CB5A5B, selects a jump
clip and goes to D7DE9BAB on success. Expiry instead goes to
B3057950. Later bends have separate jump checks. Compare
`adapter.rs` near 9918: the summit recorder checks both state and
clip, it does not produce either. Historical P63 bend-1 T23698,
stick +6 and Cross +66; P160 bend-1 T23616, stick +209 and
Cross +269 (T23825/23885, other two changed events), during
bend-2. P160 instead triggers `shift-03-drake-death` at 384.576 s,
reloads bench-climb and ends on 3431 #148. Summit 1, roof false.
No script errors or missing natives. This is not evidence that
the **second** bend accepted valid input, or that its rejection
was wrong. Keep that distinction when aligning the first bend.


### P161 · Chapter 1: compose the two injured pipe inner layers before fading

**Code path after P159.** `player.rs::pipe_joint_delta` opts in only
for idle-base-noarms paired with the audited injured pipe idle or
idle-to-climb offset. `adapter.rs` writes the pair into set_animation.
The scene validates the shared source, blend priority and fade.
`crysirror-wgpu/src/pbr.rs` preserves the offset indices through
binding, and `crysirror-asset/src/anim.rs::local_pose_with_joint_deltas`
applies a full offset to the *local base* before weighting it against
the other branch. The base's sparse mask wins and an absent delta
channel is identity. `scene.rs::player_globals` follows the same path
for the CPU bone sampler. Other games' ordinary additive layers and
the P152 controller/anchor computation are unchanged.

**Separate geometric cross-check.** Last tick of the .500 s entry
(.496, paired base .992 × 3.1 s) → first tick of the looping climb
(.012 s): local root gap .86231 m under the old addition vs .00828 m
using the original 7540 operation. At the exact clip endpoints only,
.85807 vs .00649 m. This is **clip space**, not a measured world jump.
The Rust installed-disc test
`installed_injured_pipe_uses_presented_contact_plane` and the original
instruction fixture `tools/replay_nd_joint_blend.py` independently
check the adjacent-tick case. Four asset, three scene, ten grip and
five installed checks passed, including rejection of orphaned pairs.
Last extra assertions are test-only.

**Paired fresh New Game.** Main 4e861bdb, 2026-12-13 08:28:49 JST:
private P157 7bf375ec49de → private P161
`73a0f750fba64542a0c726e9ff0bcd9329f9fa848d6210a90aed8a1611429ac2`.
Same P148 live.json (03779996), 13856 frames, no task selection.

```sh
b=$(mktemp -d)
ND_TRACE_GRIP=1 ND_TRACE_GROUND_FROM=13790 ND_VERIFY_TRAIN_ROUTE=first \
ND_TRACE_TRAIN_ROUTE=1 ND_TRACE_TASK_WINDOW=13790:13855 \
ND_TRACE_PRESENT_STATE='stiff-vine-idle^climb' ND_POSE_PROBE_DIR="$b" \
"$BUILD" play "$GAME" --headless --no-audio --frames 13856 \
  --input-track live.json --data-dir "$b/save" > "$b/run.log" 2>&1
```

All 66 boundary rows and 4 selected-state rows match (combined
03e32393e09a15d0). Same camera view, active curved rail F850AB99
on 6A05E564 and controller [15.369816, -13.862729, -2.003657]
at T13855. Do **not** choose the closer inactive A4BD48BA. From
contact.json use the live curve sample (`at`, `tangent`) at the point
nearest root + Y × 1.5, not an inferred location of a particular hand.
Compare the posed world joints in bones-1280.json by perpendicular
distance to the line at that sample:

| joint | P157 | P161 |
|---|---:|---:|
| left wrist | .32974 m | .09536 m |
| right wrist | .32328 m | .13332 m |
| left ankle | .44579 m | .22682 m |
| right ankle | .47782 m | .21639 m |

Pelvis moves down 1.06339 m in this matched pose while the controller
does not move between runs. Not surface clearance or measured digit
contact. Both frames are CrySirror, not PS3. No script errors or
missing natives. The 73 monitored sources and public 4450eeb75165
binary were unchanged through the comparison. This does not accept
the whole ascent, its timing on PS3, the second break or finger poses.


### P162 · Chapter 1: stick and Cross are relative to the bend, not the movie

**Audited before running.** BCAS20097 train-wreck SS script offsets,
not EBOOT addresses: 47B03597 launches two recurring tests. Lambda
14AB8 (23FAC, target 23FB8) invokes 4DA9FEE0; the body at 06DC
uses is-stick-pressed-towards with the spawner position of pos-reach-1.
14AC8 (23FE8) checks 35DF9F5C(1,4), then F6CB5A5B at 24008.
It chooses jump-state-1, sends jumped to C233C1D1 at 24048 and goes
to D7DE9BAB at 2406C. The latter waits for that animation on
ap-ref-train-car-1. The timeout path B3057950 crosses to 4AF3134E,
with a *different* pair 14B88/14B98. The target is bound to
train-wreck-car-b-door-2 on the carriage. EBOOT 14C138 → 07FA3C
applies the parent, 14D574 uses a horizontal camera-relative test
(radial dead zone .2 and dot > .7). Compare `adapter.rs::spawner_locator`,
`ss.rs` get-spawner-position, `ss_player.rs::stick_towards` and
`pad.rs`. The state of the rail, not simply "at the door", matters.

P160 vs P162: no code change, same 7bf375ec49de player and input
prefix to bend-1. Shift old P63 continuation by −82 ticks (23616
instead of 23698). Input track SHA256
`ebb0e0448c795b4da29a433a87f48b9c88f70e221994bd412cdf9ebbe6a2e383`.
D at T23622 (+6), D+Space T23682 (+66), release T23882, Cross
pulse T23967–23968, W at T24127, A at T24292. Fresh temporary
profile, 24312 headless ticks, no task jump.

**Result (08:36:51 JST): input phase alone is ruled out.** Same
rs-shift-03 at T23265, first bend T23616; T23681 keys 400 and
T23682 keys 402, [18.721, -1.841, 2.498], yet there is no reach-1
or jump-state-1. T23700 (379.200 s) enters idle-1-2, T23726 bend-2,
T24036 death/reload as before. Shutter 3, exterior true, summit 1,
roof false. Both script error and missing-native lists empty. P63
was a different build which did jump at +66, *not* a PS3 trace.
The button bit alone cannot prove the direction check, input edge or
script flag. Do not infer the reason for rejection from the timeout.


### P163 · Chapter 1: test the door, not a world-fixed point

**Disc and host chain.** The packed foreground spawners are reach
1E440 (A82506E5) → door 1D9E0 (36CF173D) → coach 19320 (6A05E564).
The sole FG descriptor of `wrk-car-b-door` is +16BF0; +20 selects
joint 1 (`hinge`), motion byte 6. In the original executable 7FA3C
first tests the live parent by handle and 71124C. A registered actor
uses FAED8: virtual +C8 via F64B4 / 396EF0 selects a binding,
3DF75C checks registration, mode 4000 (3E76F4) uses the posed
body 3E6754 and hierarchy inverse bind selected by the descriptor.
Only the missing-parent route recursively resolves authored poses.
Compare `scene.rs::spawner_world`, `ground.rs::default_region_binding`
and `adapter.rs::spawner_locator`: bound frame × authored parent⁻¹
× authored child. Do not hardcode D for a point on this door.

**Isolated executable check.** On the installed packages:

```sh
python3 tools/replay_nd_bend_reach.py "$ELF" "$FG" "$DOOR" "$CLIMB_PAK"
# Optional: append --contact contact.json to check a host bend sample.
```

The fixture provides the two registered hinge transforms, camera/player
handles and simulated pad; it runs the original instruction streams,
including the binding query, 2EB898 for the idle camera and AP, and
14D574 for the actual stick result. The 5.712/6.672 s input transforms
use door clip pose × hinge FK assuming the explicit origin as the clip
reference; this does *not* prove the unlocated door's live base. A
separate comparator in p163/probe.rs evaluates the door hierarchy in
CrySirror. Its bound origin differs from the PPU by < 1 µm for both
samples, conditional on the same posed joint.

| Bend offset | old, unbound target D | supplied bound target D | supplied bound target A |
|---|---:|---:|---:|
| +6 | .86855 | −.83012 | .83012 |
| +66 | .95344 | −.92496 | .92496 |

The source-level observation predicts **opposite** accepted directions:
the unbound point is [15.418, 1.842, −2.904]; the bound +66 sample is
[19.406, −.505, 3.868]. This is neither a PS3 recording nor direct
evidence of which target historical P63 used. No script changes.

**Actual New Game invalidates the explicit-reference assumption.** Private
P161 73a0f750fba6, identical P162 input ebb0e0448c79, empty profile,
16 ms ticks, ND_TRACE_NATIVES=is-stick-pressed-towards,
ND_CONTACT_LOCATOR=pos-reach-1, ND_POSE_PROBE_DIR, 23684 frames.
Through T23682 the sorted same-tick train-route lines (466, SHA256
prefix 4d6acd590cd4a71d) and ordered player rows (231,
d73738d51a218737) match P162. At +66 the actor is at
[18.72189, −1.83855, 2.50459], the camera faces
[−.65433, .08166, .75179], and the actual target owned by 36CF173D
is [18.80744, −1.36951, 1.77284]. The original 14D574 using those
inputs returns false (D +.56449, A −.56449); the host native also
returns false. Player and view agree with the isolated inputs above,
the **door transform does not**. Unlike shift-03-car-b, the script
animates shift-03-door *without* a locator. Neither changing keys to
A nor lowering the threshold follows from the data. Check inherited
door placement independently before choosing the direction. No proof
yet that the running original uses this pose.

### P164 · Chapter 1: no independent root write on the unlocated bound door

**Static comparison, before changing the host.** BCAS20097,
`ss-train-wreck` state B5EFBDC1 track 3, B-car and foreground door:
the 44CD74F9 wrapper in `script-user-funcs` (+142C) sends −1,
and `animate` (84591781) runs with the origin on the car but *not*
on `train-wreck-car-b-door-2`. Foreground package
`train-wreck-climb-fg-ingame10.pak`: SimpleActor (516A073B)
at 1D9E0 has parent 19320 (+40); 1E440 is the further child
`pos-reach-1`. 080E00 → 708268 forwards that parent at +44;
160F58 → EA198 → F9898 → 7EC80 obtains its +C8 binding,
F47F8 → 2978C makes the local frame. 29B6C resolves it with
the live body supplied via 2971C. The foreground bit set by event
44CD74F9 (162460) is **not** the animation node's AP ownership bit.

```sh
python3 tools/replay_nd_simple_actor_root.py "$ELF" "$CLIMB_PAK" "$FG"
```

Here `CLIMB_PAK` is `anim-train-wreck-climb.pak`, `FG` is the foreground
package above. This runs the hash-checked local ELF and both disc data
files with controlled actor, controller list, parent handle and request
phase .6672 (6.672 s after the clip request, T23682). It does not run
a console scheduler, simulate a physical constraint or supply a live
console pose capture. 160688 registers the SimpleActor; vtable D64D58
+1C receives both 44CD74F9 and animation 09A3F435. 7C17E8 computes a
frame in both cases but only returns true with a locator. 2DE078 →
2DC2F8 sets the node flag read by 2DC308. In vslot +80 (162640):

| otherwise identical input | node +60 high word | first PC | result |
|---|---:|---|---|
| as authored: no locator | 0 | 162750 | skips 2DE900 → F4BB4 |
| control: explicit identity locator | 10000000 | F4BB4 | would write [17.869, −.550, 3.661] |

The independently decoded B-car pose [15.18807, −8.17562, 3.13618]
as the parent body makes 29B6C return [17.74852, −.55327, 3.69733],
2.2 µm from the composed placement. The old host independently rebased
the door's align stream onto the previous idle car pose; its +66 root
[17.25946, −1.41136, 1.67638] was 2.25 m from that fixture. This
is the prop **root**, not the hinged `pos-reach-1` target.

**Old release input control, not a fix.** 73a0f750fba6, fresh New Game
16 ms, full 24,312 ticks; track 8b4d0b4c7646 is P162 with only S added
to D on T23622–23682 inclusive, retaining the Cross edge on T23682.
This is the direction confirmed by 14D574 for P163's displaced target.
Jump state 1 at 378.896 s, live door grip with controls at 380.960 s
(three summit observations by the end), no script errors or missing
natives. Still hanging near the door at 388.992 s, no roof transfer.
Thus the bug is not a universal inability to jump, and the successful
off-axis input is not evidence of a correct prop transform.

### P165 · Chapter 1: separate inherited prop motion from animation evaluation

In `adapter.rs`, `Stage::carried_simple_actor` gates the witnessed
case: a primary request without AP or binding, actual SimpleActor child
on a live, visible, bound SimpleActor parent, not explicitly detached.
`Stage::animate` no longer discards the carried local pose for this
request. During clip acquisition the unlocated child no longer generates a
world-space align trajectory, so `move_children` can update its world and
collision transform even while it animates. Skeletal sampling (including
hinge collision), clip time, effects, the control gate and all reach
distances are unchanged. Located props and NPC controllers retain their
prior ownership. No scene or actor name is used in dispatch.

**Footprint.** Private optimized build
`6ef01298b985dc56235017ebb578212d87f2e21aed6cd984596ae6f108f35401`
on dirty main 4e861bdbeb98. Public `4450eeb75165` unchanged. Source
hashes recorded before and after compile. The new original-package
case `installed_train_door_root_requires_a_located_simple_animation`
checks the spawners, bound vs. missing carrier, explicit detach and the
positive locator control. With UNCHARTED2_ROOT, 13 passed / 0 failed:

```sh
cargo test --offline --locked -p crysirror-naughty-dog --lib --features runtime -- \
  --include-ignored --test-threads=1 player_grip_release train_replay::tests \
  installed_train_shift_delivers installed_passenger_car_region installed_ladder_car_shake \
  installed_train_camera_is_six installed_train_door_root
```

This is the runtime test build. A separate accidental invocation without
the runtime feature cannot compile two existing gadget tests referring to
`installed_archive`; no unrelated test was edited.

**Predeclared discriminators.** P164 first door grip, not the subsequent
change of ledge state: simulation log at T23802 (380.832 s, after
380.816 s presentation) #1314 edge 9. The last recorded mode-2 query of
the jump has both wrists >1 m from every returned edge; respective
minima 1.2815 / 1.4187 m. 66F828 reads 1.5 from DBE250 for 50C4A8;
do not tune the host's 1.5 m search to compensate. At 8.576 s into
the shift, transporting the **same old** edge subset with the audited
root delta predicts minima .0954 / .1011 m, not proof of the final
physical pose or which edge wins.

Using the carried door with the decoded hinge palette, the expected
`pos-reach-1` is [19.15670, −.65328, 3.38915] at +6 and
[19.28644, −.50413, 3.89648] at +66. 14D574 with those inputs and
sampled idle player/camera yields A +.78415 / +.89183, D negative in
both. First repeat the identical P163 input, including D, to check the
transform **before** using another direction. D is expected to be
rejected in both runs; success is not defined by changing the branch.

**Matched replay (09:20:33 JST).** Fresh 16 ms New Game; 23,684
ticks and byte-identical `ebb0e0448c79` P163 input. All 466 route
rows sorted within ticks through 378.912 s (4d6acd590cd4a71d) and 231
ordered player rows (d73738d51a218737) match. Exact same root and
camera arrays. Same 36CF173D owner. Its shift-03-door request is still
active, but shot telemetry's independent actor transform is now null,
as required. Live target [19.28645, −.50412, 3.89649] moved 2.34270 m
from P163 and is 0.000013 m from the PPU-based prediction above.
With this host sample, BCAS20097 14D574 returned D false (−.89190)
and A true (+.89190); the real held D was rejected by the interpreter.
No missing natives or script errors. The ± comparison is a controlled
call to the predicate, **not** a real observed jump or console recording.

### P166 · Chapter 1: reach with the corrected live door direction

Fresh profile, P165 private player, 24,312 frames at 16 ms, trace
window 23230:24310. Same P162 controls **except** A in place of D
from T23622 through T23682 inclusive; same fresh Cross at T23682,
back to D+Space at T23683. Input SHA256
`bf6b4ffd479a89c76164ec1c08e764b72a4b30293fe9d81e0090b5dfb1e0d193`.
Only the approach direction can be compared with P165 on the same
build; P164 D+S on the old build is a separate jump control. Compare
wrist distances only if both actually take jump-state-1 at the same
phase and report their wrist coordinates. P164's prior edge subset
predicts #10, not #9, after the original linear-query normal check;
other newly visible edges cannot be ruled out.

**Added discriminator, before the new jump.** In P164 extract the
`nd-grip tick=` rows, not the coarser state-change rows. The grip anchor
jumps 3.9792 m in one tick from T23802 to T23803, then .6352 m in the
next tick. In ss-train-wreck, `done` reissues 36CF173D's same primary
door clip through F9654D3C, no locator, option 5 (phase) = 1. Sampling
the original door package with CrySirror's joint decoder shows **no**
change of its foreground hinge palette from 8.576 to 10.000 s:
quaternion [0, .7111061, 0, .7030847], translation zero. The phase jump
itself therefore predicts no sudden geometric offset from hinge motion.
Transporting P164 edge 10 via the original car track and local binding
(as in P165) predicts P0 [19.73429, −.42394, 5.74416] at 8.576 s and
[19.73426, −.42362, 5.74399] at 8.592 s. Compare P0/P1 separately from
grip s, since the player is still giving lateral input. This is a
prediction on held local geometry, not an observed PS3 edge.

**P166 observed, 09:31:59 JST** (dirty main 4e861bdb; P165 sources
and public release hash unchanged). Both P164 and P166 have 465
identical sorted route rows before 377.936 s. Both start
`shift-03-drake-jump-state-1` at 378.896 s and reissue the door at
380.816 s. Different approach keys as above, **not** an all-keys
A/B. T23802 recorded identical script-exit wrists
[19.443737, −.346638, 4.491900] and [19.491192, −.337791, 4.671310].
The first chosen 1314 edge changed #9 → #10 exactly as predicted,
distances 1.281538 / 1.418727 → .095381 / .101119 m. Both endpoint
errors < .000007 m through T23803. The first anchor step dropped
3.9792 → .0082 m (includes the .008 m shimmy step), **not** a
four-metre teleport of the rendered player. No errors/missing natives.

The *next* step T23804 still moves the grip .6355 m. The new
`idle-04-car-b` request arrives 380.832 s; this is a different
handoff, not further evidence for the unlocated door write. Root
step peaks at .4442 m T23806. T23967 Cross does not start a jump;
T24127 forward initiates a mantle onto the **door**. The final
`contact.json` body is still 1314, edge 10 with support 1314,
standable true. Three summit beats, **no roof**. The successful
door grab is not a passed roof or animation parity test.


### P167 · Chapter 1: replacement of a moving carrier is not an AP cut

**Before edits** (P165 code, P166 input). The first post-grab discontinuity
left is T23804. Door hinge and collision joint 0 of the B car have the
same sampled skin on both sides (root local T=0, R=identity, S=1
throughout both B-car clips). Actor AP is different: unblended
idle-04-car-b projected through placement, carrier and settled hinge
predicts grip #10 P0 [19.74638, −1.05719, 5.70081] vs observed
[19.74636, −1.05687, 5.70063]. Continuing shift-03-car-b at 8.592 s
predicts [19.73426, −.42362, 5.74399]. This locates the discontinuity
at the **parent animation replacement**, not a second change of edge.

- BCAS20097 ss-train-wreck +220EC sets 7CBD245A to .3. After +23B88
  shift-03-car-b, state 8FDB6DE2 lambda +143C8 at +22260 dispatches
  idle-04-car-b with locator origin-position-1 (option 7), that float
  (option 2), and .3 (option 4). 2DA900 writes +12/+20, respectively.
  Both clips are registered on bank E432B3AE, hierarchy 0E769314.
  160BEC selects two primary nodes when 2E82C0 returns more than one.
- Controlled two-entry PPU fixture, original ANIMs, actor dispatch
  162BA8 → 2DE078 → 2DCB18, actor update 162640 → 2DE900 → E5A28
  up to F4BB4. At old phase .8592/new 0 a zero-duration control
  immediately drops Y −8.06671 → −8.70069. With the authored .3,
  first Y stays −8.06671. 2DE550 → 2DCD40 advances **both** nodes;
  2EBCE0 mode 2 uses x²(3−2x). At 16 ms steps 1, 9, 10, 18, 19
  incoming weights .00823, .47002, .54993, .99533, 1; Y at 1/9/19
  −8.07164/−8.36395/−8.70291. Outgoing node pruned, no second wait.
  This tests the real routines on selected inputs, not a live PS3 trace.
- Mismatch: adapter.rs Stage::animate replaced the entire entry;
  ScriptAnimation::world_root presented only the incoming target, even
  though the script wait token and the active animation list differ.
  Restrict the AP change to the evidenced primary fixed-locator case;
  unlocated carriage children, player/NPC and palette logic stay separate.
  T23967 later upper-edge selection is a distinct question.

- Implementation: `Stage::animate` retains at most one outgoing fully
  active fixed-locator primary of a visible, bound SimpleActor; both
  actions must resolve to the same authored controller bank/hierarchy
  and same locator. `ScriptAnimation::{simple_entry,presented_root}`
  advance both samples, compose their APs at dispatch/update and release
  the old node at weight 1. Only the incoming script token can complete.
  This is not a full emulation of arbitrary layered animations.
- Reproducer: `python3 tools/replay_nd_simple_actor_transfer.py EBOOT.elf anim-train-wreck-climb.pak`.
  The installed test `installed_train_door_root_requires_a_located_simple_animation`
  checks original steps 0/1/9/18/19, AP and orientation against both
  supplied B-car clips, including a zero-time control. Focused tests
  13/13. Independent private release `30d2f9f47c5c`, main
  `4e861bdbeb98` + working edits, public executable `4450eeb75165`
  untouched. Empty profile, no checkpoint, headless/silent, 16 ms ticks,
  track `5b3730da8239`, 108 input events identical to P166 through
  T24311, eight subsequent ordinary controls for the next movement.

**Observed**: 473/473 route rows identical before 380.832 s, and
the same controlled edge 1314 #10. T23803→23804 its first endpoint
moves .634845 → .000365 m, its active anchor (including live shimmy)
.635496 → .008188 m. Across T23804…23825 max anchor step .63550 →
.05206 m, max player-root step .44418 (T23806) → .04946 m (T23816).
Neither branch changed world root on the same tick as the bad edge
write. Both solved anchors rejoin exactly at T23823. Project the old
run's per-tick door geometry out of the incoming car AP and back
through the two-node original AP above (thus controlling the other
hinge motion). Largest error across both endpoints and all 22 ticks
falls from .63541 to .00001331 m. This is a controlled AP comparison,
not obtained from a console gameplay trace.

The 25,160-tick run ends with summit beats 3, roof false and no script
errors or missing natives. Neutral Cross T23967 is still on the door.
W starts the mantle at 386.016 s; Cross at T24380 occurs **during**
`climb-onto-1-75m^idle`, with grip #10 still live through T24459.
A later W+Cross (T25012) instead starts a long jump away from the
upper car; `fall-death` at 401.648 s. This is a failed continuation
of an input sequence, not by itself a reason to modify a reach limit.

### P168 · Chapter 1: separate hanging reach from a standing approach

**Static audit, no behavior patch**. T23967 on the held door: project
the measured B-car edge #198 back through the carrier's idle AP.
From grip [19.22623, −1.11213, 4.13995] the nearest point is 2.833 m
away, ΔY 2.553, horizontal 1.227. It fails both adapter.rs
`leap_target` (up probe miss 2.14 > 1.6, max height 2.5, lateral .8)
and `aimed_ledge` (query 2.8). None of those numbers proves a bug:

- Native 59F7F0 → 597890, also 58E1F0 under a separate force flag.
  6974A4 reads `player-traversal-settings.bin`: DC59D8D3=2.3,
  AC6E6A19=.6, D05F8DD7=1.13. 597890 expands the search only on
  F406E5 or false from player +190C vtable D74738+ A4 (58F3A0).
  D735C → 527A2C → D7F30 checks actual action ownership. In a PPU
  fixture kind 1 and 2 return true, 12 false, 13 false except phases
  2 and 3, foreign owner true. 59C530 calls D78B0 with kind 1 for
  ledge-grab, then D720C. 596D50 separately selects 12/13. Single-edge
  isolated 506538 → 508030 query at the *supplied* grip rejects this
  edge at 2.3, accepts at 2.9; the active retail state and later tests
  are not observed. Do not globally expand the query.
- Ground is a different action. adapter.rs `targeted_ground_ledge`
  requires Ground, support and no grip, prior to a fresh Cross.
  6D70D4 / 6D6D68 use 378544 mask 0x24 and 6D6AC0 → 6D5D60 →
  6F3230 and a separate 6CCB08 clearance step. 6D46F0/6D4B40
  and 6CC6CC own notification, not the generic airborne grab.
  At T24528 P167 is idle at [18.861, −1.081, 4.205], speed 0 and
  yaw −1.328. Using the looping B AP, predicted #198 height 2.54,
  flat distance .846, facing cosine >.999; expect a *standing*
  targeted attempt there, not a new hanging radius.

Run the original `0x6CFE44` on this one-edge fixture, not the game
itself. The supplied edge is #198 (flags 40974, no links), as resolved
by 1292 in P166 T24311. PPU 2EB898 and 1CF54 carry it through the next
loop of idle-04-car-b at the measured P167 foot and rounded heading.
D813B8 / D81488 direct to 6D70D4 / 6D6D68; both reach the 6C5258 cast
at T24528. 6D5D60 → 6F3230 yields [18.039785, 1.459240, 4.408399].
The first 0.2 m sphere travels from [18.861, −.581, 4.205] by
[−.432976, 1.440240, .107113]. This matches the half-metre start,
.4 outward, .6 down geometry in `targeted_ground_ledge`, **not** proof
that its flat nearest-point projection agrees with the original aim
plane for all headings. A separate host check against the 718 nearby
triangles in that snapshot (carrier transformed as above) finds door
1314 triangle 3 at −1.081095, minimum clearance to B triangle 2134 of
.41046 m (> .2). This is not an original full-world hit trace. For
T25012 at the old heading both original paths return *before* this
cast in the same fixture. No snap, new collision filter or expanded
reach for this experiment.

**Ordinary run**. Same pinned working-tree build `30d2f9f47c5c`,
fresh data, no task start, no debug controls. P167 and P168 share
all 111 presses/holds/releases before T24528 and 481/481 logged route
rows before 392.432 s. From supported idle, neutral Cross T24528 now
selects #1292:198 at [18.040087, 1.459331, 4.408542] (0.35 mm from
the isolated estimate for this heading). `idle-climb-ledge-grab-close`
→ `climb-ledge-grab-mid-jump-close` → `ledge-grab-climb` at 392.944 s,
confirmed #198 at T24561. W T24690 starts the mantle at 395.024,
`rs-task-bench-climb-complete-1` enters `train-wreck-treadmill` at
397.200. This resolves only the **input** blockage in P167. No claim
that this is the only valid approach, or that the moving hand, legs
and entry pose have retail alignment.

- T25162 W + Cross launches from the roof, grabs A #1284:133 at
  403.088, then 403.104 `drake-ladder-react-add` with both car tracks
  (ss-train-wreck +14DC / +225C4). 405.216 sends pull-up 928AC7FC;
  405.248 `drake-climb-stumble` (+14E8 / +22AE4), 411.744
  `drake-pre-slide-stumble` (+1500 / +22E74), 415.744 both
  treadmill cars (+150C / +23234, +232A4), 415.760 camera 7454338C.
- T26385 W + Cross, 422.768 `rs-jump-to-cliff-1` (+2F64 / +381CC)
  and `drake-fall` (+35EFC), 432.112 `drake-hang-climb` (+36ACC),
  440.016 `movie-intro-flashback-flynn` (+36B3C). These refer to
  authored waits/steps, not original observed gameplay timestamps.
  `train_replay.rs::{record_summit,record_treadmill,plan}` and the
  source-backed checks in adapter.rs: summit 3/3, roof true,
  treadmill 5/5, playable true, checkpoint reloads 0, no reported
  script errors or missing native IDs. This is not Chapter 1 completion.
- Preserve the 125-row track `0f79bcc9d07d` separately from the
  historical to-museum route. From the repo root, using this build:

```sh
ND_VERIFY_TRAIN_ROUTE=first ND_TRACE_TRAIN_ROUTE=1 \
  "$PLAYER" play "$UNCHARTED2_ROOT" --headless --no-audio --frames 27600 \
  --input-track crates/crysirror-naughty-dog/tests/data/train-wreck-first-summit.json \
  --data-dir "$(mktemp -d)"
```

### P169 · Chapter 1: target a climb with the input plane, not perpendicular distance

**Audit before code.** P168 makes the jumps but #1284:133 at T25162
uses s=0 (the first endpoint). `adapter.rs::targeted_ground_ledge`
computes the closest point on a horizontal segment, independent of
aim. The installed 6CFE44 instead dispatches +8C on D813B8/D81488
to 6D70D4/6D6D68, then 6D6AC0 → 6D5D60 → 6F3230:

- +80 is 40 degrees (6C9B68), not 20 as for the bar. 6C4248
  intersects the edge line with the vertical plane along the
  controller's forward direction. For intersections off the end,
  use the pre-inset angle, then move inside by .1 of 3D span
  (cap .5 m). No inset for interior or exact endpoint hits.
- +84 is 2.5 m (6C9A5C). Only if the projected point is farther
  horizontally, 6D595C intersects the *segment* with that radius,
  checks forward angle and requires horizontal direction dot −n1
  > .5. 6D6C68 / 6D6CA4 independently reject points behind the
  actor and on the wrong side. The aperture isn't a second 40°
  check after the endpoint has moved.
- PPU fixture: input [14.063913,1.514394,5.078078], forward
  [.055602,0,−.998453]. Carry T25195's grip edge back to T25162
  using idle-04-car-a from 2EB898 / 1CF54. p0 agrees with the
  logged prelaunch point to .002 mm. 6D5D60 returns
  [14.460876,4.753325,4.642571], .1 along the edge: .03420 m
  inward, not the host p0. 6CCB08's first cast uses this target.
  Returning −1 (clear) from both 6C5258 calls isolates the later
  write: +124 retains the supplied query point but the 80-byte
  reference at +32 contains the new AP in translation +48. 6D46F0
  copies +32 via 292F4, 6D4B40 sends it to 2E4B5C. This is more
  than a different clearance sample. It is not a PS3 collision
  capture and doesn't resolve competition between candidate edges.
- Same single-edge check for the other launches, reusing the
  pre-door bench geometry from P160: 1329 #0 .9000 rather than 1.0
  (≈.149 m), 1324 #0 .1000 rather than 0 (≈.023 m), 1292 #198
  .852295 rather than .852237 (≈.16 mm, using full aim rather
  than P168's rounded forecast). Correcting the first jump could
  change the other inputs' position, so compare first divergence
  and rerun from title. Do not treat these errors as measurements
  of finger IK or use artificial end stops.

**P169 measured, not accepted.** Private release `169afb293089`,
16 focused tests passed. Same normal New Game and P168 input (125
events, `0f79bcc9d07d`); first 310 logged route events equal. The 5
candidate projections at T18575 agree with isolated original 6D5D60
within .00084 mm (`tools/replay_nd_ground_ledge_projection.py`).
#1329:0 s moves ~.149 m inward. The immediate quarter-turn onto #1
at T18608 → 18609 is gone. But at 298.704 s W now starts a bar swing;
at 312.768 s the following jump falls. At T27600 summit 0/3, no roof,
treadmill 0/5. Empty error and native lists and `route_verified=true`
only validate the earlier gate. Keep P168 as the last passing run,
not an excuse to undo the AP correction or retune the input.

### P170 · Chapter 1: first divergence before any bar/hold classification

**Audit before code.** T18575: `adapter.rs::targeted_ground_ledge`
ranks by horizontal distance. Bench D #1329:0 beats E #1331:2 by
3.905 mm (2.197046 vs 2.200951 m). Original BCAS20097 6CEB5C
registers 7 ToLedgeGrabClimb (D813B8 via 6CE674) and 6 in-place
(D81488 via 6CE6D4). 6F0A78 / 6F0D70 → 6CB9AC store aim/foot;
+94 6CFE44 iterates 24-byte refs, dispatching +8C 6D70D4 / 6D6D68.
6D6AC0 → 6D5D60 / 6F3230 finds the AP. After 6CCB08 clearance the
6D73CC fused score uses AP distance in 3D minus 5 × alignment of
the **horizontal** normalized direction with aim (DC14D8). Smaller
wins, strict comparison at 6CFF70–74; in-place has the same score
but rejects these candidates before the downward cast.

- Send the same five host refs together to original 6CFE44. Tap
  f1 at 6CFF6C (preserving the displaced instruction); 6C5258
  returns miss in this isolated harness. Results D0 −.884942,
  D1 −.778098, car B:117 100000, E2 −1.356014, E3 −1.350299;
  original selects E2. In-place rejects 5/5. Same result with
  closest-3D, closest-XZ, AP, p0 and p1 as the ref's query point.
- Independent geometry check, not a live PS3 world: map P158's
  1004 car triangles to this pose using B:117 (ten edge endpoints
  within .004 mm). For the closest-3D query point all four accepted
  edges clear both .2 m forward and .15 m downward radii in the
  relevant intervals (E2 minimum distances .578478 and .297824 m).
  4F6BD8 → 4F69D8 uses the query point, not AP; 4F6AE0 supplies
  10*t+.25 or 10.25 on miss, DC12EC requires ≥1.75. This does not
  establish original broadphase order, actual supplied query point,
  other controller wins or full world visibility. Isolate ranking;
  do not invent a new floor filter or change contact radius/input.


P170: use only that score in targeted_ground_ledge. Regression and
16 neighbouring checks pass. Private release 0c370c9a, same 125
inputs, 27,600 ticks, empty New Game profile. 10/10 isolated EBOOT
query/variant controls agree by edge and AP across P169 and P170.
First ground catch is now E:2 and stays there (no D0→1 yaw flip).
Not a route pass: 298.704 s enters swing, 312.640 fall-death,
314.624 reload, summit 0/3, treadmill 0/5, script errors empty.

### P171 · Chapter 1: supported overhang vs. overhead swing

**Static audit before code.** BCAS20097 59F7F0 → 5A06CC / 5A070C,
skill +1A00 installed via 57D13C → 5A9974 → 5A96C0, D74AD8+14 →
5AD4B4. After 5ACD88 stick and 5A8190 availability, 50BFBC can
supply the next overhead move (request 2). When it does not, only
class 4 requests 3 (5A2248 → 5A8D58, OverHeadSwing). 5ADC08 and
lazy 5ADB6C call 5AD9B0. A class 2 from 50BAC8 only upgrades to 4
for a free hang, with bit 0 clear. 507C00 uses 58DBC0 and 507860
→ 506F9C. CrySirror already has those body sweeps for hand landings,
but adapter.rs::is_bar → player.rs::step used only a horizontal
ray at −.9 m for the initial swing.

- T18670 and T18671: remap local PAT via E's own grip frame.
  Both feet miss. Sweep 0's **centre** intersects E triangle 39
  at t=.3081/.3082, whereas the −.9 m ray misses it. Replayed
  507860 (eight traces), 506F9C (hit fractions supplied), 5AD9B0
  and 5AD4B4 with original code, local grip, aligned stick, enabled
  skill, local sphere-query results and clear downstream probes.
  Even just that triangle returns braced → class 2 → request 0;
  the all-clear control returns free → 4 → 3. Old D:0 returns
  class 1 for both, so a free hang is necessary, not sufficient.
  This is not a live PS3 collision mask or timing measurement.
- Share only the proven clearance gate here. Do not replace the
  linked-span / same-face / next-bar candidate heuristics as if
  they were full 50A898 geometry; do not steer or adjust the AP.

- **Matched result.** Private release `7b70e038387e5fdf`, 19 scoped
  tests, owner ELF harness `tools/replay_nd_overhead_request.py`.
  New empty profile, identical 125 inputs (0f79bcc9d07d123e) from
  boot, 16 ms ticks. 152 player/task events and 63/63 grip traces
  match P170 through T18670. First change at T18671 (298.704 s):
  same [14.92, −11.05, 1.26] yaw −2.39, climb-up-lh instead of
  ledge-overhead-swing-enter. D:1 T18740, D:4 T18853, car C T19587,
  B T20340. No 312.640 fall-death or 314.624 reload. Window at
  334.464, roof 3/3, treadmill task 397.200, ladder shift 403.104,
  slide 412.864, active 416.864, cliff jump 425.920, scripted
  drake-hang-climb 435.264 (7.90 s). At the old fixed 27,600-frame
  cutoff treadmill beats 5/5, no checkpoint reload or script errors,
  but **treadmill_playable=false**: cutoff still inside that clip.
  This is not verification of the following movie on this build.

### P172 · Chapter 1: absent support-dependent grip blend

**Static audit before code.** There are two distinct questions: do the
feet have support (the pose), and is there room for an overhead swing
(the move)? A positive answer to the latter does not follow from a
negative answer to the former.

- BCAS20097 `player-force-hanging` 6730D4 via DBE40C → F504E2,
  15F480 → 15ECB0, priority 100, true through +9 **300 Hz** ticks.
  58DC10 (synchronous 58DBC0) and 593FC0 (queued 593F74) test this
  before two radius .1 foot sweeps, which require *both* contacts.
  507C00 still checks 507860 → 506F9C even when the flag is set.
  Our ss_player.rs recorded the flag but the physical controller
  never consumed it. The unmodified P171 replay enters rs-force-hang-1
  at 297.584 s. A region name alone is not proof of the on-screen pose.
- 5956C0 and 59F7F0 own F503FC+100; 595160 → 378544 bit 5 excludes
  ladder grips. 59FC28 / 59FDB0 select instance +36 (0 braced, 1
  suspended, 2 ladder). At a new grip 5B73E4 → 5B7400 dispatches
  +190C vtable D74738 +10 to 591494 (initial weight, zero velocity).
  59D8E0 → 59DA88 → D74738 +48 → 5906F8 → 3FFEC blends toward the
  current support state (rate 10); F3704 → 2D2BB8 stores info+80
  and its mirror +0. Isolated PPU execution of 591494 → 5906F8 with
  .016 s steps in both directions (60 each) matches the filter within
  1e−6. The 0→1 samples at ticks 1/10/30 are .011294/.473903/.951949.
- anim-player.bin ledge-grab 9890 → 20C94 → 6864C/CA99C reads
  info+76+4. Injured braced idle BA145DE1 and unbraced 2B33809C
  are different leaves, not a tint or a pose correction. 12A868
  selects 1CB360E4 for a ladder. climb-up-lh 4B190 / B78B0 similarly
  blends FEDC6B11 with F63FB454 and shimmy 21180 uses the same field.
  player.rs::Controller::finish never supplied these fields, so
  anim_tree.rs::set_inputs cleared them to zero for every frame.
- Scope: shared grip support and animation parameters only. The
  continuous +84/+88 offset channels, queued contact latency, exact
  scene masks, transitions without an active grip and finger-level
  contacts remain separate questions. At D:4 the old input chatters
  between right shuffle and idle (19 shuffle entries 301–311 s);
  this is not evidence of a faulty support blend.


**P172 result, 2026-12-13 11:27 JST.** SS force-hanging events now
reach the player on the authored clock. A common support test feeds
the graph's discrete posture and continuous branch weight. 24 focused
tests passed (including both directions of the installed idle blend,
ladder branch, body/feet clearance and timer). New Game, same 125-event
0f79bcc9d07d123e track at 16 ms, main 4e861bdb, private release
808f582bde0092ce7fc6d2e58b242265b25379fc75609c355dbd48ba32a8eabf:
at 115.984 s P171 injured braced idle/shuffle became hanging idle
and mirrored short strafe. Outside corner now 119.056 vs 120.064 s.
Bench task 259.552 s, summit 3/3, treadmill 397.200 s and 5/5 with no
treadmill reloads. The old cutoff at 441.600 s was premature: at
443.168 s this run enters movie-intro-flashback-flynn; still movie=true
at T28199 (451.184 s), no script errors or unknown natives. Headless,
no audio, temporary save, not a movie presentation or chapter parity
test. D edge 4 still has 19 right shuffle entries from 301 to 311 s.

### P173 · Free-hang root reference on a moving grip

**Static comparison first.** P172 now selects the free-hang leaves, but
`adapter.rs::clip_infos` records neither of their animated EB87513F
references. `player.rs::bar_grip_target` also demands a previous state
and checks only injured, braced shuffle/idle leaves. `Animator::present`
therefore omits the native edge weight and motion hold from P151 on the
same +9968/+99B0 states when they choose hanging clips. During movement,
`follow_grip` falls back to the dominant current clip's **initial** AP,
including at a stop where the outgoing pose is still dominant.

BCAS20097 2D4074 initializes graph +164 from anim-player.bin actor 1310
+40 (6FF8; info+24 starts at 1). 2E67C0 → 2E3610 snapshots the layer's
info and instance. 2D5C80 → 2E274C reads node+248 or +244 and 2E2718
reads +232. 2E01E8 → 2DF804 → 158288 runs branch lambdas (20C94,
20FE8, 21180), reading info+80. 2E1778 → 2E149C samples *each*
leaf at its phase, mirrors at 2EB898, then 2E13C4 blends children.
Grab uses info+24, both shimmies force the branch (byte 9 bit 0).
For these identity rotations, the target in the current grip frame
is minus the weighted reference. Align travel already belongs to the
edge parameter. This is distinct from setting a fixed hang height.

`tools/replay_nd_ledge_reference.py EBOOT.elf anim-player.bin proto.pak anim-proto-hurt.pak`:
72 isolated calls of original 2D5C80, owner's data only. 2E06E0
resolution supplied with controlled child selections, no console/world
state. The actual blend bytecode, AP channels, inversion and mirroring
agree with that relation to 1e-6 m, including a zero-gate control.
At weight 1 the left short strafe local x/y in metres is
−.088449/−2.225532 at phase zero, −.051021/−2.156118 at .25,
+.072184/−2.181985 at .5. Braced vs hanging idle y is −1.525051 vs
−2.247244. The latter 72.2 cm is a real clip distinction, **not**
a measurement of hand error. At mixed weight .473903 the native idle
target is y −1.867301, not either endpoint.

**Observed before edit.** New Game D #1329, T18725–18736: grip-local
y remains −2.22565 while the right strafe is advancing. T18736→18737
(299.760 s stop) local x goes from +.087676 to −.060314 m in one
tick with the outgoing clip still at .98. This measures the actor
root in a moving frame, not wrist or finger position. The independent
rapid request/release on D edge 4, exact movement duration selection,
and untraced long/higher blend nodes remain separate.

**Result.** In adapter.rs::clip_infos, retain the source AP channels.
In player.rs::Animator and bar_grip_target evaluate the current strafe
and idle APs in the outgoing/incoming layers, respecting the real stop
transition's phase latch. P173 private 9a92d41df53c (4e861bdb + local
changes), 24 focused tests including installed data. Same 0f79bcc9d07d
New Game, same 1329:1 and s=.13433729: T18736→18737 grip-local XYZ
step **149.57 → 0.41 mm**; local x +.030226→+.030496 m. This is not
a wrist/finger measurement. No save, camera or input correction.
P172 and P173 both record the same 287 state/task events and ticks,
bench 259.552, roof playable, summit 3/3, treadmill 397.200 and 5/5,
no treadmill reload, Flynn movie 443.168 still active T28199. No
missing natives or script errors. This is one input route. The 19
separate shuffle starts on edge 4 still occur on each run.

### P174 · Chapter 1, camera ownership and ordinary shuffle input

**Before editing.** On the same P173 New Game track, T18837–18965,
the pad remains (0,1) and car 1329 edge 4 is on camera rail 06BF4F1D.
In adapter.rs the Ground-only camera correction does not apply. The
ordinary hang takes a horizontal dot against the hidden orbit whose
yaw still changes during authored camera ownership. At T18867–69 its
value goes .498781 → .501550 → .490367. Both the reach gate and the
player.rs left/right branch use .5. Thus the animation starts and
immediately stops, 19 starts in the interval, although the stick
never changes. This is distinct from the legitimate end-of-edge
veto at s=.207986 (less than .105 m left), and from P173's pose.

**Original.** BCAS20097 59C078 stores the resolved grip AP relative to
the owner at F40700. 5A1300/5A1338 → D74738+1C → 591978 calls virtual +24
→ 5990F4, then saves setting A07886AE. The stick is read from +128/132
(Y down; E1BE0). 2932C / 29B6C resolve the AP; 378984 returns the
live edge direction. 59257C → 5801B0 uses the camera, 5923B4 projects
the AP and AP + .05 times the edge vector through 11F1D8. Compare
normalized screen direction with the stick and orient with AP X
(2B360). The 60°/45° cosine ramp divides by .707 before saturation,
then multiplies by analog magnitude. Type 2 591BC8 seeds +32 from
this setting with velocity +48 zero. 5A5C0C → 373150 updates at 30.
5A5F14 clamps to ±reach/.55, 5A62C8 compares .005 and the existing
.105000004 m veto. 5A62FC clears +32, not +48. 5A720C..5A722C
request left below −.05, right above +.05, otherwise retain state.

**Isolated check.** Run tools/replay_nd_ledge_input.py with the
owner's EBOOT.elf and --trace P173/live/run.log --start 18837 --end
18965. 36 independent orientations and inputs (max error .000011);
129 matched rail samples through original 5990F4. All 129 produce
positive strength .430..1 before reach tests. First 44 all +1,
including .83387 screen cosine at T18868. The separately executed
373150 and 5A62C8 block show four full-input ticks then zero yields
9 further right requests, 5 retain decisions, then hold. Inputs,
AP, resolved projection, valid grip, raw stick length as +1E88 and enabled controller supplied;
not a console capture. Special camera overrides, queued obstructed
sweeps, corner selection, vertical and jump aims are not proved here.

**P174 result.** 28 focused tests passed. Private release
14782e0c459322f82b43f48ec8a79c4a95d4ec8f7450a4b2f4a6a9f3b0204b89
from 4e861bdb plus working tree, same 125-action input from an empty
profile, 28,200 × 16 ms silent headless. First altered player transition:
T8300 let go; grab now at 133.008 vs 132.784 s, consistent with the
filtered tail. Climb-up still at 133.584. Stop at T18737 retains the
0.407 mm local change. D #1329:4, 301.3–307 s, enters shimmy right
**once**, not 19 times. 301.376 begins. At T18863 axis still +1 but
s=.207995 on .31154 m of edge with no linked continuation, remaining
.10355 < .105 m. 301.792 hold. Perch 328.080, next roof route 397.200,
jump 422.144, launch 425.920, climb 435.264, movie-intro-flashback-flynn
443.168. Summit 3/3, treadmill 5/5, no reloads or script errors. This is
not yet a motion audit. Public executable unchanged (4450eeb7).

### P175 · Injured shimmy strength, clock and planted-hand travel

**Static audit before P175.** The isolated +76=0 cases in P173 checked
AP sampling, not which strength or which phase the controller supplies
for a held stick. In P174 the first training climb's reported movement
pair is E300D199/E300D199 (walk-hurt, index 14 at anim-player.bin
54A8). In addition to the braced/free choice:

* D74928+10 → 5A5A78, 5A638C–5A63C0 writes abs(filtered and room-
  limited request +32) to info+76. +20FE8/21180 each have nested
  blend nodes (+69D10/69D28 for the right) which use that float.
  For walk-hurt this blends the braced hurt shuffle with the hurt
  strafe; free hang blends short with med-hurt, **not** long
  (+E7EB4/102FB4 select by instance+48). P174 uses the float to
  request a state only; info+76 stays zero.
* 59C3B8 and 591334 → 5912A0 → 1581BC/158288 use ACA9F5F7 and
  D6F2FB5E (+F7C/1220); at 14 these return 6A678A39/17A96B2D.
  58DF08 loads CD+28 × CD+36 for each into +296/+300 (1/1.0
  and 1/1.2 Hz). 5906F8 (59077C–5907B4) interpolates those rates by
  the clamped support filter, **not** by lateral strength, into
  info+88. +2100C/211A4 → 2DB580 (from-ups, DA6CA8) advances
  normalized phase by this rate × dt. +69FFC/6A55C auto-loop. In
  anim_state.rs only the five rope from-ups callbacks survive loading;
  player.rs::Animator::present instead uses the heaviest leaf's time,
  so even a fixed strength can play too fast. Replacing only the leaf
  would also make a changing strength change the clock unexpectedly.
* D74928+14 → 59CC48 (ordinary valid grip, not +4==3):
  59CD5C–59CDBC reads the active head (2E4804), combining BOTH
  channel deltas 76655CC5/EB87513F from 2E2840 via 1CF54 before the
  holder update. 2E4318 samples both phases through the same live
  tree. adapter.rs::follow_grip used heaviest-leaf align.x only.
  2D5C80 independently uses live inverse AP; do not add AP to the
  character twice. 2E2A5C holds the outgoing node on the stop edge;
  the old singleton match cannot retain the whole node after this blend.
* Isolated BCAS20097 checks, not a PS3 or input trace: 150 combinations
  of resolved hurt clips, direction, phase, support and strength at
  2D5C80 matched bilinear AP to 1.1e-7 m. Another 150 calls through
  2E4318, original phase lambda with from-ups pre-resolved to 2DB580,
  and 2E4804/2E2840/1CF54 produced the expected phase and channel sum.
  At free hang, strength 1, rightward phase 0→.0133333 the channels
  were −.012323/+ .012323 m horizontally, cancelling; at .5 they
  produced −.022673 m together. That cancellation is lost with align
  alone. These probes supply resolved leaves, rate, identity holder
  and ready data; they do not prove obstacle selection, IK, skinning,
  per-tick retail stick values, or any other movement family.

**P175 result — not a gameplay pass.** Private release
`694e165611f3b32aa20b7d60d16580179c247705d09f03408fba4de4e158da48`,
main 4e861bdb plus uncommitted working tree, original public executable
unchanged. 28 focused tests passed; 222 isolated sample rows. For
walk-/run-hurt the controller now feeds the strength and clock to the
real graph, and shimmy uses the combined channel delta. The compiled
test checks mirrored states, both low and full strength, phase .5,
motion cancellation on the first tick and an outgoing motion hold.

Same 28,200 tick `train-wreck-first-summit.json` as P174, fresh profile
from Title, silent/headless, no checkpoints inserted. First shimmy
115.984, first outside corner 119.248 (formerly 119.056), first jump
128.784; vertical pipe transfer 220.304, overhead catch 242.624, bench
259.584 (formerly 259.552). The first successful movie branch is not
a route-completion signal: `train_route_verified` comes from
train_replay.rs::Guard::observe checking cam-climb-zoom-1. Actual summit
**0/3**, treadmill **0/5**, no script errors or missing natives.
P175 did **not** reach the earlier D #1329:4 one-entry check. Keep
P174's outcome historical; do not ship P175 as a tested replacement.

### P176 · First departure at the moving window (diagnosis)

**Static/trace audit before editing.** At T17935 both builds start left
from #1292:117 s=.519028 m. T18007 held forward: P174 at .143034 m
still shimming, P175 at .104134 m already idle. These are *not* the
same world-space frame: rs-shift-02 first fired at 201.520 / 199.008;
edge p0 changed [16.753,-12.409,2.797] → [16.794,-12.357,2.994].
Both pull up 288.096, enter rs-perch-1 at 290.272, start running on
top at 291.696. Keys clear T18260–18574. P175 is idle at 293.392 with
zero applied travel at T18456. First support loss is around T18460,
well **before** the intended T18575 Cross. Fall state 295.648,
rs-fall-to-death-14 296.080, fall-death 296.112, reload 298.096.
Four bench entries in total including first arrival.

Original 542CAC → 5420E4 → 6C5258 probes parent registration via
a .4 m sphere; this does **not** prove a grounded landing. See the
platform-passengers audit. adapter.rs applies the prior support's
delta (~8425), then asks ground.rs::contact_at for a vertical point
hit (~9444). A center miss or different group clears its held owner
before player_support_under can use the sphere. Actual collision
geometry at the boundary and the original walking controller must
be distinguished before assigning cause or changing support.

**Independent outside corner discrepancy, not established as the
cause of this death.** Original 59F7F0 → 5405F4 on the ordinary
outside path builds 4A901F95/355F7872 (+84) with +88=2; fallback
+9C → 596D50 requests the *other* ledge-corner-begin action.
D74738+88 → 5A36E8 → 538AA0, 53A2D0 → 536F18 → 2E4B5C.
An isolated run of 5405F4 (entity bookkeeping stubbed), 535F88 and
29940 with identity grip produced the ±.3,0,.3 and ∓90° transforms.
BCAS20097 anim-player 17870/178B8/17900/17948 flags 46, tree primary
ledge-hang-corner-out-90-begin / ^idle. Isolated 2D5C80 and 2D6408
with resolved leaves, stock phase and a supplied AP return a final
left local target [−.0429,−2.1865,−.6440], not a braced idle offset.
adapter.rs::corner_pose fits only align to a fixed braced
[.046,−1.525,−.5] in the receiving frame, 66.15 cm different on Y
if the AP is level. T7542–43 and T8229–30 drop ~8 cm per tick after
the handoff. No live-console final action frame, collision choice,
timing or shoe-contact equivalence is claimed.

### P176 · Chapter 1: registration ≠ grounded, isolate the loss before editing

P175 (694e1656), empty profile, same menu inputs through boundary T18460.
The prior rider was entity 1292 (train-wreck-car-b-1), group 1. During
input step T18459 the avatar was stationary by stick, pre-fall speed 0,
[16.2178, −12.4328, 2.2729]. The vertical closest walkable surface
returned −16.499771. The registration helper in ground.rs first demanded
centerline agreement with the existing group, so it returned None before
querying 5420E4's equivalent sphere. The *later*, end-of-run contact snapshot
at 18461 ticks has a level (normal Y .999786) PAT 10h top #1142. The center
was 3.036 mm past the edge at that later time. It is **not** the distance
at the loss: adapter.rs::step samples the boundary *before* input; the
foreground moves in script_animations *after* the player. Inverting the last
two changes of idle-03-car-b with original 1CF54 places the distance on the
order of a tenth of a millimeter. Do not set a margin from either number.

**Separate, original standing contract.** 545F7C calls 542CAC (when
requested), 544E18, 5432C8 and then 545C38 at 545FF4. 545C38 reads
controller+256. If set, 545C94 calls 540DD0: 540E88–540ED4 builds three
queries; 540F24 → 6C5A10, filter 26, offsets +(0.20 + radius) Y,
displacement −0.70 Y, radii .15/.075/.0375 m. If clear, 545D20 calls
540C44 instead: 540D20 → 6C5258 with +.35 Y, −.40 Y, radius .10 m,
filter 282. The two are not interchangeable. A hit can preserve ground
contact if PAT bit 12 (Stairs) or normal Y > .707 and not PAT bit 7
(NoStand). 545D7C invokes a further controller sweep when no sensor
accepts. A rejected sensor does not establish that the player fell.
D720D8+8 → 4FE530, active +4 branch, calls 540A24 to read controller+256;
the true branch clears modifier+8 at 4FE5D0 before 4FCC30. The false
branch integrates velocity. 4FE338 → 540A24 also gates the downward step.
These are executable consumers, not a claim of a live PS3 trace.

    python3 tools/replay_nd_player_ground.py "$EBOOT_ELF"

Fifteen cases passed on BCAS20097. The isolated PPC harness intercepts
the cast calls, asserts the above dimensions/filters, supplies deterministic
results and observes the original writes. Each standing result index alone
can keep contact. No hit, NoStand, .7069 or .707 normal Y request fallback;
.7071 or Stairs succeeds. The actor's reset was checked in the enabled
4FE530 path for every accepted case. No Havok world, scene or exact modifier
schedule is emulated by this test. This is different from the older .40 m
parent query at 5420E4 and establishes no new snapping distance.

**P176, same input and actual support query.** Private diagnostic
`b3d5104a6be1d8651f3a950f5e45f9f61c1b923d83d5042fd8e0f0e14aea6332`.
With `ND_TRACE_GROUND_FROM=18225 ND_TRACE_NPC_SUPPORT=player
ND_CONTACT_RADIUS=1`, compare `nd-player-step` (before and after locomotion,
same parent transform) with `nd-player-exit` (same-step geometry, before
the animation advance), not an end-of-frame mesh snapshot. Clear input
does not imply no motion: on T18404 a residual .892 mm step took the
center ~.036 mm past the edge of #1142. T18405–58 have no new movement
relative to each tick's carried point. At T18459 the carried point was
~.041 mm out, just beyond the old projected-triangle tolerance (~.040 mm
at barycentric −1e−4 here). The center precheck no longer saw the top.
A further ~.063 mm of motion left [16.217752,−12.432754,2.2728837],
~.102 mm beyond the edge. The centerline instead saw the 1292:0 floor
4.067 m lower. These small distances are estimates from f32 traces.
The separate .40 m registration probe still hit 1292:1, PAT 0x10,
fraction .117164, normal Y .99965.

    python3 tools/replay_nd_player_ground.py "$EBOOT_ELF" --trace "$P176_LOG" --tick 18459

Use the **missed** step log. Supply the observed foot to the original
standing path; intersect its three generated sweeps independently against
the same-step exported solid triangles. At the common #1133/1142 lip,
the first contacts were at fractions .285709/.285711/.285714, all
PAT 0x10 with normal Y > .99996. Reinject those contacts at the cast
boundary: 545C38 retained +256, and the enabled 4FE530 zeroed vertical
speed. This tests the original **decision** with measured local inputs,
not retail scene timing, collision masks or console Havok hits.

**Independent parent evidence.** The same isolated harness exercises
F4B30 → 29AF4 (write actor+144+48 in the parent's frame) and 29B6C →
2971C → 39D338 (valid handle) → 1CF54 (compose). Four parent poses,
including returning to identity, preserved [7,5,8] local. CrySirror
carries by incremental world deltas and repins to the center hit while
available. This is a separate potential source of accumulated error;
it does not explain away the missing stance check.

### P177 · Chapter 1: existing rider, surface test before release

`ground.rs::carries_standing_player` first checks the existing carrier
via `player_registration_hit` and the existing bit-6 exclusion. Then it
checks the three 540DD0 standing casts in order, using the closest
surface per cast, and requires the first qualifying hit to belong to
the same carrier. `adapter.rs` consults it on a center miss / lower
floor for an already standing moving-group rider. Reuse at the end of
the step is only for the unchanged position, still grounded and still
with that owner. No global ground tolerance, edge offset, gravity or
height change; no new parent, jump, fall or landing acquisition by this
path. This is the bounded missing-contact repair, not a complete port
of the controller. 31 selected tests passed including the installed
fixtures and `standing_player_distinguishes_surface_support_from_parent_registration`
(overhang, larger query alone, other owner, disallowed surfaces).

The private release `95b07ce8051cebd5c410ec03d8498e769ce2f41ae93f3b033beabccbf498f912`
used the unchanged 125-action P175 input (0f79bcc9…), fresh data dir, no
sound, scripted clock 16 ms, Title → New Game with 28,200 updates.
T7150–18459: 11,310 logged boundaries identical to P175. On T18459 the
center was 4.067 m below the rider but both tests retained 1292:1.
All 117 consecutive updates T18459–18575 retained the carrier up to
the fresh W+Cross; 297.696 s ledge-grab-climb, 298.400 climb-up-lh,
328.080 perch. The idle drop is removed here. This does **not** restore
the route: T20697 (331.136 s) selects run-jump-long instead of P174's
run-climb-ledge-grab-close. Landing below, then fall-death at 342.064 s
and reload at 344.048. Summit 0/3, treadmill 0/5; no missing natives
or script errors. The earlier `train_route_verified` flag only checks
the first camera. Public executable unchanged (4450eeb7…).

### P178 · Static first: separate the launch check from the preceding step

At T20697 the held keys match, but the starting pose does not. P174
foot [14.086321,−6.319527,.849411] vs P177 [13.974148,−6.312391,.654161],
both after a scripted handoff and a ride on 1322:1. Do not attribute
this difference to a change in the clearance code.

`python3 tools/replay_nd_ground_ledge_projection.py "$ELF" --trace "$LOG"
--tick 20697 --clearance-edge 'Some(1324):0'` on each trace (enable
ND_TRACE_TASK_WINDOW covering the tick and ND_TRACE_GROUND_ACQUIRE=1).
The original 6D5D60 matched all six projections on both inputs. Isolate
1324 #0 on P177: AP [15.192455,−4.048695,.284782]. 6CFE44 → D813B8+8C
(6D70D4) or D81488+8C (6D6D68) → 6CCB08 → 6C5258 (return 6CCCA0)
both issued filter 474, radius .20, start [13.974148,−5.812391,.654161],
delta [.893859,1.163696,−.135428]. Both original selectors reject an
injected fraction 0 or .02, and accept −1 with the subsequent 4F6AC8
cast also clear. CrySirror `targeted_ground_ledge` reported t=0,
PAT 0x24, n=[−.250993,.039988,.967163]. This is evidence **against**
ignoring a zero hit. The isolated PPU result tests a supplied query
answer, not what a complete retail physics world would return.


**Upstream motion audit.** `idle-run-f`, ID E6BBF5A7, anim-player.bin
+8E70, custom object +1E188. In 63B840's active-state branch, 63BB98
reads the state, 63C2C4–63C2D0 selects 63BF10 for this ID, 63C074 calls
546230; 5462C4 → 546174 → 5461A8 → 545F7C → 545FC4 → 544E18. This is
a reachable retail branch, not an observed runtime PC trace. Controller
initialization at 541E44/541E78 sets +219=0 and +228=.5 m. +228 can
be overwritten (e.g., 530188/530CA8). The actual per-state radius and
the effect of all collision masks on the runtime actor need separate
confirmation.

`python3 tools/replay_nd_player_body.py "$ELF"` tests the paired-query
branch (F503FC+A4=0, controller+219=0). 544E18 calls 543A58 initially
at 545160, and again at 5452B4 after a supplied miss; 3A983C/3A7E18/
3AB7D8 construct spheres centered at Y+r and Y+1.8−r with radius r,
both first with zero delta and filter 26, then with the step and
filter 218. Reproduced with inputs r=.5 and .4. A separate isolated
544E18 test supplies a single lateral wall hit on the second query.
For the T20696 XZ step (+.024244,−.023954) a t=0 contact along the
observed T20697 normal produces (+.016891,+.004383), matching
horizontal tangent projection. Also tested a miss, t=.25 and .75.
This tests response, **not** whether this is the first surface the PPU
would have chosen. CrySirror `horizontal_head_step` only sweeps the
upper sphere; `move_character` then uses zero-width rays at .4 and
1.2 m, each extended .3 m. A low obstruction and a thin corner need
not produce the same result.

**T20697 surface identification, no new physics.** Stop P177 after
20,697 updates (end T20696, same track) with `ND_POSE_PROBE_DIR` and
`ND_CONTACT_RADIUS=2.5`; use `contact.json` and `nd-player-step` of
the continuing P177 route. The 1322:1 p0 in this export agrees with
the start of T20697 to <1 µm. Distinguish the exported root
[13.974976,−6.312301,.654808] from the clearance origin after carry.
For each step, convert the carried point + .5 m Y to seat coordinates
using its support matrix, then back into the exported frame.
The closest vertex [14.0148,−5.8189,.4976] belongs to **the supporting
seat** car-b-seat-a-1, body 1322, group 1 triangles 0/1, PAT 0x24,
not destination B. Distances to its shared corner at T20695/96/97
are .22313/.19192/.16186 m. At T20697 the normalized displacement
from that vertex to the center is [−.25099,.03999,.96716], matching
the actual hit; the launch delta points into it. The other three
overlaps (#6,7,9) separate for that delta (see
`crysirror-physics/src/shape_query.rs::sweep_ball_triangle`).
Distance to #9 is already .14292 m just after the preceding action
(T20507), .13899 m at T20684, .08336 m before this check. The upper
sphere is clear. These are distances to *this build's* collision, not
proof of the retail filter or an appropriate player correction.

    python3 tools/measure_nd_ledge_clearance.py "$RUN" "$CONTACT_JSON" "$PROJECTION_JSON" --previous 20507,20684,20695,20696

The projection JSON is the PPU harness output for this tick and
edge. The maximum shared endpoint discrepancy is 0.398 µm. The
center's Y offset is applied **before** the carrier transform. Adding
it afterwards changes the earlier #9 distance by 4.5 mm.

### P179 · Side perch: missing projected and attached action frame

**Static discriminator.** FG `train-wreck-climb-fg-ingame10.pak`
+12140 rs-perch-entrance-1 and +1CEB0 ap-ref-train-car-1 both have
parent +19320. Region tags +12434 supply 3C748AC6=`side` (711BE6C9),
`anim=drake-bench-side` and `ap-ref=ap-ref-train-car-1`. This is why
searching for the clip hash in ss-train-wreck.bin alone misses it.
Lambda +17448 at +2E50C compares that first tag to 3C748AC6; unequal,
branch +2E524 → +2E5A0. +2E5BC..+2E5D4 requests the **one-argument**
projected locator, not the other branch's normal locator. +2E608
waits for the player animation with option 7 set to this frame, 2
and 4 both .3 s.

`python3 tools/replay_nd_projected_locator.py "$ELF" "$SS_TRAIN" "$FG"`
checks these disc records and executes the original PPU math. 14BE48
uses the literal `player` if argument 2 is absent. 14BBC4 resolves the
spawner (7FA3C), binds its live parent virtual +C8 (29CCC), then
14BD3C..14BDD8 reads the frame and actor (F39E0 → 29B6C).
2B360 gives the rotated X axis by default, 1B1B8/2A204 give Y/Z
for selectors 1/2. Project actor minus origin onto *one* such axis,
add to origin and save (29940). No downward ray. Twelve controlled
PPU cases including a rotated frame agree to <1 µm. Lookup inputs
are supplied, not observed console values.

P177 `ss_misc.rs` used `World::locator` with no projection or binding.
P179 `ss.rs` now uses `spawner_locator`, requires a live subject,
and saves the projected displacement **once** on the moving frame.
`FrameBinding::resolve` composes that local displacement with the
live spawner rather than chasing the player. Normal marker bindings
retain identity local displacement. `update_ap_ref` continues to follow
the bound frame. Tests cover absent/explicit actor, axes, preservation
of orientation and a real bound moving passenger car with released
subject and lost owner. 34 filtered runtime tests passed, including
the installed package cases. No change to collision radii, zero hits
or launch checks.

**P179 real route.** Private release
`9ebb2675303684af651efc01e377ddf91882877f992fa5d5ad99d3df56468ee6`,
main 4e861bdb + local edits, public executable unchanged (4450eeb7…).
Same New Game input 0f79bcc9…, 16 ms, fresh profile. All 13,106 logged
boundaries T7150..20255 are identical to P177. At 324.064 s the trace
confirms process D98CB90A / 660021FC called get-spawner-locator-projected
with just 3EB15A63 before drake-bench-side. T20256 first difference:
[14.316,−8.668,.617] → [14.324,−8.667,.611]; do not use the already
written animation root as the original projection subject. At handoff
T20505 (328.064) [13.903,−6.387,.956] → [14.065,−6.364,1.074] as
the binding follows car B. The matched run measures projection **and**
binding, not their independent contributions.

T20697 (331.136) same input, same prior carrier 1322:1, pre-step
[14.117715,−6.345049,.770225]. The 1324:0 clearance no longer reports
the t=0 obstruction. P178's isolated test still matches all six
projections (six selector/cast cases unchanged). The live graph chooses
run-climb-ledge-grab-close instead of run-jump-long. 331.152 s seat A,
331.584 ledge-grab-climb, 332.880 rs-drake-window-bench-1 starts
drake-bench-window-break, drake-bench-window-seat-b and drake-bench-window
together. No change to collision or input to get this result.

The 28,200-update run then reached shift-03 at 372.240 s,
train-wreck-treadmill at 397.200, rs-task-bench-climb-complete-1
at 400.144, and movie-intro-flashback-flynn at 443.168. Window,
roof and treadmill playable flags true; summit 3/3 and treadmill 5/5,
treadmill checkpoint reloads 0; missing_natives {}, script_errors [].
This restores the **tested path** through the opening train and the
handoff to the flashback, not the remaining chapter or visual parity.

### P180 · Outside climbing corner: frame/phase audit, not rail selection

Repeat with the owner's ELF, anim-player.bin and proto.pak:
```
python3 tools/replay_nd_ledge_corner.py "$ELF" "$ANIM_PLAYER" "$PROTO" \
  --trace "$RUN_LOG" --ticks 7453 7536 8140 8223
```
The optional log is from ND_TRACE_GRIP=1, the same New Game track as
P179. This supplies **resolved** world edges, not an observed retail
link choice. Placement, phase, node layer and final skin are different
questions.

* 5A5A78, after neighbor selection at 5A6D90: 378850 / 37871C
  select the near endpoint, 378984 gives its tangent, 5A6E04 /
  5A7E24 choose direction. F503FC+100 hanging gives .3 m inward,
  vs .5 m braced for these inputs, both directions. The branch itself
  does not clip to mid-edge. Supplying the 22.18 cm edge 1292:348
  to this stage would even put the point past it. Which links were
  already consumed by 5072E4 cannot be inferred from the output. Do
  not replace all insets with .3 m. CrySirror corner_target instead
  uses min(.22, length/2), for an already chosen transition.
* 671DD8 registers setting 08FF6854 at F504DC, initial byte 1. 378CBC
  flattens n1. Under bit 2000 and setting on, 378E70 also projects
  that direction onto the surface n0 plane when their dot is negative.
  With T7536's receiving rail 1298:2, the returned forward axis is
  [.81175,−.09153,−.57679] instead of [.83147,0,−.55556]. Eight
  isolated PPU checks (4 resolved edges × both setting values);
  no claim either was the live console setting at this transition.
* 5A6E9C → 59AA48, 5A6EB4 → 509B90; 59F7F0 → 5A0218 → 59A990,
  5405F4 selects 4A901F95/355F7872 (+88=2). In the ordinary non-wall-
  rope case 538AA0 → 537658 sets +417 at 537818; 53A50C only zeroes
  for types 3/4. 53A2D0 takes the original grip 58CCB8, uses 535F88
  to transform it by (±.3,0,+.3) with ∓90° yaw, and writes the action
  frame +224. 539D28 → 59C078 publishes the real receiving grip
  (+48) while the action still has its own frame. On the active branch
  at 5398B0, 527EB8 gives state custom data (+276/+280=909302B6 for
  these entries); +408=.7. 539914 reads node phase; 5399E8 → E5A28
  blends the anchor over smoothstep(.7,1); 539E54 → 1BA18 corrects
  yaw by the change in bearing from the initial grip. When the state
  changes to ^idle, 539B48 passes +48 directly. Both sides tested at
  seven phases with an intentionally non-ideal receiving frame.
* 20 isolated 2D5C80 / 2D6408 results on the graph and clips from
  P175, default helper weights and a rotated, translated AP. Their
  transforms composed with the sampled clip AP reconstruct the action
  reference within 6e−7. This is not a full mixed-layer capture.
  In CrySirror corner_pose → fit_rail_motion uses align and a braced
  offset, while the first frame back in Hang receives no support
  because p.grip is still held by EdgeLeap during Controller::finish.
  Both P177 and P179 show the same ~.08 m/frame drop right after
  release. This is independent of the far later seat clearance check.

### P180 · Outside hanging turn: moving references and the return to shimmy

**Second static break, independent of which rail was picked.** In
anim-player.bin, +6A3AC/+68854 (right +6A388/+68830) enters the
outside action on 804 (.2 s, hold old phase). +C1A30 (right +C1574)
changes begin to settle on 80 (.2 s, smoothstep); +C1C98 (right
+C17C0) returns to ledge-grab on 200 (.4 s, curve 4). Unlike the
predicate, transition+32 is a destination phase: .04 here. 2E6E68
→ 2E6B20 → 2E67C0 → 2E3610 initializes +232/+236 independently
of the fade. +509A8/+50B44 and +50698/+50824 advance via from-ups
of the authored rate × dt × info[92] × instance[288]. 53A2D0 sets
+404=1, 536F18 publishes this at info+92. Applied for the ordinary
action and default +7284 instance[288]=1. Modified speed settings
(58E68C → 4608AC) or interrupted AFF4DDA1 are not verified.

For the next .2 s transition +6865C, 2E2A5C / 2E291C / 2E29BC
keep updating the preceding node's *weights*. 2E4D28 → 2E4C70 →
2E27A0 updates the newest reference; a surviving older node still
has its own. The new interrupted_settle probe in
tools/replay_nd_ledge_corner.py fixes phases, resolves the three
actual leaves, supplies a unit separation to identify AP ownership,
then runs the original 13 weight ticks and 2D6408. The preceding
corner's contribution is .970809, .510935, .044029, 0 at ticks
1/5/10/13, not zero on the next input. This isolates clocks and
targets; neither live PS3 grip choice nor exact scene phases are
supplied. P179 T7534/T8221 logged 96% settle then discarded that
node entirely on the next horizontal request.

**Runtime.** ground.rs::edge_binding uses the owning collision group,
not the whole carriage. adapter.rs::OutsideTurn keeps the departure,
prediction and receiver separate. follow_grip retains the outgoing
AP while the newest grip moves. player.rs::Animator::present uses
the audited clock and the nested tail. anim_state.rs reads the
destination phase. The first targeted test failed on the left begin
midpoint by .00263 m. 2EB898 → 2EB0F8 → 2EAE04 actually composes
each AP key with align *before* interpolating (2EB048) and undoing
the interpolated align. All 10 unmirrored phase controls agree within
3e−7 m under this order. The Rust regression checks both mirrors,
frozen source, .04 entry, consecutive lateral request, actual tilt
and relative binding. 37 targeted tests pass. Receiver selection
and inset in corner_target, controller bindings and input unchanged.

**P180 matched result.** Private d5a3d8d8b1f8f9ad4ec27ff535ed33864685ff49038d173540075fda8b31c6f9.
Same P179 input file/clock and blank profile. Through T7454 unchanged.
At both 1298:5→2 and 1292:349→348 the command, settle, grab and
shimmy entries changed from T7453/7490/7534/7535 and
8140/8177/8221/8222 to T7453/7484/7521/7522 and 8140/8171/8208/8209.
Max single-tick local root descent on the first 14 receiving grip
samples: .082253→.014152 m and .082243→.006821 m. Still a world
step at T7520; separate braced corners now rise too fast (see below).
Not accepted for all turns. Entered bench at 259.584 s, door
1314:10, treadmill, cinematic handoff and movie-intro-flashback-flynn
at 443.168 s. 28,200 ticks, summit 3/3, treadmill 5/5, no reloads,
script errors or missing natives. No claim of pixel or full pose parity.

### P181 · Located SimpleActor loop → shift, static audit

Rail 1298 belongs to trn-wrk-rail, below moving train-wreck-car-b-1
(6A05E564). P180 starts idle-00-car-b at 89.552 s, then replaces it
at 120.272 s. ss-train-wreck lambda +14158, call +21144 specifies
6F18B01D, speed 1, origin-position-1, .3 s blend in/out. ANIM +1BD838
is a 10 s loop, +1BEEF8 a finite 6.7 s shift. Both use bank E432B3AE,
hierarchy 0E769314. ScriptAnimation::full_fixed_ap rejected the loop
unconditionally as well as rejecting elapsed >= duration. Stage::animate
therefore lost the outgoing track even though simple_entry can sample
it across a wrap. The rail inherits this step through move_children.

Isolated original 162BA8 → 2DE078 → 2DCB18, 2DE550 → 2DCD40 →
2EBCE0, 162640 → 2DE900 → E5A28, stopped before F4BB4. With
the two original ANIMs and supplied outgoing phase .072, incoming
weights after 1/9/19 ticks are .00823/.47002/1. A separate .9984
phase crosses the wrap while fading. At the logged player location
[11.160,-22.690,.528] a zero fade predicts [.07556,-.00137,.05144] m
of carriage motion, whereas .3 s predicts .000006 m on entry. Actual
T7520 change [.066,-.016,.048] less the hard cut leaves
[-.00956,-.01463,-.00344] m, close to preceding [-.009,-.014,-.005].
These are matched inputs to isolated original functions, not a retail
playthrough. Preserve restrictions on NPCs and unrelated controllers.

**P181 matched result.** Private release
1332c71e50a18a3c156d31c142ba48f69b9392b4e4bdda44fa994d6ddab5e0c0;
public 4450eeb7 unchanged. ScriptAnimation::full_fixed_ap now lets an
authored looping outgoing clip keep its live clock while the finite
incoming shift fades in; preserve NPC and forced-loop exclusions.
37 focused tests passed, including the 30.72-second overlap and seam.
Same 125 inputs (0f79bcc9), New Game in a fresh profile, 28,200 × 16 ms.
First differing position T7520: [+66,−16,+48] → [−10,−15,−4] mm, an
83.16 → 18.47 mm world step next to 17.4 / 17.9 mm neighbors. No change
of rail sequence. Bench 259.584 s, window 332.880 s, shift-03 372.240 s,
door 380.816 s, roof 397.200 s, Flynn movie 443.168 s. Route true,
summit 3/3, treadmill 5/5, zero treadmill reloads, missing natives {},
script errors []. This says nothing about a later supported turn.

### P182 · Supported outside turn: static audit before changing the selector

Different failure, later on the same New Game track. At T12200, T12876
and T15351 the visible layer changes from braced hurt shuffle/strafe to
the **hanging** outside turn. From the last source sample to the lowest
sample through tick+94, P181 falls .641/.688/.640 m, then rises
.616/.639/.657 m (maximum Y from +67 through +94 minus minimum from
+60 through +77). This is not the carriage replacement at T7520. Exclude
T12610: ss-train-wreck +25874, actor CDE4B742 → 38026AF0, owns the
visible player from 198.816 s through shift-02-drake. Current adapter
also shadow-steps a separate ledge controller for this interval; this
is not a second independent player turn.

BCAS20097 59F7F0 reads the hanging byte F503FC+100 (not a ladder).
After 59A990 supplies the neighbor, 378E70 builds its frame. 58DBC0
tests the receiver if the departure was supported. 5405F4 takes
(departure hanging OR receiver hanging), not just direction and inside.
Isolated original 5405F4 × 8: either hanging selects 4A901F95/355F7872
on outside, neither returns false/null. Inside keeps 021D142B/7DD273CC.
**Mismatch:** adapter::corner_target always requests the first pair
for convex corners, even with two supported walls. player::STATES
does not include the alternate sequence. Don't infer live PS3 rail
choice, the enabled body set or sweep results from this function.

* False → 5A02B4..5A02E4, mask 8 left / 16 right, 190C virtual slot
  D74738+9C → 596D50 → 596B10: request 879F07C8 and states 73929BBA,
  7CF4C315, 45FED957 at +E0..EC. 5A5A04 → 5A524C → D72488+1A0
  (52B1FC) gives ledge-grab-handheld^corner-90-out, --mid, --end.
  Reference from 58CCB8 current grip: (+/−.5, 0, .5), yaw ∓90°.
  +DC mirror bits 1/2/4 left, zeros right.
* 58D5F4 → 158180 → 158288: exports of those names select the three
  instance+208/212/216 clip SIDs. With movement 11/14 the DC lambdas
  choose 0A2F212D/9B0670ED/A7EFA813 (-hurt). The original PPU samples
  from anim-proto-hurt.pak have periods .3/.4/.7 s; at the end of
  mid and start of end the reference is [.10551,1.44036,.56445] m,
  not the hanging ≈2.18 m vertical offset. At anim-player +9EC0,
  +9F08, +9F50 the trees and mirror lambdas read these fields. Edges
  +686C8/69F90/6A4F0 use .2 s, +6C84C/6C92C auto with zero blend.
* 5A3BA0 gives begin the predicted reference. In mid, +232 controls
  translation and slerp to the receiver, with t² descending and
  1−(1−t)² rising; 59C078/2E4D28 publish the receiver on exit from mid.
  The end controller keeps 45FED957 until phase > .2 on the normal
  uninterrupted path, not until the entire end clip has finished.
  5A5A04 and 5A4300 read the two initial rates 1.0 at E15FF8 and
  the adjacent selector. Early reversal (5911EC/5A4300) is separate,
  as are later contact loss, rail search and post-corner input.
* Repeat tools/replay_nd_ledge_corner.py as in P180: in addition to
  5405F4, this now executes the actual masks, 52B1FC on supplied
  frames, 18 movement/side/part leaf and mirror pairs, and 14 rising/
  falling mid-reference samples in 5A3DA8..5A3FC0. Original functions
  in isolation, not evidence of what the full PS3 game selected.

Installed train-wreck-car-b collision, rigid body reconstructed from
orbit-independent T8140, T12200, T12876, T15351 source endpoints and
normal, receiver probed in the **same source instant** at its logged
inset. Same 58DBC0-shaped tests against the carriage alone: 349→348
source hanging, receiver hanging; 110→104, 97→107, 220→153 each
source braced, receiver braced. Additional scenery can add hits but
not remove the measured ones. This test has no live script override;
compare the real selection and both early unsupported controls again.

**P182 implementation and matched New Game.** Inside and unsupported
turns keep their old requests. On an ordinary supported outside turn
OutsideTurn now keeps both references in the real collision binding,
the player selects 879F07C8, resolves the movement bank once for all
three parts and follows the original callbacks, cutover and outgoing
AP. No world-position constants or changes to the graph's neighbors.
Installed braced + hanging control sweeps, 18 installed movement leaves,
both directions and the phase/anchor tests passed (39 affected checks).

Private 31f60552190fc2b9 vs 1332c71e50a18a3c, same P181 menu input,
16 ms. P182 root samples match through T12201, including T7453 and
T8140. The three matched player events, not including the distinct
script-controlled event below, give the following **host** measures.
Down = previous sample Y minus minimum Y from turn log T through T+94.
Return = largest 16-ms root step in the first 26 updates after
the logged return to grip/normal shimmy. Entry/release steps and
downward excursion are different measurements.

| body 1292 edges | P181 / P182 T | down (m) | return (m) |
|---|---|---|---|
| 110 → 104 | 12200 / 12200 | .641 → .104 | .0882 → .0206 |
| 97 → 107 | 12876 / 12860 | .688 → .102 | .0944 → .0227 |
| 220 → 153 | 15351 / 15351 | .640 → .068 | .0509 → .0239 |

Logs show ledge-corner-begin → mid at T+18 → end at T+43 →
shimmy / shimmy / grab at T+53. The third event's largest **overall**
step through return+26 increased .0579 → .0592 m in the begin; this
is not a claim of uniform smoothing. The second shift starts 16 ticks
earlier; 2-hand-grab at 242.624 and bench at 259.584 s still run.
No missing AP on 344 samples through the benchmark. Rail search,
reversal, live console timing and finger/foot pose remain unverified.
P182 finished 28,200 ticks: route verified, 3 summit and 5 treadmill
beats, roof/window/treadmill playable, zero treadmill reloads,
missing_natives={}, script_errors=[], Flynn movie 443.168 s. This
does not certify end-to-end chapter parity.

### P183 · Shift from a shimmy to a directed player action: static audit

A different contact switch than P182. On P182 the shift-02 region
fires at 198.544 s. The player on 1292:97, ledge-shimmy-left,
jumps from (13.1832, -14.0426, -1.8114) at T12411 to
(13.5283, -13.9932, -1.5802) at T12412: .4182 m in one sample.
The same takeover was .4366 m at T12428 in P181. No sampled direction
reversal or change of rail is involved.

* Supplied ss-train-wreck.bin +2586C..+258E4: wait-animate on
  CDE4B742, 38026AF0 (shift-02-drake), rate 1, origin-position-1,
  option 9=2 and **2=.3, 4=.3**. 2DA900 maps 2,3,4 to request
  +12,+16,+20. 7C0FB8 defaults the omitted +16 to FLT_MAX. The
  player path 7C19B0 → 66FD00 → 67000C uses 670028 → 7BFA10 and
  670058 → 2E7C38 (pose .30, motion .30, type 1), not the
  SimpleActor curve, with the preceding node still live. This is
  not the zero-entry bottom-rail break or the outgoing wrist query.
* anim-player.bin +99B0/+9968 have the very same 44 flags as the
  +A778 P150 test, +BC90 (s_script-full-body-ap) is 1074. Both
  select the AP path in 2D6408. 59CC48 uses the **head** 2E4804,
  59C078 → 2E4D28 → 2E4C70 writes the head's AP, not its predecessor.
  2E4B5C queues the new locator. 2E7FC8 loops over the nodes, using
  2E2A5C for the weights, 2E4318 → 2E2BB4 to advance the phase and
  2E1778/2D5C80 for the live contribution. Do not apply another step
  of rail travel to the old node. Keep its bound frame, not its old
  world-space root or the new locator. See the P175 isolated
  two-component grip AP results for the four hurt shimmy leaves.
* adapter.rs::script_animations additionally retained a pipe node
  only for mode 4. For this mode 2 the pose was scaled but both
  play (before camera and regions) and script_animations (after SS)
  used the whole script position even at elapsed=0. The second pass
  must not mix a second time using the already mixed position.
* Separate shadow work, not another visible corner. At 201.504 s
  (P181 201.760), 2.944 s into this 4.333 s script, before traversal
  release, the host controller starts a braced turn. 5A524C →
  2E7F08 looks at the current primary node +108 and requires the
  request in +44/+48 via 2DF6F8 → 2DF508 *before* entering 2E5110.
  The original +BC90 has zero entries. In isolation on those data
  879F07C8 is rejected by the full gate. Left/right shimmy, grab and
  corner-end have the request (membership only, not a pass of the
  later predicate). Only gate the turn while a matching script owns
  that layer. No evidence for globally freezing motion or input.

Repeat P150 with optional `--player /path/to/anim-player.bin` for the
five original request controls plus the existing synthetic AP path.
This is section-level PPU evidence, not a live PS3 trace. Old shimmy
parameters after input reversal or interrupted ownership, exact contact
error, other transitions and hit testing are not established.

P183 result (pinned private release
`bb9f9cd4c7148c62b48c5fdcd722f9d8bd23dc751d577ed33e12582ea93c3b4c`,
HEAD 4e861bdb plus local changes). 40 selected tests passed, including
installed disc tests. P182/P183, identical empty-profile New Game input
`train-wreck-first-summit.json` at 16 ms, 28,200 ticks, unchanged public
executable. Only the 19 logged positions T12412..12430 differ (mm trace,
T7150..28199). Onset at 198.560 s went from 0.4182 to 0.0422 m; largest
step through entry 0.0522 m, through the whole script 0.0975 m.
The 201.504 s hidden corner no longer starts inside script ownership.
A request on release at 202.608 lasts a single tick before shuffle;
matching that boundary to retail remains open. Bench 259.584 s, later
handoff 328.064, window playable, summit 3/3, roof playable, treadmill
5/5, no treadmill reloads, Flynn movie task 443.168, empty missing
native and script error collections. Not a verdict on finger contact.

### P184 · Vertical terminal → grip: static audit before changing AP composition

* Four distinct P183 discontinuities at T8631, 18722, 19588 and 19803.
  Same actor, edge and arc distance to trace precision within each
  pair: 1292:297, 1329:0, 1327:2, 1322:1. Edge-local change about
  (-.105, -.722, 0) m after respectively climb-down-rh^idle,
  climb-up-lh^idle and two ledge-jump-end (short up) actions. The
  later change 1329:0→1 is separate. These are frame-boundary ticks,
  not the earlier state-change log timestamp.
* anim-player.bin +16A18/+169D0/+16820/+16868 via +B9184/+B8DE0/
  +B7BA8/+B7F68 have one automatic +9890 successor, 0x200, .4 s,
  entry .04. +9E78 via +6C734 has the explicit 2113723F request,
  .4 s 0x200 entry 0. 53C194 records 2/3 are ordinary +/- .5 m
  predictions under 58CCB8 → 535F88. 539590 (+5398B0..539B48) uses
  the selected custom object +276/280 and the actual receiving frame
  +48 on the change to settle; the main action's predicted frame is
  not the settle anchor. 596518 and 5A3BA0 → 59C078 → 2E4D28 bind
  the jump receiver +112. Its unsupported, non-swing path requests
  2113723F, type 4, .4 s via 2E7C38. That is not proof of the exact
  retail input, request phase or the support decision for these four
  host jumps. In particular, do not conflate the original request
  with the host's forced first hand and alternating step selection.
* Controlled BCAS20097 PPU sections: supply the resolved three terminal
  leaves and common receiver. 2E27D0 → 2D5C80 samples both channels;
  2E2A5C → 2D6408 on those nodes gives only .011219 new weight after
  16 ms. From old to first blended Y: −1.40375 → −1.41321,
  −1.43856 → −1.44763 and −1.42378 → −1.43302 m, eventually
  −2.24724 m free. 26 samples each, not a running-console trace.
* Host: adapter.rs takes the grip into EdgeLeap, only reinstates it
  after step, so the support-sensitive idle switches from braced to
  suspended on its second tick. This is allowed to change the incoming
  target but not to erase the old AP. clip_infos discarded all three
  references, bar_grip_target failed on that old layer and follow_grip
  used 100% of the new target. Animator::present also used a linear
  fade, Controller::step forced .15 s instead of requesting +6C734.
  Changing only the first support sample would move the jump, not
  repair the missing outgoing node. Preserve its bound frame until its
  actual weight expires, including an early change of the live rail.
  Old host approach (generic .9 s reach or fit_rail_motion),
  initial state selection, live leg support and first interrupt timing
  are separate questions. Measure neighboring steps, not just T8631.

P184 matched observations (first 20,100 ticks). Private release
`975cd8630e82cb2b6aceca0990bb80899b90d3fbafb8b02ad65ffb13aa33a490`.
40 selected tests passed. Same input as P183. The four individual
steps .7305/.7295/.7297/.7296 became .0124/.0091/.0333/.0332 m.
This is **not** the full transfer: one tick before each, first applying
the correct outgoing position still jumps .1294/.0970/.1001/.1000 m.
Observe a new .098 m step already at T8420. P184 exposed generic
approach endpoints incompatible with the outgoing reference. Preserve
that finding rather than counting only the four smaller steps.

A separate T18724 problem remains. Body 1329 edge 0 ends at s=1.4885457;
a zero-travel grip follows its successor when length contracts ~2.4e-7 m.
Free grip yaw now retains the old bound node through the change. The same
input now climbs sooner rather than first turning to shimmy; 84 ticks with
changed grip occupancy (42 present only in P183 and 42 only in P184). Both reach the short upward jump
at 312.144 s. Do not call this an identical state sequence or infer
the retail link decision from successful traversal.

P184 completion: 28,200 ticks, no script errors or unconnected natives.
Summit 3/3, roof and window playable, treadmill 5/5, zero treadmill
reloads, Flynn movie task 443.168, main release and source checks
unchanged. T25398 (406.368 s) still enters a different controller,
ledge-climb-up, and drops .776 instead of .695 m before rising .761 m.
This is a **worse** entry while the terminal is onscreen. It loses
its outgoing AP even though it retains .88 visual weight. Separate
pull-up audit pending; do not count this as a successful fix.

### P185 · Vertical approach: isolate the first newly exposed step

BCAS20097 539590 when +400 differs from 2E77B0, before setting +414,
calls 2E4D28 with the +48 physical receiver (539B48). On the other
path, +417 alone does NOT imply bearing correction: the ordinary
vertical records pass 539D9C..539E44 without 539E54. In the isolated
test turn the actual receiver away from the predicted frame (quaternion
0,.6,0,.8), .09 m sideways and -.1 m in depth. Additional samples
at .125 and .375 disambiguate the zero-start climb-up case: the
position fractions are **.15625 and .84375**, not .25/.75. Rotation
uses the same factors in the slerp. The old samples 0/.25/.5 did
not discriminate the two curves. Other three starts observed were
.6/.7/.4 for down, free up and free down. 5A3BA0 / 59C078 also
pass the physical +112 frame to the newly selected jump-end node.

anim-player.bin +B8330/B8B38, +B78E4/B70F8 and +6C0EC:
auto 0x80 → **type 2**, respectively .2/.2/.1 s, entry zero.
Using identical supplied receiving frames on two resolved non-looping
nodes, 2E27D0 → 2D5C80, 2E2A5C → 2D6408 in the installed retail
image give these reference values (not the output of the host):

| leaves | old end Y | new weight +16ms | blended Y +16ms | terminal Y |
|---|---:|---:|---:|---:|
| climb-down → --^idle | -1.187880 | .018176 | -1.188037 | -1.403749 |
| climb-up → --^idle | -1.668355 | .018176 | -1.668187 | -1.438556 |
| ledge-jump-up-short--mid → --end | -1.616664 | .068608 | -1.614937 | -1.423785 |

Adapter::step's Mode::Leap never uses these **incoming** nodes.
Climb falls through ledge_jump_pose (requires ledge-jump- prefix),
and short-up runs fit_rail_motion through the very end. Both use
edge_frame * -HANG_REACH (Y -1.525), and player::Animator::present
takes neither type 2 nor non-looping flags on entry. The next
Mode::Hang is therefore the first application of the true terminal
position, after it already contributed 100% of the visual pose.
Address incoming terminal contributions on the tracked receiver,
not unrelated starting-hand selection, changes to input timing, or
an invented landing trajectory. The custom/free selector while
travelling, launch phase, preceding movement and collision choice
are independently unresolved. Do not treat the supplied equal frames
as proving those initial conditions in a running retail console.

P185 first checks (private 9531e2de, unchanged input): at 8420, 8490,
8560, 8630, 18721, 19587, 19802, host world position distance in the
last pre-grip tick (mm, logged to 1 mm) changes 97.8 / 98.7 / 100.6 /
129.4 / 97 / 100.1 / 100 → 1 / 1 / 1 / 7.7 / 2 / 1.4 / 1.4.
At the next tick the four long handovers now move 12.4 / 9.1 / 33.3 /
34.3 mm. This is not the complete jump: the *start* of the two short
end blends has larger peaks of 90.1 and 65.8 mm at 19552 / 19768.
The old incoming target and fit_rail_motion still disagree at those
earlier samples. Also, the bench trigger moves 259.584 → 260.096 s and
the two vertical transitions nearby no longer change on the same tick.
Keep the launch, the mid-flight AP and the altered bench timing open.

### P186 · Pull-up selector and AP composition: static audit before edits

* Three separate physical jumps in the same P184 New Game, not a
  continuous ±76 cm oscillation. nd-grip ticks 20770→20771 (#1324:0),
  24128→24129 (#1314:10), 25398→25399 (#1284:7) change relative Y
  −2.213 → −1.452 m. At the last location there is a DISTINCT preceding
  step from −1.439 to −2.213 m. Don't conflate that with the scripted
  moving window transition at 20807.
* BCAS20097 D74A58 +4 → 595454 (5955AC requests 9D9E8E87 by way of
  586960), +C → 59D8E0: 59D940/44 reads byte F504FC and writes the
  instance +36 selector on each update via F3704 → 2D2BC0. +8 → 5906BC
  clears it **on exit**. Not the independently smoothed info +80.
  New probe `python3 tools/replay_nd_pullup.py EBOOT.elf anim-player.bin
  anim-proto-hurt.pak proto.pak` executes that prologue twice with
  opposite scratch state each time, plus the exit. 158288 interprets
  the supplied module's +9BA8/+21554 and +9BF0/+215C0 selectors for
  movement 0, 11, 14. Injured 11/14: suspended → C553B079 (2 s),
  braced → 1DCBDE93 (1.3 s), second part both 53FEE7FD (1.7 s). The
  original 2EB898 with the first two 16 ms samples gives −2.212550 /
  −2.189012 suspended, −1.441275 / −1.452461 braced. Taking the first
  suspended then the second braced predicts +0.760089 m.
* Our adapter.rs around 8633 acquires support in Hang/Leap, not Climb;
  player::Controller::finish sets instance +36 only when supplied, and
  anim_tree::Graph::set_inputs clears its scratch every tick. The first
  Climb step was entered from Hang: exactly one sample, then a reset to
  zero. Repair that lifetime, not the height or the foot-probe criteria.
* Separate previous-tick issue: follow_grip / Mode::Climb takes
  edge × AP(0)⁻¹ × align(t) of the new root only, even when previous
  poses still have 89% of the weight. Original 2E2A5C / 2D5C80 /
  2D6408 isolated with selected installed leaves, fixed previous phases,
  resolved channels and a common edge frame: 4 sets × 11 ticks. The
  previous vertical receiver (0x46), idle (0x44) and entering climb
  (0x04) combine in order. For a .4 s type-4 grip return (#1284:7)
  overlapped by a .15 s linear pull-up like the host's, the first pair
  of new weights is .011219/.106667. Per-node targets −1.438556 /
  −1.534164 / −2.212550 combine to −1.522074, not −2.212550. Carry the
  retained AP with its owner; don't mix an unrelated shimmy, missing
  channels or rotation solver into this evidence.
* These are isolated supplied conditions. Not proved: the actual PS3
  entry tick, F504FC at these edges, entry blend choice and clock,
  initiation, and the physical acceptance of that launch. A raw request
  from ledge-grab (+68710) points 9D9E8E87 at 546C6B2A (climb-up-rh);
  do not change the forced entry to that just because the ID matches.

P185 completed, before starting P186 (same input SHA 0f79bcc9,
private release 9531e2de5f865ba3e931ead258549f720bdbcad6b3597ae5a816350fe4e08b57,
main 4e861bdb). 40 selected checks; ordinary empty-profile New Game,
28,200 ticks. Handoff 328.064 s, both shift-03 events 372.240/380.816,
treadmill 397.200, Flynn 443.168. 3 summit and 5 treadmill beats,
no treadmill reloads, no missing natives or script errors. P186 baseline
repeats all three +0.76009 m relative-Y steps at exactly the same ticks,
and the separate preceding −0.77399 m step on #1284:7.

P186 candidate retains the support selector across both climb parts and
uses the existing grip-AP blender for the measured injured entry pairs,
including the independently bound receiver while present. This excludes
unknown, shimmy and outside-turn departures. The installed-wall-rope
fixture now checks the real leaves, both AP samples and progression to
the second part for both support values with no further foot query.

P186 matched replay, main 4e861bdb, private
8c856d5573d9d80e05269b97c981f5a112a7ed2dd510e667614707cbc3a61e99,
40 selected tests passed. The same 125 inputs (0f79bcc9), 16 ms per
tick. Root Y in current edge coordinates, last Hang / first two Climb
samples. This is **not** a hand error and not a live retail trace.

| tick of first Climb | grip | P185 (m) | P186 (m) |
|---:|---|---|---|
| 18008 | 1292:117 | -1.526 / -1.441 / -1.452 | -1.526 / -1.441 / -1.452 |
| 20770 | 1324:0 | -2.247 / -2.212 / -1.452 | -2.247 / -2.243 / -2.235 |
| 24128 | 1314:10 | -2.248 / -2.213 / -1.453 | -2.248 / -2.244 / -2.235 |
| 24691 | 1292:198 | -1.521 / -1.441 / -1.452 | -1.521 / -1.512 / -1.506 |
| 25398 | 1284:7 | -1.439 / -2.213 / -1.452 | -1.439 / -1.522 / -1.602 |

T25398 Y = -1.522072. The two-step ±.76 m pop is gone at all three
points. The remaining ~8 cm at that entry (predicted by the supplied
weights), the explicitly excluded shimmy and the launch decision are
not accepted. Window break now 332.592 s vs 332.880; 372.240/380.816 s
and 397.200 s roof start unchanged. The real input paired test **fails
later**: summit 3, roof true but treadmill 0, 6 checkpoint reloads and
no Flynn by 28,200. No missing natives or script errors. First fall
425.488 after rgn-fall-to-death-treadmill-1 at 425.456.

The original ss-train-wreck +1500/+22E74 pre-slide-stumble now starts
413.088 instead of 412.864; handoff 417.088 vs 416.864. At tick offset
+14 the next 38 recorded positions (26053..26090 vs 26067..26104)
and keys match exactly at log precision. D at 26105 now comes earlier
relative to control. Isolate this by moving only the five remaining
input edges +14, same binary (not a scripted event or physics change).
Do not count this as an unchanged-input pass.

P186 control (same binary 8c856d55, 28,200 ticks, fresh profile,
16 ms, no audio). No new action, quest jump, physics or threshold
change. All five last input edges moved exactly +14 ticks relative
to the prior absolute-time fixture. T26105/26149/26385/26386/27505
→ 26119/26163/26399/26400/27519. Reproduce the temporary track
(SHA-256 4b62a3bf6381d3dc819692ff70e646106d20f0b96be09cf9d35b86ff9dbf7041)
without modifying the earlier regression:

```sh
python3 -c 'import json,sys; t=json.load(sys.stdin); t[-5:]=[dict(r,frame=r["frame"]+14) for r in t[-5:]]; print(json.dumps(t,separators=(",",":")))' < crates/crysirror-naughty-dog/tests/data/train-wreck-first-summit.json > "$TMP/retimed.json"
```

This control passes train_route_verified, window/roof true, summit 3,
treadmill 5, treadmill reloads 0, missing_natives {}, script_errors [].
rs-jump-to-cliff-1 at 426.064 and movie-intro-flashback-flynn at
443.312 vs 425.920 and 443.168 P185. The trigger difference is **9**
ticks, not 14: even prior to the jump the 280 ticks preceding the
fresh input differed by up to 8.54 mm at boundary log precision.
Demonstrates playability and sensitivity to the old timed input,
not an exact trajectory match, no change to campaign acceptance.

### P187 · Upward rail transfer: static audit before edits

* P185/186 still carry a dominant clip through fit_rail_motion during
  takeoff and flight, then blend it with the receiving AP. In the
  train bench climb, this leaves the two early jumps recorded above
  on T19552 and T19768. Position at two different ticks on independently
  moving owners cannot establish the takeoff vector. Trace it directly.
* BCAS20097 59F7F0 → 5A16D0/5A265C/5A2D88 reads D74738+30 with
  mask 1; 598B58 builds the receiving frame with 378E70, 4FF8B4, 29D80.
  Crucially, 598A00 decides which constructor. With supplied straight-up
  receiver (identity source, +1.4 m), original code returns 1, not 0.
  That is 596F78 → 596814 → D748F8 +8 = 5A48DC → D72488 +1A4 =
  52CB1C; the other branch 596518 → 5A524C → +1A0 = 52B1FC
  alone is **not** evidence to play a single nearest takeoff.
* Original 52CB1C calls +1A0 four times and blends predictions (E5A28).
  In that supplied case, slots are up-short, up-long, up-right-short,
  up-right-long, distance blend .266667, angle blend 0 and predicted
  displacement (0,1.4,0), not the (0,1,0) of one 52B1FC call. 5A48DC
  initializes IDs +240..284, angle +232 and distance +236. +9DE8/+9E30
  use both weights through the installed +21D58/+21DC0 trees; +9E78
  uses +216 with a separate ladder branch. +21D7C/+21DE4 use
  player-lerp-anim-update-rate (2DB638), lerp (+10B8), from-ups. The
  current player::ledge_jump_parts substitutes a single triplet,
  forces .1 s, and doesn't populate those runtime fields.
* 5A4A04 loads F40700 (live grip) to compose the prediction.
  5A4A40 → F406E8 is the active grip's owner from 59C078, **not**
  an unconditional destination. During mid 5A3BA0 → 291F4(+112) →
  2978C(+32) rebinds the prediction to the receiver, preserving the
  world frame; then interpolates to it via the current phase. End
  updates 59C078 and publishes the receiver. Both classes share
  +10 = 5A3BA0. These are instrumented original functions/inputs,
  not a captured console run. First log both rail frames on the
  host's own tick, before inferring which path and before editing
  dispatch, blend clocks or geometry.

P187 diagnostic, main 4e861bdb, private
`dd85a21ff0c6402da9e7d6b1f2b61ddbf68e428d08ab34461d2b420946b441db`.
Original summit input 0f79bcc9, empty profile; nd-ledge-launch uses
host clock (one below the following grip boundary). Simultaneous
source-local targets and isolated original results for movement 14:

| host tick / rails | XYZ metres | reach / angle | begin / mid cycles per s | predicted XY |
|---|---|---|---|---|
|11941 #1292:95 → :110| .607581, 2.033320, −.358004 | .748104 / .369707 | 3.210098 / 4.099631 | .559535, 1.864480 |
|19510 #1329:4 → #1327:2| .039858, 1.673619, .039857 | .449396 / .030318 | 3.323227 / 4.064189 | .036122, 1.657853 |
|19725 #1327:2 → #1322:1| .283731, .993921, .086762 | .022417 / .354051 | 3.215316 / 4.525181 | .258870, .925603 |

All three from plain braced injured grip. All mirror mask 7, first
long terminal then two short terminals. Reproduce:
`python3 tools/replay_nd_ledge_jump.py EBOOT.elf anim-player.bin proto.pak`.
Eight supplied cases: the four host launch vectors (including
11676 during ongoing vertical fade) and four controls. Executes
52CB1C, linked selectors, 2E4318 phase and 2D5C80 samples, and checks
5A3DA8..5A3FC0 for supplied mid-actions. These are not console-observed
candidate choices. 11676 has another outgoing node, and 20255 has
hanging support; neither ownership path is established here. Keep
them separate. The baseline stretch and the missing weighted branch
are real; effect of the correction on discontinuity not yet measured.

### P188 · Supported upward selector, clock and moving references

Implementation limited to the verified plain injured braced grip, with
a fully resolved ordinary receiving frame and no pending facing turn.
The directional branch carries all twelve resolved SIDs, mask, weights
and prediction into the installed DC graph. The phase callbacks use
the native output period, not the largest child. Departure and
prediction follow the source joint. On the first mid tick preserve the
world action frame while rebinding that prediction, then evaluate the
existing asymmetric 5A3DA8 interpolation. End uses the receiving AP.
No added timing or contact thresholds. The single-triplet path still
exists for other sectors and unsupported transition contexts.

40 scoped runtime tests passed including installed real-clip checks:
both mirrored directions through +686A4, four begin/mid leaves, one
end, normalized callback periods and 2D5C80 phase-zero AP references.
Private release main 4e861bdb + local edits
`4741190efce48e6069accf8c1904392bb1ffac88b5c176bb6b9debaf2549b3f6`.
Matched 28,200-tick, 16 ms, empty-profile New Game control P186
follow14 (4b62a3bf…, no audio or rendering).

On the same input the first jump launched at 191.040 s in both
builds. P188 actually sampled the four mirrored leaves, phased to
mid 191.344, end 191.584, grab 192.208 (previous 191.360, 191.664,
192.384). The reported heading turned .38 → 1.96 by grab rather
than remaining at .38. In the seats the first and second regrips
moved from T19587/T19802 to T19577/T19791 respectively. The peak
Euclidean per-tick displacement in the first eight boundaries of
each **end** changed 9.01 → 8.49 cm and 6.58 → 4.60 cm. At **mid**
the corresponding peaks were 10.50 → 10.20 and 6.70 → 8.14 cm.
Not all decreases, and motion within those windows includes actual
travel, not just defects. First bench-c-slide 313.616 → 313.456 s,
side 324.064 and window 332.592 s unchanged. The separate 48.56 cm
step at T20256 on the script handover is unchanged (hanging, not
a supported launch).
From T20256 all 7,942 paired positional boundary samples agree to
logged precision with P186 follow14. Both reach 413.088 stumble,
417.088 release, 426.064 rs-jump-to-cliff-1, 443.312 Flynn.
Route verified, summit 3/3, treadmill 5/5, zero treadmill reloads,
missing_natives {}, script_errors []. Public 4450eeb7 unchanged.

### P189 · Mid auto predicate and outgoing reference (audit before edit)

* anim-player.bin +6BF30 begin → mid is zero-duration from phase 1.
  The next +6C0EC is a different edge: 80, .10 s, +CBDA4 → +E8A48
  mask 2 and **.90** lower phase. +6C734 is an explicit grip event,
  not another mid auto. P188 Animator::present waits for phase 1 in
  both autos, then holds the old pose at its terminal key.
* Run the P187 probe again. In the original 2E7FC8 (enabled, no
  command), 2E6C58 → 2DF6F8 → 2E3A50 → 2E00F8 → 2DFF58 →
  2DFD50 selects the installed single auto entry before the next
  phase/weight update. Supplied phases 0/.875/.899 reach 2E8080
  without changing state; .900/.920/.970/1 reach 2E6EB8 with +9E78
  and type 2. The earlier end-of-clip path remains for a tick that
  reaches 1 first. 2E4318 with the non-head argument at .90/.94/.97
  still advances all eight mid cases by the weighted rate, capped at
  1. No 04 hold. 5A3BA0 → 2E4D28 → 2E4C70 only writes the head AP.
  The predecessor therefore keeps its last action frame on the
  moving owner; its ANIM channels do not stop. This does not establish
  a PS3 frame number or the later explicit grip request's timing.
* Constrain the earlier gate to the already selected supported jump.
  A change in late mid timing cannot explain a discontinuity on the
  **first** mid frame. The side performance at 324.064 is separate.

**P189 matched validation.** On main 4e861bdb plus the local changes,
private release `2402cd5a4678ea3ed4feef1608ad81cb057b7a22168613246af11d9f4ef258de`;
public 4450eeb7 unchanged. All 40 selected runtime tests passed,
including the installed-clips case (old phase .9473032 before the
new state's first .016 s step). The isolated PPU probe above is
separate from the host replay. No original console trace is implied.

P188 and P189 used identical empty-profile New Game input
`crates/crysirror-naughty-dog/tests/data/train-wreck-first-summit-retimed.json`
(SHA-256 4b62a3bf…, exactly P186 follow14), 28,200 ticks at 16 ms,
headless, no audio. Tick is the logged boundary after the update;
peak is the largest root step in the first eight boundaries of the
ending action, computed from positions logged to 1 mm.

| launch | first end P188 → P189 | grab P188 → P189 | peak cm P188 → P189 |
|---|---|---|---|
| 11941 | 11976 → 11976 | 12015 → 12014 | 5.81 → 5.47 |
| 19510 | 19545 → 19544 | 19577 → 19576 | 8.49 → 8.01 |
| 19725 | 19759 → 19758 | 19791 → 19790 | 4.60 → 4.30 |

Bench C now slides at 313.440 instead of 313.456 s. Mid entry
peaks (14.50/10.20/8.14 cm) are unchanged; the 48.56 cm transition
onto the side seat at T20256 remains open. T20256..28199 inclusive: all
7,943 paired position samples match P188 at logged precision
(no position at T27709, with zeroes during the subsequent movie).
Both enter the window action at 332.592, stumble at 413.088,
release at 417.088, reach rs-jump-to-cliff-1 at 426.064 and switch
to movie-intro-flashback-flynn at 443.312 s. Route verified,
summit 3/3, treadmill 5/5, no treadmill reload, no missing natives
or script errors. This is one controlled route, not visual approval.
