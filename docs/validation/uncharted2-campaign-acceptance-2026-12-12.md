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

### P190 · Shared Cross and the moving side seat (audit before edit)

* T20255 physical Cross (space), stick [0,0], no direction, hanging
  on #1322:1. +17428 at ss-train-wreck.bin +2E4A4 calls
  35DF9F5C(1,4) then goes to 3F494411. P179 +17448's side branch at
  +2E608 uses the original projected frame with options 7, 2=.30,
  4=.30, **no** 9 (not the mode-2 shimmy or mode-4 pipe). Same
  324.064 s frame shows ordinary ledge-jump-begin over hanging
  idle (.16/.84) and then drake-bench-side for 4 s. T20255 actor
  [14.517,−8.578,.161] → T20256 [14.357,−8.666,.611], 48.56 cm.
* P150's 66FD00 → 67000C..67005C: 2E7B88(FFFF) removes pending
  commands, **not** the active head. In an isolated probe supplying
  +9890 active and 2E5110(F795F9F7, +686A4) pending, the original
  queue moves F795F9F7 to the retired area (+576), leaving active
  2113723F, sole request C16536EE. Both the grip and +9DE8 begin
  have 44 flags, +BC90 has 1074; in either case the old AP cannot
  be discarded at elapsed=0. Pose and motion are both linear .30 s.
  This alone does not order the PS3's script and gameplay jobs or
  prove whether a simultaneous jump was still queued on console.
* The host processes player input first, then SS; the earlier
  animation step has already replaced the visible grip state before
  script_animations reads it. Its existing traversal_entry paths
  capture pipe (4) or unbound shuffle (2) only. Mode 0 with a bound
  locator uses 100% script position in both passes even though the
  layer changes over .30 s. This is not evidence for a different
  locator, grip range or input.
* 35DF9F5C is pad-button-pressed?, script-funcs.bin +60 →
  +1F4/+5B4, calling pad-get-info (6EFFA5EC). This is one Cross
  delivered to two paths, not two independent inputs. P179's
  tools/replay_nd_projected_locator.py now checks the precise
  preceding event, mask and the .30/.30 values. With the same
  owner's ELF/HURT_PAK/CLIMB_PAK as P150, also run:

```sh
python3 tools/replay_nd_pipe_entry.py "$ELF" --player "$PLAYER_BIN" \
  --hurt "$HURT_PAK" --rail "$CLIMB_PAK" --proto "$PROTO_PAK"
```

  Use dc1.psarc anim-player.bin and actor27 proto.pak as for P187.
  The active-list probe seeds resolved leaves, supplied phases
  and independent identity carriers. 2E27D0 and 2D5C80 use the real
  references. 2E2A5C → 2E5010 → 2D6408 matches 100 sampled positions
  to <10 µm: 20 each from two hanging phases, one launch phase
  and two three-node cases (host .10 s and +686A4 .20 s inner fades).
  In both overlapping cases the third target is mixed over the
  **whole live result** of the first two, not just the heavier leaf.
  The outer weight at 0/16/288/304 ms is 0/.053333/.96/1.
* Since the host already performed its activation, use that active
  result and its own pose weights, evaluated once per update, as
  the outgoing controller. No new leap selection, activation order,
  collision, projected locator change, duration override or decision
  about console input priority. The old hanging launch itself
  (including its fitted target and .10 s inner blend) is not certified
  by these controlled probes.

**P190 matched verification.** Base f838310b, release SHA-256
`349188c98715da65089add5e744f50da9cbd12c6ce3b65538535a1bc4e6d7d5c`.
41 scoped tests including installed cases passed. Empty-profile New Game,
28,200 ticks × 16 ms headless without audio, exact checked-in
`tests/data/train-wreck-first-summit-retimed.json` from P189 (under
the engine crate). Compared with that release, the **only** different
boundary positions at logged precision are T20256–20274. At T20256 the
one-step displacement falls from 48.56 cm to 0.37 cm, not by freezing
the root: the retiring launch at (14.519, −8.579, 0.164) advances into
the moving AP. Peak over the following handoff is 9.11 cm at T20268.
All 19 traced roots reproduce the two-controller blend within 1.3 µm
before mm logging; positions coincide again at T20275. The window
(332.592 s), pre-slide (413.088), release (417.088), cliff trigger
(426.064) and Flynn movie (443.312) are unchanged. Summit 3/3,
treadmill 5/5, no treadmill reload, route verifier true, no script
errors or missing natives. This measures root continuity and subsequent
progression, not visual, hand, foot or whole-chapter parity.

### P191 · Positive mode-2 entries are still AP handoffs (audit before edit)

BCAS20097, the same empty-profile retimed New Game. Three **separate**
transitions, not the same anomaly moving between frames. The ordinary
spawner call is 14BF58/14C138, not P190's 14BBC4 projection.

| P190 boundary (16 ms, position trace at mm precision) | ss-train-wreck.bin | outgoing primary → full body, explicit seconds |
|---|---|---|
| T10717 (171.440 s), 80.25 cm | +13C68 / +1F9CC animate shift-01-drake, origin-position-1 | +16700 → +16868, 0.30/0.30 |
| T11677 (186.800), 34.15 cm | +1A228 / +39E88 wait-animate hurt-dyno-jump, ap-ref-train-car-1 | +16820 → +9890 → +9DE8, 0.20/0.30 |
| T20789 (332.592), 89.8 cm | +19AE8 / +38714 wait-animate drake-bench-window, same bound AP | +9BA8, 0.30/0.30 |

* Script time names the controller update; boundary is the displayed
  sample after it. The SS command decoder now checks register moves,
  arguments (7 frame, 9=2, 2 and 4) and call arities. Second shared
  Cross at +1A218/+39E44 calls 35DF9F5C(1,4), goes to 299758D9,
  +3264 → +73EC → +A07C → +D22C → +1211C → +1A228. The host launch
  was braced (#1292:94 → :95), not the hanging side seat.
* 7C0FB8 defaults +12 and +20 to zero, +16 to FLT_MAX. In all
  three requests +16 is omitted, so 670028 → 7BFA10 again takes
  +12. With 2E7B88/2E7C38, the supplied pending jump is retired
  without destroying the active primary; .20 enters as type 1 for
  both motion and pose. The +BC90 target and states above (1074,
  46, 44 and 04) all have bit 4: 2D6408 → 2D60F8. A non-AP run
  (+9188, flags zero, 2D5F04) is **not** that case.
* Re-run the two P190 probes with the same arguments including --hurt.
  2E27D0, 2D5C80, 2E2A5C, 2E5010, 2D6408 with installed channels
  match another 82 positions (<10 µm) including the case that
  still has three predecessors: mirrored terminal at phase 1,
  +B7BA8 type 4 .4 s, supplied short launch, then the directed
  action. 14 samples each with no launch, host .10 launch and
  installed .20 type-2 edge. Pull-up and first shift each have
  20 samples, the latter with the +B70F8 .20 type-2 transition
  in flight. Supplied phases, leaves and identity owners isolate
  weighting, not a measurement of a console actor or bindings.
* CrySirror already evaluates each live root in play (including
  follow_grip on #1324:0). Only the unbound shuffle, pipe and
  P190 hanging jump could carry them into a directed action.
  Extend the shared per-tick sample to the identified active stacks;
  never carry over an old camera-adjusted value or reuse a different
  controller's motion. This does not certify underlying launch fits,
  vertical timing, the moving support's sampling order or IK.
* The much larger steps at +23C3C (shift-03-drake) and +35EFC
  (drake-fall) have no explicit entry time. They are not evidence
  of a missing positive script fade. Keep them separate. Do not
  infer a new blend value from observed travel.

**P191 matched verification.** Base f838310b, private desktop release
SHA-256 dd6120e369aa51f4563e2cb3c36bb81557143062f0bf3d094ae70c6b5d6db511.
42 focused tests passed, including installed-data paths. Same empty
profile New Game, 28,200 ticks at 16 ms, no audio, no video capture,
same retimed input as P190. At mm precision these are the **only**
changed root samples relative to P190:

| Entry | Changed boundaries | First step before → after | Largest step through return | First identical again |
| --- | --- | --- | --- | --- |
| First shift | 10717–10735 | 80.25 → 2.52 cm | 10.86 cm | 10736 |
| Braced jump | 11677–11689 | 34.15 → 0.62 cm | 3.11 cm | 11690 |
| Pull through window | 20789–20807 | 89.82 → 2.45 cm | 10.91 cm | 20808 |

All 51 raw traced roots agree with the interpolated old and new
targets within 1.5 µm. The T20256 seat entry stays at 0.37 cm.
Pre-slide 413.088 s, release 417.088, cliff region 426.064 and Flynn
movie 443.312 remain reached. Summit 3/3 and treadmill 5/5, route
verifier true, no treadmill reload, no script errors or missing
natives. This is not an acceptance of the underlying controller,
rendered body placement, uninterrupted manual play or PS3 parity.

### P192 · Ground run to directed action (audit before edit)

* P190, same retimed profile and 16 ms clock. Unlike the hanging
  cases, at 413.088 s the player is already in run since 410.640 and
  the earlier action has released at 412.272. The ordinary walk took
  (14.422, 4.886, 3.038) to (14.421, 4.886, 3.009) at T25819,
  with a floor hit at 4.891 on car #1284. The region launches a new
  camera and three simultaneous actions. The very next boundary
  (15.225, 4.916, 3.238) is an **82.81 cm** step to the full new AP.
  Not a new grip, distinct from the later zero-entry cliff action.
* Installed fg +A550 `regionshape-3578` and +1AB00
  `train-car-a-pos-1` both parent to +191C0 (car A, not B).
  ss-train-wreck +146D8 → +22E74 calls wait-animate on the player
  with the spawner locator in 7, .30 in 2 and 4, no 9. Thus mode 0,
  14BF58 bound frame, and the same 670028/7BFA10 .30 motion as pose.
  Re-run both P190 owner-supplied data commands. The extra call and
  parent checks are in replay_nd_projected_locator.py.
* BCAS20097 52AE9C uses actor +90h, layer 7339D08C. The old node is
  anim-player.bin +9188 (`run`, flags 0), **not** a second AP.
  2E7FC8 clears prior deltas via 2E27D0. 2E4318 → 2E1778 samples the
  previous and current phases. 2D6408 → 2D5F04 → 2E2840 reads
  align (76655CC5); 1CF54 composes this relative motion in the
  actor's axes. +BC90 is still 1074 → 2D60F8. E5A28 blends the
  resulting world targets. 2D6B60 returns the local difference,
  not a second absolute displacement to apply to the moved actor.
* replay_nd_pipe_entry.py supplies the resolved leaf from
  anim-proto-hurt.pak +97358 and directed clip from
  anim-train-wreck-climb.pak +1BDAF8. At phases 0, .425 and .84
  feed one nonzero heading back through 20 consecutive steps each.
  Check the original walk delta against independent 2EB898 channel
  samples, then the world target and the controller's local result
  (<2 µm) and shortest yaw arc (<0.4 µrad). These controls bypass
  resource validation and marker dispatch. The old leaf advances
  2.24–4.99 cm over these inputs, **not** a constant 1.85 m/s. They
  do not resolve full live graph selection, carrier time, unmodified
  retail phase, contact correction, body presentation or camera.
* The host has the sampled align pair in player::Animator::root, but
  adapter::script_animations and the pre-SS camera pass ignore it
  in this transition. Use just this pure old motion at the current
  carried actor before the ordinary walk. Do not add it to that step,
  replace unrelated collision, change normal locomotion, snap any
  transform to match a trace, or override the destination lifetime.

**Independent camera control (P193 audit).** No gameplay adjustment
to either zero-entry action. +14968 → +23A60 and +19078 → +35D74
request camera-enable(self, animated, 0, …) next to the corresponding
wait-animate +23C3C and +35EFC on origin-position-1. Compare 14C908,
356770 and ss.rs::camera-enable → Stage::animated_camera. The brief
“camera release None” log by itself says nothing about the final
shot. The stage logger filtered out “animated camera owner”.
In actor27 anim-train-wreck-climb.pak, +1BDEB8 and +1BE378 both
contain 306C3455 and EB87513F. With identity custom frame, zero phase
and one +BC90 primary installed as in the P190 fixture, 2D5C80 and
2D6408 yield (16.13816, −1.40345, 0.07058) and
(13.23477, 4.72185, −1.93327). These match P190 T23267 and T26631
at the logged precision. 2EB898 camera samples composed via 1CF54
at those roots predict eyes (22.44055, −6.53201, 1.44473) and
(4.37921, 6.15393, −6.53372), both with 35 mm channels. This does
not give the last interactive root, live frame timing or display.
Use optional ND_TRACE_DIRECTED_CAMERA=1 to compare actual controller,
action producer and the submitted view to CameraClip::shot_at on
entry. It does not install a camera or run an extra update.

**P192 matched result.** On f838310b plus local changes the debug and
release scoped runtime suites each pass 44 tests. Both isolated probes
above reproduce the pre-edit output. Private desktop release
1831eababe0c99bf35013c1f6e85951aba41359ebfb3df8aeb52511b0973d272,
fresh New Game, 28,200 silent headless updates at 16 ms, same
train-wreck-first-summit-retimed.json and guards as P191. At T25820
the first world step is 3.206 cm instead of 82.808 cm. At elapsed
zero the prior target (14.42042, 4.88594, 3.00614) wins; at +16 ms
its own advancing target (14.41637, 4.88594, 2.97427) is mixed
with (15.22545, 4.91574, 3.23809). The 19 sampled roots match the
two-source calculation within 0.8 µm at trace precision. The largest
single step here is 12.606 cm at T25825, not a hard cap. The rounded
boundary samples differ from P191 over T25820–25838 and first rejoin
at T25839. Control release is still at 417.088 s, but subsequent
movement is **not** identical. While the directed action still owns
the root, the underlying proposed walk first differs at T25862
(0.027 mm). T26070 starts the release step at the same (15.798287,
4.4543843, 3.9983788) but finishes 0.0043 mm apart. Following
treadmill steps diverge up to 0.2114 m at T26598. The cliff trigger
moves 426.064 → 426.096 s and the Flynn movie task 443.312 → 443.344 s
(+2 ticks). Do not infer why the console would choose either timing.
Summit 3/3, roof playable, treadmill 5/5, no treadmill reload, no
missing natives or script errors; route verifier true, not parity.

**P193 matched camera controls, no gameplay edit.** At both +16 and
+32 ms the directed-camera owner equals the action producer for
shift-03-drake (372.240) and drake-fall (426.096). At those same
phases, supply the resolved leaves to 2D5C80/2D6408 and compose
2EB898 channel 306C3455 via 1CF54 as above. The four unmodified
clip eyes in the host match within 0.005 mm and forward vector norm
error 0.000001. They are not necessarily the submitted view.
At 372.256 / 372.272 the submitted eye differs by 24.66 / 24.51 mm.
CameraAnimation 27F169E6 began 335.472. For the 40 s loop in
camera-train-wreck.pak +561F8, sample the original channel at
phase (now − 335.472) / 40, project its translation change into
the first sample's frame and apply the shot axes as in animate_camera.
The offset accounts for both eye differences within 0.001 mm.
The next wait-animate (+149C8 → +23CAC, no positive entry) cuts
the shot too: old 3.296 and new 0 s roots (17.765, −2.946, 0.271)
and (18.050, −2.971, 0.267) reproduce T23473/4 in the single-node
probe. The old 3.300 s terminal differs from the incoming root too.
At 426.112 / 426.128 the final eye is 28.97 / 23.39 mm from the
clip; 7454338C alone as a full-strength offset does not explain it.
Do not change the blend, suppress the modifier, or call this a missing
camera simply because the immediately prior rail was released.
Neither the retail final composite nor the display has been verified.

### P194 · Injured pull-up, knee → top (audit before edit)

* On the retimed New Game route the first three interactive rises keep
  their grip owner, edge and arc position. P191 boundaries: T18209
  (#1292:117, run) moves 21.34 cm, T24373 (#1314:10, idle) 20.63 cm and
  T24892 (#1292:198, run) 21.48 cm. The pose already shows 92/8 or
  84/16 old/new plus a partial or additive overlay. In contrast the
  root goes straight from the terminal knee to the unweighted incoming
  target. At T25643 (#1284:7) the same state names are visible but
  drake-climb-stumble already owns the actor. Keep it as a control.
* BCAS20097 anim-player.bin +9BF0, +9CC8, +9D10 have AP bit 4. Exit
  edges +6AF4C and +6AF70 request idle/run with .10/.20 s and motion
  -1. +215C0 selects the injured knee leaf, 53FEE7FD (hurt +96558,
  1.7 s). With the injured unarmed instance +216FC and +21898 take
  the original selectors (158288) and left branches past five/seven
  overlays: 2E149C skips the other AP when byte +9 has bit 2 set.
  This resolves +13F1A4/+13F238 to the knee-to-idle/run leaves in
  proto.pak (+7CFA10, +7CFA90).
* Reproduce: python3 tools/replay_nd_pullup.py EBOOT.elf
  anim-player.bin anim-proto-hurt.pak proto.pak (owner files).
  In addition to the 44 earlier isolated samples, supply a common
  moving grip frame, the terminal old pose and the above transitions
  to 2E2A5C → 2D5C80 → 2D6408: 22 samples at 16 ms including both
  endpoints. First run target (0.00396136, 0, 0.15351644), idle
  (0.01209002, 0, 0.14005473), instead of full incoming. These are
  local points in a supplied frame. This is not a live console trace,
  proof of the original timing of the request, a hand/foot solve or
  evidence for other movement sets.
* CrySirror player::Controller already requests the installed edges
  and advances the pose. But clip_infos discarded those three live
  references; the Mode::Climb caller admitted only ledge-climb-up,
  so follow_grip used only the new root. Limit the existing shared
  grip solve to the audited terminal injured pair outside script
  ownership. Do not alter animation clocks, selection, carry or floor.

**P194 pre-integration correction.** The installed fixture initially
omitted both top-state trees from its wanted set, leaving only an
additive incoming track. More importantly Animator::present marked
the outgoing 1.816 s knee as looping despite its installed ANIM flags
being zero. Run the same resolved fixture through the non-head
2E4318 update (marker delivery bypassed) for all 18 still-weighted
outgoing ticks. The phase stays 1, the AP stays at the terminal key.
Keep this one-shot non-looping in presentation too, without changing
the controller's exit clock. Include the complete top-state leaves in
the installed test rather than weakening the two-full-layer check.

### P194 results and P193 camera cross-check

* Private release `82b59a10aaaa4d2afb07d0b71476fdae7139212ac1bf7ce4065e442886cdc2a5`
  on f838310b + local changes. 44 targeted checks passed in each of
  debug/release including installed data. Same fresh New Game, 28,200
  ticks, 16 ms, headless/no audio, same retimed fixture SHA-256
  `4b62a3bf6381d3dc819692ff70e646106d20f0b96be09cf9d35b86ff9dbf7041`.
  Relative to P192 only T18209–20, T24373–78 and T24892–24903
  change in sampled root/grip traces (30 ticks; same event sequence,
  12,119 grip samples). First steps in cm, full precision root trace:
  21.32 → 1.58 (peak 4.99), 20.57 → 3.31 (3.31), 21.46 → 1.73 (4.87).
  Incoming AP residuals at the first two ticks drop from 131–199 mm
  to 0.13–1.53 mm. Grip IDs/arc coordinates unchanged. The scripted
  fourth boundary at T25643 stays identical, not a new AP solve.
  Summit 3/3, roof and treadmill 5/5, no checkpoint reload, missing
  native or script error. Cliff trigger 426.096 s, Flynn 443.344 s.
  This does not certify all visuals, IK or the following chapter.
* P193 control: at 426.112/426.128 s both camera shake contributors
  matter. 27F169E6 (camera-train-wreck-exterior-small, 335.472,
  40 s period) and 7454338C (417.104, 190/30 s) correspond to
  +16568 → +2ADC8 and +14768 → +2315C. The +35F38 single-argument
  disable is ignored at 1422E0. Using both from camera-train-wreck.pak
  +561F8/+561B8 explains the host eye's 28.97/23.39 mm difference
  from raw within 0.0005 mm; forward/up residuals below 1e-6. Not a
  live original camera composite. No camera change.
* A different 26.86 cm rise at T25010→11 is on foot, not the knee
  transition: owner 1292:1 → 0, highest hit 1333 (PAT16) Y=1.33521 →
  108 (PAT13) Y=1.60383. Initial overlaps at 108/115 prevent the
  isolated 540DD0 three-radius fixture from proving the original
  collision recovery. Do not modify the floor or masks by inference.

### P195 · Targeted ascent: air target versus first supported grip (pre-edit)

* P194 on the same route: #1331:2 and #1324:0 acquire a grip at
  T18608/T20726. Local (Y,Z) is approximately (−1.733,0), then
  (−1.777,−0.198) one tick later on the same edge and arc. First
  visible catch leaf in the log is the braced injured one. Controls
  T24561 #1292:198 and T25195 #1284:139 remain braced. In all four
  cases the close/far midjump leaf starts .256 s before the request,
  past its 6/30 s last key. These are CrySirror timestamps.
* Original BCAS20097 D813B8 / D81488: +10 6D46F0 → +A8 6D4B40
  supplies B52BD0 (jump-up-2-75m) at +292 for both midjumps. +0
  6CA598 checks the state through 6EFD38, +B0 6DAAAC → 6F1DF8
  resolves that nominal AP. 2E95C8 with a supplied matching bank and
  the raw proto.pak +7E4FD0 channel resolves the target (0,−1.75,
  −.17), both mirrors. No matching SID found in anim-sets.bin. A
  live actor-specific alias is not ruled out. This target is not
  the final pose selected at the grip.
* +B4 6CFC70 → 6CFB50 → 6CF7C8 → 6CF870/58DBC0 publishes the two-foot
  result to instance +36 **before** pending AP 2E4B5C and 4FD72C.
  Message D720C → 4FCE28 → 2E7C38 requests 4B4985BE ledge-grab-climb
  at zero, pose .30, motion .20, kind 1. Ladder bit 5 is handled by
  6CFC70 separately. anim-player.bin +13808 (flag 4) → +43C9C
  with 158288, movement 11/14 unarmed: 0/2 = A5660B5E
  jump-up-2-75m-hurt (hurt +964D8), 1 = 190CCF8A
  jump-up-2-75m^ledge-hang (proto +7E4F50).
* Run `python3 tools/replay_nd_ground_ledge_catch.py EBOOT.elf anim-player.bin anim-proto-hurt.pak proto.pak`
  with owner files. Isolated PPU: supplied foot fractions and midjump,
  three requests, six installed selections, two nominal aims, 4 × 20
  raw clip samples. 2E4318 holds the terminal non-AP outgoing pose
  (zero delta). 2E2A5C/2E27D0/2D5C80/2D6408 then blend the previous
  actor towards the live inverse incoming AP by min(t/.20,1) each
  update, not the pose weight min(t/.30,1). First 16 ms: hanging
  (−1.75108,−.17232), braced (−1.74864,−.1564). Motion reaches one
  at tick 13, outgoing pose retires at tick 19.
* Host Controller::ground_ledge_catch_root had evaluated the future
  graph without +36 for the air target. Adapter asked grip_support
  only after acquisition, a tick too late. Controller::step requested
  .10 and follow_grip snapped to a single full-strength root. Correct
  the endpoint, publish the existing feet result in time and limit
  the audited blend to the terminal full-body pair, outside script
  control. Do not change trajectory timing or collision in this step.
* Separate timing evidence: 6DAAAC → 6D860C, D81108 +28 6D7A54 and
  +10 6EEA44 for four endpoint pairs × seven engine ticks gives linear
  targets over max(.25,−.20 × rise,horizontal/8.9) seconds; expiration
  is strict (75/300 false, 76/300 true for .25). That alone does not
  prove the delivered actor position: audit 6CC2C0 and downstream
  movement before replacing the host fit. No whole-game PS3 trace.

### P195 results

* Private release `4fb3ce42452252efefeb7477144844a89ce740ad41a11c3deb1b40622fbe6aa0`
  on f838310b plus local work. 44 targeted tests passed in each of
  debug and release, including installed-data cases. Headless, no
  audio, 16 ms, fresh New Game, same retimed fixture as P194. The
  adapter source hashes were unchanged across the run. Independent
  scene/GPU edits in the shared checkout mean this build is **not**
  a controlled presentation benchmark.
* #1331:2 at T18608 and #1324:0 at T20726 now select the hanging
  catch on acquisition. Their next steps shrink from 20.29/20.25 to
  0.59/0.58 cm, with peaks 1.86/1.87 cm over the next 19 intervals.
  First two local root residuals vs the isolated PPU target are
  2.11/2.86 and 1.33/1.82 mm respectively. The two supported
  controls still use the braced leaf: T24561/T25195 peak steps
  **increase** from 1.68/1.79 to 3.59/3.58 cm but errors vs the
  reference drop from 134–157 mm to 0.27–0.88 mm. No claim of a
  uniform reduction of speed or of visual acceptance.
* 28,200 ticks, identical 12,119 grip ownership records, matched
  route events and unchanged rounded positions from T25306 through
  the end. Summit 3/3, roof, treadmill 5/5, no treadmill checkpoint
  reload, missing native or script error. Cliff trigger 426.096 s,
  Flynn 443.344 s. This does not validate launch or flight timing.

### P196 · Targeted ascent: flight controller and previous node (pre-edit)

* P195 still fits launch plus midjump ANIM displacement to a live target
  using the midjump's Y travel as a weight. It ends on the sum of the
  inclusive clip durations and rolls the outgoing pose forward. Neither
  the translation nor the midjump clock follows that path in the ELF.
* BCAS20097 6CB9AC saves the source parent at +176. 6D46F0 → 6D4B40
  records the expected midjump SID at +300. 6CA3A0(initial) → 6CC358,
  6EFD80 clears info+352 even with stale input. 6CA598 reads the
  actual primary head (6EFD38 → 2E77B0); only then does 6DAAAC call
  F39E0, 29BF0 and 6D860C to capture the actor in its source frame and
  the nominal AP in its target frame. It records the start tick and
  computes duration **once**, not from either clip.
* On update, 6CA3A0 → 6CC358 → 6F0510 queries elapsed 300 Hz time.
  6D7A54 → 29B6C resolves both points each update, then linearly
  interpolates in world space. 6CC2C0 → 54317C, 54660C → 54262C →
  540BC4 → F4B30 → 29AF4 delivers that position before 6EEA44 and
  6CFC70. 6EFD80 writes the same phase read directly by anim-player.bin
  +438B0/+43B28 (code +AACC8/+AAF60). The host callback allowlist
  excluded both because they contain no native call.
* Extended the P195 probe, same command and files. Supplied active heads,
  resolved bank, two independently moving parents: the real 6CA598
  update and 158288 match at 18 times for each variant including
  +75 vs +77. Orientation (6CC3E0), scene collision (545C38), message
  side effects and further postprocessing are outside this fixture.
* Important counterexample: a shared-info fixture moving the outgoing
  phase from .96 to 1 on arrival advances by 4 cm up and 9.19/3.54 cm
  forward. That is **not** the normal main layer. 46578C sets r8=1
  → 2D3E2C → 2E7218 → 2E40C8 allocates per-node +248; 2E7FC8 resolves
  requests then 2E3048 refreshes **only** the head. With two snapshots
  and linked nodes, +352 changes to 1 but 2E4318 sees the predecessor
  held at .96 (or 1, control), no outgoing delta. 2D6408 matches the
  P195 recurrence for both clocks, both distances, both grips, 20
  updates each, without manually writing either output phase.
* Scope: observe the real midjump head, deliver the sampled position
  before the AP mix, use the installed clock and preserve the outgoing
  sample. No change here to launch-state eligibility, start selection,
  launch alignment, actor yaw, masks or late physics. This is isolated
  original-program evidence, not a simultaneous PS3 scene capture.

### P196 results

* Private release SHA-256
  `cb8083858934eba0da7b6e526e4313ffed22d298e516c780c88fc8cd23f480da`,
  45 selected debug + 45 release tests passed. A separate build replaced
  the public executable while this build waited for the shared object
  cache. Checked the source, private executable and track independently;
  the public binary was **not** used as either side of this comparison.
* P195 → P196, identical retimed input, fresh New Game. No rounded actor
  position change before T18592. Same launches at T18576, 20698, 24529
  and 25163, same midjump IDs at T18592, 20710, 24545 and 25179. D81108
  begins on the following update at +0 ticks in each case. Duration .25 s,
  phase .96 at +72, finished at +77. All four reach the same handles
  (1331:2, 1324:0, 1292:198 and 1284:139) one frame later at T18609,
  20727, 24562, 25196. Before acquisition, the largest difference between
  the logged flight point and the actor position rounded to mm is .81 mm.
* Maximum single step, midjump through contact, from the rounded world
  samples: 24.52 → 16.30, 8.56 → 7.37, 12.25 → 8.71, 11.28 → 8.73 cm.
  The **last** steps onto the handles increased to 9.53, 4.32, 6.33,
  5.90 cm since the preceding sample was at .96 rather than 1. Neither
  these measurements nor the isolated clock prove visual parity.
  The independent floor-height change is still present: T25011→12 is
  now a 27.35 cm rise from 1292:1 to 1292:0 before the fourth approach.
* 28,200 updates at 16 ms through the same retimed track, route and
  window pass, summit 3/3, roof playable, treadmill 5/5, no treadmill
  reload, missing native or script error. Ordered player state names
  unchanged. Cliff region 426.096 → 426.176 s and Flynn movie
  443.344 → 443.424 s. This does not establish full Chapter 1 parity.

### P197 · Grounded ascent: launch head → midjump (pre-edit)

* BCAS20097 6D46F0 → 6D4B40 → 6CBB68, 4FCE28: in the ordinary ground
  case the main layer receives phase 0, pose and motion .15 s, type 1.
  A distance strictly below 1.5 m selects the close path; the selected
  +300 midjump is verified before 6CA3A0. With supplied actor +576,
  a vector length above 2 or a current climb-short-run or
  climb-short-close-run selects run. A generic run state at zero speed
  **does not**. CrySirror currently uses horizontal measured speed or
  run. That discrepancy is distinct from timing; +576 is movement
  control data (e.g. 5430A4 and 54317C write actor+512+64), not
  necessarily the post-contact displacement measured by the host.
  Do not reinterpret it here or infer the rare override and corner paths.
* Extended the same four-file replay_nd_ground_ledge_catch.py probe:
  36 ordinary requests (overrides disabled, message side effects omitted),
  4 loaded launch states × 3 update rates. The existing P196 oracle
  outputs are unchanged. 2E265C / 2E06E0 resolve idle/run as 7/30 and
  5/30 s (not the host's 8/30 and 6/30). anim-player.bin +13658,
  +136A0, +13730, +13778 use +AABF4, +AAC5C, +AAE8C, +AAEF4. The
  original predicate 2E3A50 rejects .899 and accepts .9. The former
  host only parsed that interval for other actions.
* Link an actual source head and spare node, AP channels, relocated
  state lambdas and a two-state bank fixture. Run 2E7FC8 → 2E6C58 →
  2E67C0 → 2E3610 → 2E4318, suppressing animation events. At 16 ms
  installation occurs 14/10 updates after entry at .96 (P196: 16/12).
  At 60 Hz, 13/9. Pre-tick transitions advance the new type-2 .10 s
  weight immediately (at 16 ms: .068608, .241664, .470016 …), not
  linearly. At 30 Hz the prior head reaches 1 from below .9 on update
  6/4; the new weight is then zero until the following update. Indices
  begin with the launch update at 0. The outgoing nonlooping leaf stays
  on the final key. The incoming mirror is set; its clock follows
  info +352, not the outgoing weight.
* Scope: use the loaded gate and period, ordinary entry fade and typed
  transition, with both timing orders covered in the installed-disc
  regression. Retain the P196 flight controller. Does not validate
  pre-flight physical displacement, foot casts or actor selection in a
  live PS3 frame.


### P197 results

* 45 selected tests in both debug and release. Installed controller
  replay above: 36 requests, 12 successor checks. Private release
  8faa9264e142c7a0e483e6e28a9c851f4db4cbe4da7b7ff5fbfd167e25489e22,
  base f838310b plus local changes. Discarded an interrupted run.
  Reran from an empty profile, no audio, headless 16 ms ticks, 28,200
  updates using tests/data/train-wreck-first-summit-retimed.json
  (4b62a3bf…, unchanged), not a checkpoint start.
* Entry ticks 18576/20698/24529/25163 on 1331:2, 1324:0, 1292:198
  and 1284:139 stay put. Midjump/grip ticks P196 → P197:
  18592/18609 → 18590/18607, 20710/20727 → 20708/20725,
  24545/24562 → 24543/24560, 25179/25196 → 25177/25194.
  No reordered player states. Window and roof pass, summit 3/3,
  treadmill 5/5 without reload, 443.248 s handoff to
  movie-intro-flashback-flynn. No script errors or missing natives.
  The independent rise at T25010 is still present, not fixed by timing.

### P198 · Existing ground movement: stationary contacts (audit before edit)

* T24996–25010 of that run is controlled movement, state run (+9188)
  with walk-hurt-long, not the preceding ledge action. At T25010,
  controller [14.8676605,1.3351302,4.946461] steps to
  XZ [14.841025,4.9545083]. Highest surface jumps to 1.6038351 m
  from group 1 to group 0 on the same entity 1292. The contact trace
  uses the query's rigid frame before the script animation update.
* The owner's train-wreck-car-b foreground collision has distinct
  registered shapes. File +3FE30, body +3FFA0, list +401C0: child 7
  (+402A0) points to the .02 m convex +40CC0 (PAT 13 hex), not two
  different planes #108 and #115. #47–48 are another convex +40760.
  +1A330 is a mesh tree including mesh triangle 961 (#1333, PAT 16
  hex). Reconstructing the two groups in the recorded query frame
  with the bind translation (−.01318367,0,.00143123) reproduced 96/96
  reported local-neighborhood triangles within 2.1 µm at T25010.
* Retail controller callback at D7D4B8+8 is 63B840. The ordinary run
  branch (+236=1 with sufficient weight, actor handler byte +4=1)
  reaches 546230 → 546174 → 545F7C. All eight direct constructors
  found at 63CAD0…640770 write 1. 545FC4 calls 544E18 before the
  separate 5432C8 and 545C38 corrections, so this is not by itself
  the final foot position. 541D5C initializes radius .5; 530188
  selects player+6664 dispatch D72AC8+100 → 5305CC → 5409FC
  (normally retain current), 530CA8 resets .5. Other overrides
  include MoveCarryNpc +.75 at 636270, MoveShield .70 at 649444,
  both restore .5; the separate parent-registration probe .4 is not
  sufficient evidence of this movement radius.
* 543A58 stationary pair: 3AA938 flags A2, two collectors of five
  starts, 3AB7D8 mask 1A. Subsequent motion uses 82, DA.
  3E3BEC defaults layer 3. 3E4708 writes body filter +2C.
  Ownership and masks matter: on the SPU 21B0 → 4A00, isolated
  8001001A and a different owner 00020013 accept, same-owner
  00010013 or layer 2 reject. 8401001A vs 04020013 rejects.
  These are controls, not live RSX/PS3 world IDs.
* Job identity from executable, not filename: 2559C → 25698/2569C,
  8D4D90/8D5E3C (table +1312), 8D6058–8D608C → AB8D54,
  descriptor DD1C48 points to C8BA00 length 135C0
  (f98bb3f501b67816a2384bd3c4fa86e1064f98cf4953e7aa6366c56fbdd695ac).
  3C6368 → AB1270. SPU addresses here relative to the job image:
  3D88 generic pair dispatch, 3FD8 → 8AC0, type 1 vs type 6.
  Isolated replay uses caller-provided local vertices in original
  order, original radii, identity body frame and direct cache access
  instead of DMA. Capture initial contact at 4234 only, not a
  complete broadphase or later sweep. SPU arithmetic is approximate.
* 3A7D40 → 3C5298 clamps the time to zero but 3ABA04 can still
  retrieve signed distance. In the 5443E0 Move path of 543A58, the
  strongest correction wins, not the first triangle at t=0. Reject
  downward correction, preserve lateral motion. Supplying those
  records to the actual PPU and returning miss on the following
  motion sweep, measured against the same no-hit displacement:
  at .50 the isolated step first overlaps T24997 (11.84 mm);
  .40 control T24999 (24.18 mm). **Not necessarily first response:**
  at .50 with side and step together, T25000 selects the upper
  sphere on the side (−99.71 mm), T25001 selects the lower against
  the step (−108.71 mm), correction [+69.39,+81.03,−20.90] mm;
  at T25010 [+24.30,+266.34,−6.80] mm. Independent same-position
  samples, not an integrated trajectory. Live collision overrides,
  competing mesh contacts and final grounding are separate questions.
* In contrast, collision.rs::hull triangulates displaced faces;
  ground.rs::sphere_cast_owned drops all zero-displacement queries,
  horizontal_head_step sweeps only the upper ball. adapter.rs runs
  that and move_character (two thin rays) then contact_at with
  +.6 m and snaps vertically. No stationary body response. This is
  a verified missing mechanism, not yet proof of final retail motion.

**P198 supplemental audit before mesh integration.** 3E3BEC assigns
layer 3, 3E4708 includes owner and group and upper material flags.
Do not equate a triangle PAT (e.g. metal sheet 0x16) with a filter
layer. For a different-owner default layer the companion mesh may also
report contacts. For the same installed package and P197 poses:

* SPU 4E4 → 3DC0 and 54C → 5740 populate sphere vs triangle
  (1,3) with 3DF8. Flags A2 do not enable the alternative backface
  path. 3F28 → 11720 reports point-to-triangle distance; 3F40..3F80
  subtract the two radii. 5E4 and vtable 16A38+8 dispatch via 60
  to 17D8. 1904 appends until capacity; 1B40 scans for largest
  signed separation and replaces it only when the new one is less.
  The isolated collector kept −6,−3,−2,−4,−5 after −1,−3,−2,−4,
  −5,−6,−.5,−1 in that order.
* `python3 tools/replay_nd_player_overlap.py "$ELF" "$CAR_B" "$LOG"`
  (P197 input and diagnostics, uncompressed owner package). 634 SPU
  pair queries including AABB candidates from all 2,325 mesh faces.
  115 mesh starts, 28 records over capacity; 32 PPU samples with
  two five-slot collectors. Compared with the two convexes alone,
  four .4 controls at T24995..24998 differ. No .5 controls change.
  The independent 544E18 comparison error is below .6 µm. This
  excludes other bodies and later sweeps and is not an observation
  of live contact traversal order.
* Shared physics API assessment: the existing triangle sweep has
  this exact projection but discards signed depth and rejects t=0
  without inward motion. ShapeQuery can project onto a complete
  mesh but cannot return competing triangle contacts. Extract the
  existing projection for a sibling stateless Rust-only helper.
  No change to moving-sweep behavior, reflected methods, trust
  scope, object lifetimes, saved data or serialized schemas.

**P198 movement audit before connecting the starts.** Same controller
and assets; 32/32 input poses also checked at 5452B4, not only the
final subtraction. The original second cast originates at the corrected
lower sphere; its *command* is unchanged. Not a final post-move nudge.
17D8 in-place replacement of the weakest slot (instead of sorting)
leaves all 32 results unchanged. The installed host fixture with all
29 real hulls plus the original mesh agrees on 14/14 sampled start
responses (<.1 mm tolerance) including the upper→lower change.

* 544E18, compare 5456FC/5458A0 against TOC DBE2D8−32480 (.4).
  With a normal (−sqrt(1−y²),y,0) at t=.25, y=.39 gives no Y,
  .4 gives +8.791 mm and .82 +9.344 mm. PAT bit 7 prevents
  ramp response, bit 12 forces it. Slide projects onto the tangent
  and normalizes to the remaining length only on accepted faces.
  Verified both orders of a lateral wall + slope. The original
  steep wall branch preserves XZ sliding without adding upward speed.
  A further sweep sees that result. End at <.1 mm remaining or
  after the fifth hit. Original code is not the two thin rays in
  move_character or a flat projection for every face.
* 545F7C adds the 544E18 result before calling 5432C8 at 545FDC.
  6C5258 boundary trace: one lower sphere at y+r, delta −.60 m,
  filter 26. A floor at t=.25 contributes −.15 m; miss and t=0
  give zero height delta. At n.y=.4 and t=.1, 5432C8 re-sweeps
  from the hit with [+.19797,−.45360,0], unlike n.y=.6 which
  gives −.06 m directly. This comparison uses **strict** >.4.
  545C38 then checks standing, not a replacement height. 5420E4
  registration is separate. Full collector/broadphase masks, support
  loss, animated dynamics, actions overriding radius, and other-body
  sweeps cannot be inferred from these captures. Limit new behavior
  to the verified running controller on registered rigid compound
  foreground with decoded hulls, known default path, no explicit
  collision-layer override and successful same-entity support checks.
  This is a bounded host compatibility step, not general Havok parity.

**P198 negative result, not accepted.** Private release
`4bcc1cf3e17e6fc874f519c0b7355cf62e4d6069b3bb539bc9a7338bfabe007a`
passed the 47 scoped adapter tests (both profiles) and 4 release
physics tests, including 14/14 installed starts to 0.1 mm. That did
**not** suffice. Same P197 empty-profile New Game input
`tests/data/train-wreck-first-summit-retimed.json` (SHA256
`4b62a3bf6381d3dc819692ff70e646106d20f0b96be09cf9d35b86ff9dbf7041`),
16 ms, through T28199: jump / grip pairs 18576/18607, 20698/20725,
24529/24560, 25163/25194 still matched; summit 3/3, treadmill **0/5**
and six reloads, unlike P197 5/5, zero reloads and Flynn T27703. The
large center-ray snap shifted from T25010 to T25035, it did not go
away. At T26105, after the scripted lead-in, a −292.307 mm downcast
followed by a +291.479 mm start correction is independently suspect.
T26156..26224 had 11/69 steps with swept distance under 10% of
requested, T26225..26398 26/174. Not proof that any one of these
caused the later death. No public binary updated.

### P199 · Distinguish carrier from support and starts from sweeps (audit)

* Same car B #1292: the P198 lower sphere climbs 17.3 then 16.6 mm
  at T25014–15. At the end of T25015 and the carried pre-position
  T25016 the registration sphere (r=.4, y+.5, −.85) is on group 0,
  face 115 PAT 0x13 (t=.1702692 at pre). Standing tests (.15/.075/
  .0375, y+.20+r, −.70) are on group 1, face 1333 PAT 0x16,
  t=.37146623/.37777896/.38093533, normal.y=.944358. These are
  measured host contacts from 96 exported triangles; injecting them
  into original 545C38→540DD0 returns standing and 4FE530 resets
  gravity. It does not require a group match to the independent
  carrier from 5420E4/542CAC. In contrast Ground::carries_standing_player
  demanded exact group equality *twice*. At T25016 center is already
  77 mm low; adapter drops grounded, then takes the thin-ray path,
  losing registration. T25017..23 lack the rider record. At T25024
  'run-idle' stops using the P198 controller even with registration,
  allowing the old +274 mm snap T25035.
* Retail anim-player.bin 'run' 25A767CF @9188 custom +1F2B0 and
  'run-idle' 66D4BF80 @90B0 custom +1EE08 both have +236=1.
  63B840 default active handler → 5430A4/F39A8/F4B88/546230;
  546230 calls 545F7C with reset, then 540BC4/5425AC. Distinct
  idle-run-f special handling and jump-long-land-run (+236=0) are
  not justification to route all locomotion through this branch.
* 3B5748→3AF4FC (3AF5A0..658) uses E1C050=0x34000000 for both
  tolerances +7228/+7232, 3AA938→3AAC1C..90 writes both sphere
  slots at +32/+36. SPU 2DD8..2E24 reads those, 4234→4244..4284
  records a start separately from the inward t=0 hit at 42FC.
  For the latter dot(delta,n)+2^-23 must be **strictly** negative
  and gap+dot(delta,n) nonpositive. Original PPC slot writes and
  original SPU callback, 18 touch/penetration controls around this
  exact limit; see tools/replay_nd_player_overlap.py. Host P198 uses
  dot<0 and ShapeQuery::sweep rejects intersecting pairs separately
  from separation() (strict penetration only). Need isolate real
  samples before assigning either the t=0 or the downcast error.

**Isolated P198 failures before changing the controller.** Reconstruct
the two installed props via PropCollision, install each recorded pose,
start from the measured foot and feed the logged command just once.
All 14 samples reproduced the P198 post positions bit-for-bit without
scripts, other entities, a renderer or any chapter launch.

* Car A #1284: actor27 train-wreck-car-a.pak has 91 mesh faces in
  the MOPP at 0xD9B50 and 7 hulls (84 generated faces) in the list
  at 0xFAB00. At T26105 the downward sweep from the moved lower ball
  starts exactly tangent to hull beginning at face 24 (PAT 0x1000800F,
  gap 0.000000000, normal.y=.998585, dot=−.5991513). Parry
  intersection true, strict separation None, sweep None. It then
  chooses face-set 0 at t=.48717895, descending through the first
  hull to the next. The original touching + inward case reports t=0.
* T24931 (B) after sliding first on the floor then at a wall, next
  dots −1.7826096e−10, −3.637979e−12 and −3.637979e−12 exhaust all
  five casts instead of applying the residual. T26112 (A) four dots
  −1.16415e−10 after the first valid ramp hit. T26260 (A) four
  −2.3283064e−10 after the wall. All are on the **reject** side of
  the measured strict start test. T24971 is different: alternating
  distinct normals, with all five inward values beyond the cutoff;
  do not raise the iteration limit to get rid of all stops.

**P199 private result, not a passing default.** At f838310b with
the changes above, 49/49 scoped tests each in debug and release.
Private 3dfc195054b4093b9f66f91a23939df9546ac8de7d51ebbbf5d69383abfdc6d5
with the same 4b62a3bf track, fresh New Game, 28,200 ticks, first
reaches bench-climb 260.096; fall-death 293.152/401.280 and reloads
295.136/403.264. Summit **0/3**, treadmill **0/5**; a true early
train_route_verified does not cover these. P198 vs P199 first rounded
position change T18266. At #1292 after T18237, the forward commands
are blocked by the support gate. After W releases, T18265 run-idle
has (−.011888515,0,−.011621887) applied, then another 2.58 mm at
T18273. T18274 loses standing. These are not evidence for zeroing
the transition, moving the actor back or changing the slope cutoff.

### P200 · What changes across the carried support check? (audit)

Rebuilt the installed car and transformed each triangle at each
recorded pose; supplied the exact pre/post foot to its existing
standing probe. At T18273 post, the .15-m cast against face 1133
of #1292 yields normal.y=.7280103 here. After carrying to T18274
pre, the same face yields .7030816. A separate closest-point /
bisection sphere sweep of the exported local surfaces gives .690127
and .690129, both below .707. In the same order at T18265 post and
T18273 pre, reference .707508/.707476 vs host .738106/.713874,
both above. This identifies a host precision problem on a specific
edge, not yet how the original job treats that edge or the cause of
the entire failed route.

**Isolated executable result before implementing a replacement.**
3B1C74 calls 9990F0 with the world info. Executing 999244..9992B0
against the file's E11210 TOC gives +148 = DD4A8C = 0x3C23D70A
(.01) and +152 = 20. The 998F98 preset only writes +116/+120/+124.
3B1D54/60 builds/stores the world at +7160. The same info passed
through 990DF0 (9918D8..991920, E1120C TOC) overwrites both defaults
in *(collisionInput+248). 3C6368 reads world+108 into job+16. The
0xC8BA00 SPU job copies 256 bytes from there, then 2974..29F0 loads
the settings from +248; 2AA4/8 writes the pointer at castInput+168.

* 4244..4298 checks closing over the whole segment and slot+36
  tolerance; 429C..42FC additionally reports an inward, reachable
  positive gap within .01 **at zero**. For a wider gap 4480..45E0
  advances to the projected contact, recomputes closest distance
  and normal, advances the fraction again, then checks the *last*
  gap against .01 and count against 20. A control (z=.104) caught
  an important distinction: 44CC/D4 has stored the sampled fraction
  .34481183 **before** 4528 refines the rejection bound to .34558114.
  462C reports the earlier sampled fraction and its normal, not the
  advanced bound or a fully converged normal.
* Isolated 3FD8 → 3DF8 with these parameters and each of the 430
  available triangle candidates per .15 sphere gives only two hits
  each time, #1133/#1142 (PAT decimal 16), both agree within .00001
  in Y. For T18265 post, T18273 pre/post, T18274 pre the values on
  #1133 are .709467, .709444, .692627, .692627. T18273 post is a
  **false positive standing test** here. At T18274 pre, 545C38
  with independent sensor contacts also rejected; fallback 544E18
  travelled ~.2499 m, not below .16. This is a forced-input replay
  on the recorded poses, not a PS3 world trace. Broadphase, live
  masks, solved convex moving responses, and contact order beyond
  these probes are unknown.
* Shared capability: use the existing Parry triangle projection for
  stateless conservative advancement with caller-selected tolerances.
  This is a sibling Rust query; leave the existing GJK path, script
  registrations, owners and saves alone. Only the adapter's keyframed
  compound queries request this policy, not every floor or NPC.

**P200 bounded verification.** Five physics query cases and 49
scoped ND tests in each profile (development and release), including
the same installed, carried pre/post support poses. With the owner's
ELF, car B and P197 motion trace, tools/replay_nd_player_overlap.py
exercised 634 shape requests, four mask checks, 18 start decisions,
the moving-edge controls and 32 PPU responses (max error 5.16e−7 m).
In the installed local frame T18273 before/after the step, faces 761
and 770 (1133 and 1142 in the export) both give .709425 and .692609,
respectively. No claim about the full edge sequence from these tests.

### P201 · What requests the last few mm? (separate pre-edit audit)

A stopped stick isn't zero displacement. In the P199 host trace,
T18252 has walk-hurt (0xE300D199; decimal 3808481689) for both script
movement settings, base walk-hurt-long and speed 1.850 m/s. W
releases T18260. T18264 has a 60:40 base split with walk-hurt-l^idle,
speed 1.174. player.rs computes a weighted mean of **clip** speeds,
with linear blend here: this request isn't opted into the existing
transition curve. The old layer clock advances, but the numeric speed
does not use either sampled step. Do not replace this with a stick
multiplier or a zero on release.

* anim-player.bin 9188 run → 62DD4 run-idle request → 90B0,
  +4=80 (hex), 0.2 s. 2E6C58 → 2E291C/2E29BC → 2EBCE0 selects
  the type-2 weight. Both custom records +236=1 (P199). 63A6FC uses
  it as well as the motion owner's active weight.
* 644E54 → 644CE8 searches 108-byte rows by +64, using actor +1308.
  walk-hurt row 5468 and run-fast-hurt 54D4 have +0=1. run-hurt
  5324 and plain run 4E80 do **not**. 638BC0 returns active base
  state. In 63F598 for these tested run/run-idle and flagged rows,
  the magnitude of actor +592 / dt takes precedence over the incoming
  nominal speed. 644FCC tests equality of +1304 and +1308; on the
  equal branch the previous value (movement owner +372) is capped at
  2.5 before the change limit, not the new request. 640B58..640B94
  then writes the actor velocity at +576 via 646890/5430A4.
* Executed against installed injured clips, four outgoing phases,
  16 ms. Supplied layer, nodes, movement table and identity facing;
  638BC0 → 2D2CB0 → 2E77B0 and 527EB8 → 2E4850 resolve the
  active state and custom record; no gameplay world. Original
  2E4318 and 2E2A5C on both nodes, 2E5010, 2D6B60 and 52AE9C
  give the blended delta, not a blend of average speeds. At phase .25,
  previous speed 1.85, fade step 1: weight .018176 (not .08), +Z
  .0228271, reported speed 1.802 vs host mean 1.715; at step 13
  weight 1, +Z .0061035, speed 1.226 vs host mean .161. These
  are conditional isolated results. They do not identify the live
  prior speed, selected phase, state exit, heading, control owner or
  prove a cause for any later fall or the entire route.
* Reproducer: tools/replay_nd_ground_stride.py EBOOT.elf
  anim-player.bin anim-proto-hurt.pak. 72 discriminators (run and
  run-idle, hold/change walk ID independently from the row flag,
  three incoming speeds, three supplied displacements), 48 single
  steps, 60 two-node steps. At full owner weight, aligned forward,
  actor velocity and owner +372 agree with the flagged/nominal tests
  to 2.39e−7 m/s; delta error <1.91e−6 m; fade error <1.79e−7.
  With the row flag clear, even +592=0 and both IDs equal choose
  positive nominal input 1.87; with the flag set a zero step requests
  zero instead. Only the incoming speed is limited to 2.5 on equality;
  measured slopes are 3 m/s² there and 15 m/s² on the tested unequal
  branch. 644F8C's two exceptional rows do not include walk-hurt.
  The normal 63B840 case reads +576, adds a separate external term
  and publishes it for 546230. That external term was not measured.

**P201 immediate blocker: now idle.** P200 private 1aac0c3eeeafa05e835a45e7b734eaf4b9a525cd508952cc2de4d1bac8a34258
on the same fresh retimed input did **not** take the extra step at
T18273, and kept carrier 1292:1 past the former T18274 loss. It
entered idle at 293.440. Stance on the moving edge lasted through
T18361; T18362 lost it, slid 2.12 mm and saw a center floor 4.057 m
below. It died at 294.560, instead of 293.152. This remains a failure.

* Recovered 8BA0 idle → custom 1D23C +236=1. The extended stride
  fixture invokes the actual D7D4B8+8 callback 63B840. Supplied
  current actor and active state, no outside impulse, yaw publication
  suppressed. For run, run-idle **and idle** with handler byte +4,
  executable reaches 63BC5C → 546230 → 546174 → 5461A8 call to
  545F7C (r7=1). Clearing the byte instead reaches 63C314. No
  collision callback or world outcome was injected or inferred.
  Stage::default_foreground_move excludes idle, reverting both the
  stance and displacement queries to a different implementation despite
  the same carrier. Fix just this omission; no new actor, slope
  adjustment, grounded override or retimed controls.
* Supply the actual P200 T18362 pre and post to the original
  spherecast job on the local mesh. Both faces 761/770 give .711111
  on .15 at pre, .697376 at post. At post the .075 hit is .08533,
  .0375 misses. Registration still hits .96448/.96304. Coverage
  is the measured mesh, not the live world. The ungrounded fallback
  at ground.rs::move_character permits a >3 m drop; it would refuse
  the same advance while standing.
* Separate unresolved cause for the small command: 61014 auto to
  idle, type 4, 2 s. 2DFD50 with C9758 → E6148 rejects .899 and
  accepts .9/.912/1. For each of the latter, 24 paired advances with
  installed walk-hurt-l^idle and one-key idle-hurt give **zero**
  displacement, even with the old pose still weighted. The .137 m/s
  synthetic prior speed becomes .089, .041, 0 in the tested driver;
  host T18360 still commands .135. No claim about live state timing,
  previous physical speed or actual controller selection. Do not fix
  this by discarding the entire blend or disabling idle collision.
* P200 full retimed endpoint T28199: two fall-death events
  (294.560, 402.352), restarts 296.544, 404.336, summit 0/3,
  treadmill 0/5, no script errors. No change to public release.

### P201 results · Idle retained; late route **not accepted**

Both test profiles 49/49, including the loaded #1292 edge before and
after the recorded T18362 residual step. P201 private desktop release
`0376f2b4f381ee7f2f85775c6919c0129c66df3d3a42f6030a15cc420c09a56a`,
public binary unchanged, same P197 title → New Game empty profile,
28,200 × 16 ms, retimed input SHA
`4b62a3bf6381d3dc819692ff70e646106d20f0b96be09cf9d35b86ff9dbf7041`.

* T18362 pre and post [15.99667, −12.456675, 2.215952], not the
  P200 [15.995101, −12.456675, 2.2145202] post. Four launch / mid /
  catch events back at 18576/18590/18607, 20698/20708/20725,
  24529/24543/24560 and 25163/25177/25194, same edges as P197.
  Summit 3/3, roof playable. T26105–6 pre→post Y +1.44 and +1.68 mm
  vs −289.21 and +291.48 mm in P198. This only proves the specific
  regressions, **not** equivalent motion over the whole level.
* Treadmill 0/5. First damage-independent observation here is a
  fall-death state at 426.208 s. Three death/task reload pairs
  426.208/428.192, 429.472/431.456, 436.512/438.496; the task-guard
  counter totals 6, **not** six observed deaths. `Guard::plan`
  counts repeated plans. A non-reused task calls it through both
  `change_task → plan` and `change_task → begin → plan` in adapter.rs.
  Check the transition trace, not a fixed divisor. No missing natives
  or script errors, no Flynn. The earlier verifier bit is insufficient.
* Compare P197 (host, not PS3) and P201 at original ss-train-wreck
  +1500/+22E74. Pre-slide 413.072/413.152, car A handoff
  417.072/417.152. At tick +37 from those events, local frame
  [−.1070,1.5703,10.2347]/[−.1059,1.5725,10.2444]. Same T26119 D
  is 5 ticks earlier relative to that point. At +110 already
  [.7508,1.5717,10.3371]/[.6800,1.5725,10.5158]. rs-shift-04
  triggers at 420.688/421.424 (46 ticks); 422.368 jump positions
  [17.56,2.81,8.32]/[18.74,2.10,11.44]. Distinguish input phase,
  same-tick contacts, changed carrier pose and command feedback
  before drawing conclusions. No adjustment to inputs or behavior.


### P202 · Command, clock, contact: do not conflate the three (pre-edit)

Original BCAS20097 + installed anim-player, supplied actor/owner,
16 ms as in the retimed New Game input, **isolated**, no collision
feedback, no claim about live PS3 positions:

* D7D448+10 → 641988, execute 641ADC..641B24. 644E54,
  F3704 and 2D2BC0 publish the movement row flag as float into
  instance[32]. For walk-hurt/run-fast-hurt = 1, run-hurt/run = 0.
  This is not just the speed setting: on 9188 run, +38 1F290 →
  63330 ends with lerp (10B8 → 63B0, a+(b-a)*t). With row 14,
  the inputs are speed-driven phases based on info+60 versus
  phase+from-ups(rate,dt), t=instance[32]. 2DB580 multiplies.
  Thus the **flagged** result selects the node rate, not the
  speed subexpression. 2ECAB0 on walk-hurt-long at phase .425,
  1.85 m/s gives .42629528, not .42652383 (time-driven). The
  latter is the branch selected by that flag. Neither implies the
  other movement rows use this speed or the player actually traveled.
* 90B0 run-idle, +34 1EDE8 → 6103C chooses walk-hurt-l^idle
  within [0,.1]; +38 is absent. 2E7FC8 first checks 2E6C58 before
  advancing weights and phases on an enabled layer. 2E3A50 with
  the complete 9-entry 60EF4 array, no outstanding request, rejects
  .899 and accepts .9/.912/1. Stop at 2E6EB8: r4=relocated 8BA0
  idle, r10=4. This is a real pre-step path, not an inference from
  the .9 literal or an observed frame rate. The clip has 40 intervals
  at 30 Hz, not 41. In the host, clip_infos retains an inclusive
  duration, Animator::present uses that for ordinary movement, waits
  until 1, then fades average movement speed from the outgoing layer.
* Paired run and stop nodes, supply the selected time-rate and prior
  owner speed. Advance 2E27D0, 2E2A5C, 2E4318, 2E5010, 52AE9C
  and 640B58..640B94 at each step until the first pre-tick auto.
  Controlled (run phase, stop entry, prior speed) → (first eligible
  tick, integrated command m, speed before exit), from tick 1:
  (0,0,1.85)→(76,.723602,0); (.25,.05,1.85)→(72,.555712,0);
  (.5,.1,1.85)→(68,.555712,0); (.75,0,0)→(76,.092703,0).
  All four are stationary before idle. These are longitudinal
  commands, not travel. Almost all motion in the P200 host log
  beside the edge was rejected by support. Retaining a carrier or
  preventing a fall does not settle the outgoing animation's clock.
  Unknown: exact live start phase, row selection and concurrent
  impulses. No attempt to suppress movement via a timed cutoff,
  coordinate gate, synthetic velocity seed or altered input.

Reproduce with `python3 tools/replay_nd_ground_stride.py EBOOT.elf anim-player.bin anim-proto-hurt.pak`
on local installed dumps. Two byte-identical JSON witnesses SHA256
`0ea68b1fcad93c074d9ff4e774dedf0ddbe4b39d0535f53a859e5b89d0b34190`.
No P202 gameplay change. First isolate the late P201 route loss.

### P203 · Which view owns a held direction? (pre-edit)

* P201 enters a 9-key DAMPED rail at 413.152 (96c7c574,
  rate 2, train-wreck-climb-fg-ingame10). Its keys are children of
  train-wreck-car-a-1. The ss-train-wreck treadmill entry
  0x150C / lambda 0x14768 / pc 0x2315C includes the 7454338C
  camera animation. That additive clip starts later (417.168);
  it is not the Free Camera. 16 calls of allow-camera-cut-compensate
  in this module belong to other blocks, not proof that it was
  active here.
* BCAS20097 35B534 (35B554..64) points manager +100 at EDF300.
  35C740 (35CB38..60) updates it via 3432D8. 64BF28 calls
  E1BE0(actor+7168,.3,1) then 57A9AC at 64C550/68. E1878
  reads the pad via AD2BC; E19CC reads that same EDF300. E1340
  produces horizontal direction (+652), not the actor-facing
  direction; 57A9AC projects into the two actor basis vectors
  (+6916, +6940) then back at +7844. The separate 64B7B8 /
  movement dispatch can further filter the command.
* E1720/E19CC: optional 142674 → 15F480 setting (EAF414).
  A fast cut can retain the prior basis, not the prior output:
  at least 500 deg/s between 3D forwards, age at most 900 ticks,
  remapped radius >= .5 and direction dot >= .8 vs the saved pad.
  Offline witness: `python3 tools/replay_nd_ground_camera.py EBOOT.elf`
  on a local, hash-checked ELF. Two byte-identical outputs SHA256
  bdfefde5a60a0f4c8eff9bc91ef8872981772dde4582fa7053c103d53ce26ae9.
  22 samples × 2 actor bases × flag off/on. At 16 ms, 7.9° follows,
  8.1° with flag holds; input W → D immediately rebinds. An isolated
  timestamp jump to +900 holds and +901 releases. This is not a
  retail gameplay recording.
* Verified host discrepancy: adapter input before P203 rejects all
  rails for ground_stick_heading, even though Stage::sample_rail →
  apply_camera_transition → final camera_view is available. The
  hidden follow yaw itself turns toward movement. On #1284 under
  one D press P201 changes the carrier-relative travel command
  5.56° → 158.72° from relative step +46 to +88. The +110 step
  still commands 71.57° under W and sweeps only 3.19 mm. The
  rs-shift-04 sprint event in P201 is 46 ticks later than P197.
  The input-source mismatch is proven. It does not establish exact
  retail contact, cut flag, player turn rate or why this route dies.
  Scope this change to normal DAMPED rail ground input. Preserve
  scripted walk, climb, semi, timed and orbit ownership. Compare
  active lens → command before any full retimed input replay.

### P203 · Ground lens preflight, not a traversal result

* `Stage::ground_input` now uses the displayed DAMPED camera for
  controller-owned ground travel. `GroundView::motion` projects from
  the optionally retained view. The normal walk request still wins
  and actor heading is not set to the input directly. Host tests
  `ground_stick_uses_damped_lens_and_measured_cut_gate` and
  `installed_train_damped_input_before_aisle_turn` (P201 T26118
  and T26162) are included in the ND crate type check. It succeeds
  with cached release dependencies; this is not a linked test run.
* Executed the current Rust projection and cut state in isolation
  against the ELF fixture above. Saved stamp and output match all
  **44** reference cases (two actor bases agree in the ELF);
  maximum vector error 0.000000708 versus six-place output.
* Separately re-used the P201 364 consecutive post-step positions /
  #1284 matrices at T25822–26185, the nine actual passenger camera
  knots and the packaged linear spline. With the existing Rust
  spline → DAMPED sample → unlocked framing → direction functions,
  the rail-only target relative to car −Z for the next command
  is 6.587° before D, 96.569° at D, 97.420° at the last D and
  7.463° on W (T26117/118/161/162 lens samples). Repeated probe
  output SHA256 9bfb24719906a9be239d05184d8cc444e61946b76eb3cfe92a61719d8c9e173e.
  This freezes the host pose path, not a retail trajectory. It
  excludes final additive cameras, action overrides and collisions.
  These are projected stick requests, NOT the post-turn capsule
  commands recorded in P201. The full normal-input release route
  and its final result are still open.
* Narrow additive control: both original camera channels 306C3455
  (+561F8/+561B8, clocks from P201 335.456/417.168), using the
  host's update cadence, `CameraAnimation::sample` and rotation
  composition with the frozen sequence above. The two update blocks
  (kind 3) are +53DC and +459C. +16558 requests cut compensation
  next to +16568; no assumption about its effective runtime flags.
  Feed each composed quaternion at T26117–26184 back into the real
  BCAS20097 E1BE0 and 57A9AC, first with compensation disabled then
  enabled. All **136/136** targets agree with Rust (maximum error
  0.000000839), no latched sample. Relative D target 95.574° →
  97.284°, first W 7.455°. This isolates the projection under
  these supplied rolled views. It is not proof of a matching PS3
  camera path, actor response or a successful crossing.
* Private release, f838310b + local compatibility changes, SHA256
  716e3abdce6286dd1aa7cbd5ac52d0c13ca539046023bf0fc17c705d4a1b8ebb.
  The disk reserve stopped Cargo after the executable linked. Its
  Mach-O signature verifies and the CLI runs; this is **not** a
  clean Cargo exit or a linked unit-test result. Empty profile,
  16 ms, headless, same retimed input (SHA256
  4b62a3bf6381d3dc819692ff70e646106d20f0b96be09cf9d35b86ff9dbf7041):
  menu 7.984, movie-intro-cliffhanger 19.184, train-wreck-climb
  88.752, exterior camera clip 94.592 s. First run stopped by the
  disk reserve before the target section, not by a game transition.
* Isolate the next link with `replay_nd_ground_camera.py EBOOT.elf --pre-motion`.
  BCAS20097 64C5D8 → 64B7B8 reads +7816 and +7844, resets owner+80+32
  on neutral or a drop below half the **squared** radius, then
  delivers strength² at +4 and the normalized command at +16
  only after >14 clock ticks. With +1296+172 clear, stop at
  64B8F8, **before** 64B418 can test contacts. Full W at +14
  produces 0 and at +15 produces 1; D at +20 and W again at +25
  immediately change direction. Physical .72 at +30 remaps to .60:
  output 0 at +44, .36 at +45. Both settings agree (two runs,
  SHA256 f35466d794b569dc8d5bb6e8fa0c2398c162614a3e6c1945eb6d918e870c18d4).
  This is separate from the camera cut latch. The host does not
  implement this onset gate; it is not a reason to delay every
  held-stick turn, or to change jump eligibility. Contact filtering
  and the installed actor's active movement state remain separate.

### P203 · Empty profile through the Flynn handoff (same input)

* Second run, same private executable and track SHA256s as above. All
  28,200 × 16 ms steps, exit 0; headless trace SHA256
  d8df19b00ec69d7dc8c9565e2a74d35475b44342b3bd4ee118838a5a079fd1b0.
  No checkpoint start, input changes, user save or public binary
  replacement. Source and both executable hashes checked after exit.
* The first changed command was **earlier** than the final aisle:
  T18233, support 1292:1, same pre-step [15.969098,-12.43875,2.5038533].
  The first differing action is the previous climb-up-rh at 299.584 s
  missing after #1329:0. The window breaks at 336.000 instead of
  332.576 s. All four measured catches still occur at T18607 #1331:2,
  T20725 #1324:0, T24560 #1292:198, T25194 #1284:139. This does **not**
  establish equivalence of hand choices, climb timing or poses.
* P201 and P203 regain the same scripted phase: treadmill task
  397.200, pre-slide stumble 413.152 and treadmill animation 417.152.
  At T26183 after D → W the actual post-turn command relative to
  car −Z changes from 71.57° to 9.84°, horizontal sweep 3.19 → 28.0 mm.
  rs-shift-04 enters at 419.056 instead of 421.424; car-local Z just
  before jumping at T26398 is −4.586 rather than +6.482 m. Same Cross
  at 422.368; rgn-final-jump-1 at 423.056, leap-to-cliff at 423.616,
  hang-climb at 432.960; movie-intro-flashback-flynn at **440.864**.
  At 440.912 movie=true, still true at 451.184. This is dispatch,
  not a new visual, audio or presentation check.
* Roof playable, summit **3/3**, treadmill **5/5** (P201 **0/5**);
  zero fall deaths and zero treadmill checkpoint reloads vs three
  deaths / six guard activations. No missing natives or script
  errors. This is one normal-input route, not the whole chapter.
* Release library suite (runtime, offline, locked, serial, exact with
  ignored installed probes explicitly enabled): **51 passed**, 0
  failed, 286 filtered out. P201's 49 plus
  `ground_stick_uses_damped_lens_and_measured_cut_gate` and
  `installed_train_damped_input_before_aisle_turn`. Both binary
  hashes and the source manifest checked again after the suite.

## P204. A stationary hand must not round a moving seat's corner

Pre-edit audit. P203 313.520→313.536 s, ticks 19595→19596: no keys,
zero pad and zero lateral, `ledge-grab` both ticks. Seat C #1327:0 at
s=1.488545 becomes #1327:1 at s=0.00000023841858. The world anchor
travels 1.13 mm; the player moves 0.739 m and turns 89.36 degrees. P201
had a similar switch on D #1329:0 at tick 18725. P203's different
approach put that grip 5.06 cm earlier, but did not fix the mechanism.

* `adapter.rs::follow_grip` re-measures each transformed edge's world
  length every tick, even for a stationary hold. It took any overrun
  across a link, including two ULPs with no sideways motion. An idle
  `GripTurn` has no shimmy to integrate; suppressing the yaw alone
  would still leave the wrong feature and facing for the next action.
* BCAS20097 59F7F0→5A0FAC/5A0FF4 calls D74738+64 → 59086C,
  retaining the AP translation. At 5A11FC–5A1210 the mapped amount
  +7816 of zero goes to 5A1564 (D74738+20 → 58EA0C), not to the
  lateral start tests. A value of .006 only reaches those tests,
  not necessarily a new controller. A pre-existing type-2 controller
  is a different path: 59CC48→59CF8C→59AA48 rejects the sharp link
  (flat wall-normal dot must exceed .35); 59CF9C→509B90 applies
  endpoint clearance. Do **not** infer a 10 cm inset for a passive
  hold or replace authored corner transfers with this probe.
* `tools/replay_nd_grip_seam.py EBOOT.elf <seat-pak-dir> --trace
  <P203 matched-2 log>`: hash-checked installed actor27 seat C/D
  collision features, world-resolved using one trace tick per pair
  (opposite edge derived from the same rigid basis, endpoint checked
  within 4 µm). Separate original PPU idle and active-controller
  probes, not a PS3 gameplay capture. On C and D world normals
  (.0114887, −.0027745), even the active resolver remains on edge
  zero at −15 cm, −5.0609 cm, 0, +2 ULP and +1 cm, adjusting the
  last four to 10 cm on this path. Straight +1 cm control crosses
  to edge one. Two identical outputs (SHA256
  `d40ae5de7a032ed7d3e2f77e61b4721cfd11d06b90d671ea2bc0689a95c4ebcb`).
  This isolates passive retention. Exact original jump selection, the
  controller history before the catch and final hand IK are not proven.

### P204 · Stationary seam A/B, route regression

* Narrow scope: `Grip::advance_hang` keeps the original face for
  zero travel in ledge-grab, clamping arc distance to its transformed
  span only. The existing four-link moving traversal and authored
  turns are separate. Exact stationary/straight controls and P203
  suite: **52 passed**, 0 failed, 286 filtered out (17 installed).
* Private release SHA256
  `73ce0b46afa6f824de1621690dedb12607546c3295828453c5465fbf2cf6a1eb`,
  P203 input unchanged, empty profile, 28,200 × 16 ms from title, no
  debug skip; log SHA256
  `485c4adf2f8bcbb3343f33b885b2f6fd07e7fbdb6abe2aa81617a3db6a463ef8`.
  Source manifest and public executable unchanged through validation.
* First different grip exactly T19596 (313.536). C holds #1327:0
  rather than changing to #1327:1. The same 1.131 mm AP translation
  now gives 0.0216° rather than 89.3628° yaw, root step 16.61 cm
  rather than 73.93 cm. The remaining vertical settle is **not**
  accepted as original.
* Same Cross at 315.584 now reaches A #1322:7 instead of :8.
  At 324.064 the region branch becomes drake-bench-front (3.8 s)
  instead of drake-bench-side (4.0 s). Handoff 327.872
  [14.28,−6.32,.83] instead of 328.064 [14.03,−6.36,1.10].
  T20688 during idle-run-f the support falls through to #1327:0
  before Cross T20697 (331.136): run-jump-long, not the B catch.
  Fall death at 333.040, restart, no window break by the horizon:
  summit **0/3**, treadmill **0/5**, Flynn not reached. Exit 0
  and empty missing_natives/script_errors are **not** acceptance.
  Keep P203's result separate; this branch fails the route.

### P205 · Departing the front perch, audit before change

* T20688 on the newly selected front route:
  [14.147984,−6.353067,.761412] → [14.180515,−6.353067,.751251].
  `nd-player-exit` registration still hits #1322:1 (t=.112800,
  normal Y=.983912, PAT .24 hex), while the fallback center contact
  reports #1327:0 at Y=−7.196677. This is not proof of valid standing:
  540DD0 and 5420E4 are separate from the registration sphere.
* `Stage::default_foreground_move` omits idle-run-f (installed
  anim-player.bin 8E70, custom 1E188, +236=1) and its seven directional
  siblings. A subtle difference from P201: original D7D4B8+8→63B840
  selects a **different** path for each of the eight. The 63BF18 call
  to 638C0C gets the current phase via 2E4804→2E2718 (+232).
  63BF1C..63C000 mixes +592/dt toward +576 with
  clamp((phase−.2)×10,0,1), then 63C074 → 546230 → 5461A8 → 545F7C,
  even with callback byte +4 clear. With .016 m X displacement,
  dt=.016 and supplied +1 m/s Z velocity, original isolated callback
  result X/Z=[1,0] at phase 0/.1, [.5,.5] at .25, [0,1] at .5..1
  for all eight × both flag values (no external impulse, no yaw
  publication, supplied actor/layer; not live state/contacts).
  Host uses layer-average scalar speed in the body heading. Check
  which samples and colliders apply before attributing the miss.

### P205 contact check; P206 static audit (ordinary train, T20685..20697)

* Pack wrk-passenger-car-seat-a, bodies +7350/+9080 and list leaves
  +9330/+9450. Supplied T20688 pose on #1322, original isolated
  sphere casts over the installed seat: radii .15/.075/.0375 resolve
  at fractions .285706/.287443/.288307, Y normals .9839/.9839/.9832
  on triangles 41/48/48. Registration radius .4 t=.112829. These are
  controlled contacts, not a live console timeline. The host's .844 m
  instantaneous drop to a different body is not supported by these
  contacts. Move's eight directional starts now share registered-body
  collision and support with the rest of that controller. 53 selected
  release tests passed, including the installed seat. This does NOT
  prove Move owns the initial input.
* First divergence is earlier, **T20685** (D+S, no Cross). On the
  bench-front branch the player is already in perch. Our controller
  forced idle on any directional input, then immediately idle-run-f.
  Original 57D1E4..57D1F4 → 663554 → 663480 binds +6668 to D7EE28;
  5287D4..5287E4 → 6EF528 binds +6432 to D82EE8. D7EDE8+C → 662F4C
  checks perch / perch-point via 662260 and support 5787B0 → 540A24.
  Absent support selects actor+220. With support, 662AD0 → 6622E0 →
  6F2934 asks for a **point** target, then 6626D8 requests the posture.
  No press: 6629C4, then D7EE28+24 (6620EC) returns zero. It does not
  start Move. Preview is not an obstacle event.
* **T20697** first Cross. 6630A4 mask .20 hex → 6632D8 → 6F2EFC →
  6F2A78 requests the same angle-bounded query. A miss keeps Perch;
  a ground edge (D813B8) dispatches 6F2C84 → 6D46F0 and actor+1F8.
  tools/replay_nd_perch_exit.py: 84 cases, 2 states × 7 sticks ×
  2 supplied query results × 3 support/button inputs. Original skill
  executes, except 6EF5A8 global selector (supplied edge or none),
  outgoing animation, external notifications, auxiliary aiming, tail
  and launch callbacks. Separate replay_nd_ground_ledge_catch.py now
  checks 6D46F0's own request for perch/perch-point at rest too:
  idle-climb-ledge-grab, suffix -close iff horizontal distance <1.5.
  No claim of a measured in-game target, auxiliary pose weights,
  global arbitration, other skill interrupts or live PS3 pose.

### P207 pointing layer, separate pre-edit audit

* An admitted edge is not a hand pose. With an active target and no
  jump, 662E84 → D813B8+C (6D85D4) samples the chosen +32 transform,
  **not** an animated hanging root. The winning AP is stored through
  6CFFA8 and the 6D0024/6D0048/6D0058 edge transform path. 662EF4..
  662F3C takes the player-relative unit vector to the AP in actor axes
  and retains it at Perch+192. 664378..6643B4 starts the smoothed
  direction and velocities at zero and side at .5.
* 6629C4 → 662808 runs 3FF20 (rate 10 vector) then 3FFEC (rate 20
  side). Published info[616,620,624,628] = damped sign selector
  (negative X is 1), magnitude of X in normalized horizontal direction,
  selector for negative Y, magnitude of Y in the smoothed vector.
  17F78 anim-player.bin → 52014 (E1AD4 reads +268 hex), C3DA0/
  C3DB8 (+C), E1A54/E1A94 (+4), E1A6C/E1AAC (+8). The host's
  Controller::finish sends **none** of those inputs. Preview may own
  the actor correctly without animating the selected direction.
* Extended replay_nd_perch_exit.py runs the real auxiliary update
  independently, with 5 yaws × 46 frames (12 at one target, 20
  another, 14 with no new target), fixed .016 s dt, stance supplied.
  All 230 direction and four-weight comparisons pass (absolute vector
  errors below 2e-5 and 4e-5 respectively). Last target is retained on
  query misses, not a promise that a point posture will still be shown.
  At yaw 0, offset [1,2,1], first weights [.4793542,.7071068,0,.0092214]
  and twelfth [.0521395,.7071068,0,.4660291]. Not a live player trace.

### P206 host admission · scoped release preflight

* player::Controller::step now distinguishes a live Perch from idle
  stepping through its volume. adapter samples the same angle-bounded
  aim on preview and Cross. Only Cross commits to ground_ledge_start
  and can emit 68CA61F4. A missed Cross remains in Perch. Uses the
  existing host support test and ground-ledge family; other jump
  families and the 0x80 button are not validated by this change.
* 55/55 selected --release tests, including 18 installed-data tests.
  On anim-player.bin and the installed actor27 clips: 191 supported
  ticks followed by 12 facing inputs retain perch-point with no
  movement/lift. Then the three supplied branches give perch,
  idle-climb-ledge-grab-close and fall, respectively. The idle control
  still takes idle-run-f. Independently reran the ground-ledge PPU
  harness (44 requests, 12 launch clock cases and its previous
  trajectory/transition/aim checks). A preview was not counted as
  proof of a real route target.

### P206 continuous baseline; P207–P210 controller contracts (2026-12-14 JST)

* P206 private release c22d8d9b67bb16d0ffa6ee843605741d2b4ea34ade69d811c8d52f3150014664,
  first 28,200 ticks, 16 ms, empty profile via title. Train/treadmill
  397.200 s, movie-intro-flashback-flynn 440.864 s, still playing that
  movie at tick 28199. This baseline does **not** reach the museum.
  P207 below denotes the actuator correction, distinct from the
  pre-edit pointing notes above; no pointing pose inferred.
* Script ownership (P207). BCAS20097, 2DAF40 / 2DB0C4 → 2DA900,
  message 09A3F435 → 162BA8 → 2DE078 → 2DCB18 → 2DCD40. Request
  key 1 is a signed per-clip rate (+08), key 5 initial phase (+1C),
  key 6 phase transfer mode (+18). Old ss.rs dropped key 1. Bind
  these effects only to the confirmed SimpleActor primary receiver,
  not paths inferred from a similar animation name. The adapter now
  preserves zero, reverse, carry and complementary phases (same-clip
  carry for mode 2), advances the clip rather than the blend clock,
  and finishes at the directional boundary. This changes sampled
  world/collision transforms, not just end notifications.
  Original isolated receiver, 21 distinct bindings, plus 12 phase
  cases. At 16 ms the train seat (bench-c-slide, 1.5x), boxcar door
  (.7x), museum pigeon (3x) and Shambhala arch (.75x) advance by
  .024, .01018184, .16000003 and .00080001 cycles respectively.
  Installed train script +25FB8 waits .25 s, then +26060 owns the
  seat. The wait is pending at clip .656 s and released by .672 s.
  Tests: simple_actor_signed_rate_and_phase_transfer_match_the_original_receiver,
  installed_simple_actor_rates_match_four_original_ppu_samples and
  installed_train_contact_starts_only_its_seat_owner_script. The
  scripted seat check uses a null locator, not a world contact proof.
* Pose callbacks (P208). 2E01E8 at 2E03BC..2E03FC supplies
  clip+28 → CD+22 (key count minus one), not zero, as argument 5
  to 2DF794 → 158288. Graph::evaluate_bound receives the mapped
  clip's span. 562 callbacks over 19 player cover/water states share
  the audited bytecode; 9 callbacks in other banks are **not**
  presumed equivalent. installed_cover_leaf_callbacks_use_the_bound_cd_span:
  20/20 isolated PPU sample comparisons, 8 differ from the old ABI.
  This does not invent the producer of nonzero instance+04 in play.
* P208 de49a0d30d89297c5a7b61f00b423d7e897fb07ba011d08d9a17ee57fe0fc12d,
  same 125-event opening input (track SHA-256
  4b62a3bf6381d3dc819692ff70e646106d20f0b96be09cf9d35b86ff9dbf7041).
  First changed compared boundary tick 19613 after 12,463 matches
  (seat in motion). Treadmill and Flynn times unchanged. The P63
  suffix, aligned by +531 ticks at Flynn, reaches burning-tree at
  688.160 s. Guard stopped tick 47029: cattle-car had **not** loaded.
  Neither a route success nor proof of an engine regression without
  matching input reception/ownership after the movie.
* Independent state and pose time (P209). 2E3610/2E3E48 install,
  2E265C → 158288 → 2E86D0 and 2E06E0 → 2E95C8. For wall-rope-idle
  +ABF8 the +44 primary callback +24494 consults instance+30;
  default idle-base-noarms (92F91FF5, 32 keys at 10 Hz) clocks
  the state at 1/3.1 s whereas wall-vine-idle-big (3243AF00, 44
  keys at 10 Hz) drives the pose over 4.3 s. Separate binding only
  for this audited state. installed_wall_rope_idle_has_separate_primary_and_pose_clocks:
  9 installed input cases checked against isolated 16 ms PPU output.
* Task eligibility (P210). script-funcs +194 → 140EFC → 7E4020:
  status 3 is inactive, status 2 active, otherwise all direct parents
  must exist and be complete. Start (7E6AB0 → 7E40B8) additionally
  excludes an already-running node. This is not a foreground pointer
  comparison. Reverse edges include 7E15D8 → E01590 → 7E1B78;
  %start traverses 7E1428 → E01560 → 7E1858 into the previous %end.
  Installed task graph + isolated status probes: 160 combinations
  over 4 train/museum cases and 64 for the train-wreck-first %end
  join (weather + find-dagger) → museum %start.
  installed_task_activity_matches_retail_predicates_and_cross_chapter_join,
  198 regular tests and 11 focused tests passed after disambiguating
  the duplicate weather record by parent node in the fixture.
  Scope: task-active? and side-scheduler readiness, **not** full
  foreground scheduling, prerequisite auto-start, or end-to-end
  chapter acceptance. Graph::next cannot prove those properties.

### P211 · decoded-picture subtitle slot

* Installed BCAS20097 EBOOT: 0xDB850 reads movie1/subtitles.txt. At
  0xD9D88 → 0xDADE4/0xDAE10, r29 is the current picture and r25 is
  that index plus one; 0xDB02C uses r25−1. DB004..DB024 and DB6DC..DB710
  change the enabled byte on a fresh Square (physical bit 0x40) unless
  blocked by mapped movie bit 4. DB028..DB0EC publishes each qualifying
  [start,end) entry to one 171678 slot in file order. 171688 rechecks
  enabled/forced at draw, **not** mapped bit 2. 171A68 cold boot is off;
  6714D8's enable is the demo reset. 7EDEF8 → D93B8 maps task options
  independently. See tools/replay_nd_movie_subtitles.py: 105 original
  branch/slot/draw-boundary samples, isolated synthetic state, with
  non-target notification bypassed. Not full PS3 movie playback.
* 53 movie tracks, 2,757 sidecar rows, 26 adjacent overlaps. English,
  Japanese and Chinese cases use the installed string tables. Adapter
  captions use a new default-empty VmAdapter::video_frame_published
  hook at runtime presentation, carrying actual Player.frame_index.
  No timestamp-derived frame, game-dialogue substitution or generated
  text. Blank forced English quote rows select an ID but create no layer:
  the first test erroneously removed an absent layer at picture 127.
  Separate slot selection and layer lifetime now handle that boundary.
* Private release 58c6d5db69907a4e3d9b67bfcdbaa8d534ec0609f7189e5c02c1a7f3ca9ea260.
  Fresh title, Normal, intro at 19.184 s; Z on tick 2000. Picture 739
  publishes 2cee259a; 810 clears. Natural movie end → train-wreck-climb
  at 88.752 s and a temporary save. 199 regular tests; two subtitle
  fixtures rerun on the corrected release. This checks publication and
  lifecycle, not pixel equivalence, profile persistence, regional layout
  overrides, physical audio or general in-game speech.

* Shared runtime suite control: release tests on the modified tree and
  a control routing all five changed dependency source trees (runtime,
  core, vfx, scene, physics) to git archive f838310b under a private build
  root gave the same 109 per-name outcomes: 100 pass, 1 ignored, 8 fail.
  Seven report unregistered Siglus adapters, one gets [] rather than [42].
  This establishes a matched baseline for those failures; not a green
  runtime suite or validation of any Siglus change.

### P212 · post-Flynn control handoffs (separate, not a fix by retuning)

* ss-train-wreck +36F48/+37118 gates wake and waits on drake-get-up.
  At +38ABC..+38F24 the explicit 0x8000 mask protects the right stick,
  not movement. +38E38 starts 56286af8, +38E64 waits 8 s, +38E90
  fades for 8 s, +38EB8 waits 8 s and +38FBC gives back preset 5.
  tools/replay_nd_explicit_player_controls.py verifies the original
  filter. P63 accepted an early W only after earlier whole-pad blocking
  ended; P208 actually moves 14.32 s earlier. Do not reintroduce the old
  blocking to force one input track through the scene.
* Direct burning-tree diagnostic, 16 ms input ticks. Align wake at 489,
  release 519, W at the P63 observed movement onset 1783; WD 2199, W
  2229, SA 3219. On the natural cut into cattle-car at 53.504 s,
  +34D08..+34E30 manage cameras 175f1995 then 1a1c3f4c. Releasing
  immediately instead of holding the recorded 87 ticks took the player
  back towards the tree. With the original hold, release 3432, W 3492,
  WD 3922, W 3937, WD 4068, W 4193: P211 crosses rs-oil-right-fire-1
  at 54.528 s, rs-turn-off-burning-tree-fire-1 at 55.056, the rail
  at 59.904, squeeze at 67.680. drake-tight + three companion clips
  (2CB40/2CB9C/2CBF8) start within a tick. This is a checkpoint suffix,
  not a continuous title run or a claim about PS3 camera parity.

* Extended on private P213 (identity below), no game code re-timing.
  Burning-tree start and the input prefix above; splice the P63 key
  changes strictly after rsa-drake-squeeze-through-1 (46926→4230),
  input index −42696+1. At 16 ms for 8650 updates: cattle-car 53.504 s,
  squeeze 67.680, entrance 83.664, exit-lock 121.552 and door 123.152,
  flaming-boxcar 132.128. rs-scare-japan-1 fired at 134.384 and 137.840.
  is-japan? was missing twice; the empty-vox and a3cb433d warnings are
  separately unresolved. Not a continuous replay from the title.

### P213 · distinct offline movie pause, resume and skip

* 0x432E68 selects PAGE_PAUSE_MOVIE instead of PAGE_PAUSE_GAME when
  appropriate. 0x436E28 branches to 437C44 (pause), 4383E8 (skip)
  or ignore. Raw manager flags, not the mapped subtitle flags, gate
  that action. 23670/23C9C..23DD8 sets the normal disc profile byte
  +7580; DB33C..DB3C0's separate direct Triangle abort requires it
  clear. Raw Cross abort is demo-gated by 978C4. Isolated original
  dispatch and abort predicates: tools/replay_nd_movie_pause.py, 70
  plus 160 cases, with synthetic profiles and single movie tasks.
* menu.bin PAGE_PAUSE_MOVIE +2F4: 32D4 Resume, 331C type 3 provider 1
  key 346ae9ca, separator 3364, 33AC Skip. 430AC8/430F14 use the
  41A738/41A748 subtitles option shared with Square. 435B84 dispatches
  38a05cbd to resume; only 3f54fd47 calls D9D60 at 4362B8. No chapter
  transition on simply showing the pause menu. Media and soundtrack
  owners receive pause/resume requests while session time is held.
* Private release 2341e347f91f786cfb9496212d2ad98d86c24820ab2a8627ea73a3dec5e6272c,
  --headless --no-audio --frames 3450 --input-track
  crates/crysirror-naughty-dog/tests/data/title-movie-pause.json with an
  empty isolated data directory, ND_TRACE_MOVIE_PAUSE=1,
  ND_TRACE_MOVIE_CAPTIONS=1 and ND_TRACE_TRAIN_ROUTE=1. Ordinary title
  to Normal. Space at 1560 does not skip. Enter 1900, Down/Right/Up
  enable subtitles, Space at 2020 resumes. Clock 30.368 s stays put;
  picture 739 at 45.760 s instead of 43.840 s, exactly 120 ticks later.
  V at 3050 pauses, Down twice then Space at 3200 explicitly skips;
  mission clock 46.880 s → train with weather side thread, v3 temporary
  progress and no script errors or missing natives. 201 regular and
  17 focused checks passed (overlapping selections). Host keyboard
  mappings, not all controller aliases. No audible, PS3-screen,
  in-game pause or multi-slot save acceptance from this test.

### P214 · Title Load and Continue are separate operations

* BCAS20097 435B84 → 438680 requests 6 for 161522F1 (Continue), 11
  for F7A5B490 (Load) and 9 for 62CA5C41 (Save). 436E28 → 8C9EDC
  uses selector 12, list operation 2/1 respectively; 8CC660 chooses
  AE0D9C/AE0E3C (cellSaveDataListLoad2/ListSave2). 8CA29C supplies
  operation results. 43817C–43819C returns title Load success to
  4387D0, page 82D5C00B. In-game success at 4382BC and Continue at
  437490 use different modes of 8C9E80. Isolated original probes in
  tools/replay_nd_save_menu.py: 3 dispatches, 28 result paths, 20
  pause-gate cases and restart-dialog arguments, not an OS simulation.
* Private 1bd2cc193e34c66a21da4e4053a867af502075daf021c8aed0d32ff1bbf75c46,
  203 regular, 7 scoped checks (overlap), headless silent 1460 updates
  using tests/data/title-profile-load-continue.json, ND_TRACE_SAVE_MENU=1,
  ND_TRACE_TRAIN_ROUTE=1 and isolated copies of P213 local progress.
  Before (P215 binary) Load itself started train-wreck-climb at 17.584.
  After: open at 17.600, cancel at 18.080, reopen at 18.720, select at
  19.360 back to the title profile, separate Continue at 20.624 enters
  train. No unbound natives or script errors. Single validated local
  checkpoint, not full OS list/multiple slots, in-game pause or manual save.

### P215 · is-japan? in the post-Flynn boxcar

* 140DC4 → 97DF4: region 0 or internal text, speech or subtitle
  selector 8. 97BD4 derives the region from the product and system.
  9266C0 records at +4 and +12 distinguish internal 8 from physical
  catalog 11 (92979C). tools/replay_nd_language.py: six product/system
  cases × eight selector masks on isolated retail code. CrySirror uses
  PARAM.SFO, a common menu/subtitle catalog and English speech; custom
  console profiles and developer overrides are not covered.
* Private f1053468c4715819f441ce0bd4c7aad2682ac651e76b03726fe51041690cdc13,
  202 regular + 2 focused (overlap). P213 and P215, separate data dirs,
  train-wreck-flaming-boxcar, 550 silent headless updates. W at 0,
  PageDown 289, Q+W 349, PageDown 522 (16 ms); first rs-scare-japan-1
  at 1.888. is-japan? absent → bound, false on this profile as was the
  old unbound fallback. Same native sequence and returns; 26,464
  native/route rows match as a multiset. No claimed progress fix from
  this alone. Unrelated `tag-boolean: no tag 0xa3cb433d` remains.

### P216 · Post-Flynn flaming boxcar: registered light Soldier

* BCAS20097 train-wreck-a-fg-ingame10.pak +20110 (1EABD490, no auto
  birth) selects sol-light-pistol-01, head-light-ver3, light-pistol-upgrade.
  character-variants.bin +16C / +71C resolve sol-body-med-01 / sol-head-03;
  spawn-character.bin +1A0 provides npc-normal-base and anim-soldier. The
  native actor responsible is a Soldier, not a guardian, a museum guard
  or either of the two ProcessRagdolls placed immediately before it.
  ss-train-wreck +12738 spawns it; +12748..+12778 remove four skills.
  +12788 protects the actor; +17388's soldier-propane-soldier-blowup and
  +173A8's npc-die are later script operations, not a generic AI action.
* Previously the whitelist omitted the body and the light class, so 270
  was a single bare npc-normal-base and couldn't submit the controller's
  pose. It could still translate. 200A88 then 2020C0..202154 (original
  selector before registration) produce 95FEBF6D/4C13B402/304AE41C and
  1047EECA for this mode. See tools/replay_nd_spawn_controllers.py, using
  the local EBOOT.elf and anim-train-wreck-a.pak; class/skill inputs are
  controlled. The six original class/mode samples are not a live trace.
* Installed fixture: colour 730F6A2D, E0C81069. Five body and six head
  primitives with skin, UV and decoded base texture. Idle leaf coverage
  3/3 ambient, 3/3 aware-gunout, 5/5 combat-gunout. 10 selected release tests
  including installed fixtures, 203 regular (overlap).
* P214 diagnostic vs private a7e4c601d13436681ba4b7f405fb29fbd4704a17a5da78634562cbb161339624,
  task train-wreck-flaming-boxcar, headless and silent, 770 updates, 16 ms.
  Held keys W 0, PageDown 289, Q+W 349, PageDown 522, W 560, W+Space
  605 (press), W 606, W+Q 670. ND_TRACE_NPC_VISUAL=ai-propane-guy-1
  and ND_TRACE_NPC_SPAWN_AI=1: at end body 275, head 281, both visible
  (scene flag only), each submitted 660 times. Not parity: this includes
  hidden pre-spawn ticking; state FD496248 throughout. Loading length
  changed by 18 updates (spawn 3.456 → 3.744); late camera positions are
  not aligned and the final frame is obstructed. No missing native. The
  same tag-boolean warning as P215. No conclusion about held objects,
  combat, death or continuity from New Game.

### P217 · The two placed actors are not live Soldiers

* train-wreck-a-fg-ingame10.pak +1FE30 / +1FFA0: ai-window-corpse-4
  and -1 are ProcessRagdoll F790F48C with explicit heads ver2 and ver1,
  not random variants. 10B858 → 10B460 → 3DD48 / 3D688 registers the
  supplied parts for this non-inherited case. character-variants.bin
  +704 and +6EC yield sol-head-06 and sol-head-05 respectively, both
  on sol-body-med-01. Neither should enter the live NPC controller.
* 10A5F0 reads 711D8D5B and E130A0CF into +458/+45C. 10889C resolves
  the controller, calls 2DE078 and uses 2DC200 to replace bit 62, not
  just the generic clip flag. Original isolated 10889C then 2DE550
  with real anim-train-wreck-a +100C40 and +101200, bank 2628A5DC,
  hierarchy 6077142A. At 3.8/4.0/4.2 s the 61-key post-cattle-car-guy
  gives phases .95/0/.05 with flag 1 vs .95/1/1 with flag 0.
  The single-key dead-guy-w-gun stays at phase zero. Both placements
  request flag 1. No claim about the unimplemented non-looping physics
  handoff or a live actor dying.
* Installed release test installed_light_soldier_preplaced_ragdolls_keep_their_own_pose
  binds 113 animated joints each, checks the converted library and starts
  both sections only on creation, not preload or duplicate spawn. 11
  selected tests and 203 regular tests passed. In-game check follows.

### P218 · Spawned Soldier controller, distinct from preloaded costume

* 1CF7A8 / 1E33E8 record the explicit posture, demeanor and active
  skill. tools/replay_nd_spawn_controllers.py executes the original
  1CFC0C and 1CFC6C branch slices, 1EDA78 table lookup and 1B5EF0
  write to +1808 with no authored intro. Six controlled cases exercise
  the three demeanor rows with/without an active skill. For the real
  1EABD490 spawner this selects DCF59DCA, not FD496248. No live
  console timing or post-contact state choice follows from that test.
* The adapter starts a fresh controller at actor birth, not as soon
  as the outfit loads. Only explicit armed aware/combat births with
  proven bindings enter this path. Ambient-gunout has a cyclic selector
  (1B15E8, leaf FFC770EC); overrides and intros remain separate.
* 11 selected tests and 203 regular tests passed. Private release
  7a1e9a5a, train-wreck-flaming-boxcar, no audio, 16 ms updates.
  Keep W from tick zero. Relative to first control f, PageDown at
  f+179, Q+W at f+224, Q+W+A at f+238. End after f+335 updates.
  P216 f=110 vs P218 f=100; terminal hero (-20.566,3.648,-52.015),
  NPC (-22.874,4.950,-58.136) and camera (-19.723,5.388,-50.973)
  match. Before, the hidden controller was already running at f.
  Now spawn-entity 1EABD490 at 3.584, outfit 275 and head 282
  first submitted at 3.600 in DCF59DCA. Both change to 9EDC41EF
  at 6.352 and 96C80E67 at 6.368, 210 submissions each. The latter
  transitions describe the host, not proof of retail AI timing.
  Neither hand prop was present. No missing native; tag-boolean
  still reports missing tag A3CB433D. This is a checkpoint test,
  not a traversal from New Game. The two preplaced actors' pose
  layers were not seen in this terminal scene; P217 needs follow-up.

### P219 · Separate held scene art, not inventory or a HUD image

* tools/replay_nd_handheld_art.py runs the original 8741E0..874218
  primary-art copy and C6450..C6438 registry lookup with local
  BCAS20097 weapons.bin and looks.bin. Rows +9E10 and +9CF0 select
  art 034643B1 and 396011BB via +34; look rows +38 and +50 each
  resolve one package and section, rig FA45DFC0; absence returns zero.
  This test supplies the branch, owner, descriptor, entry table and
  item definition, not a synthetic copy of the scheduler.
* 52996C and 1B56B4 register rightHand with 1DA00, 1DFAC evaluates its
  posed alias. For the verified drawn branch (6C0430 / 1B1400 and
  23FD40 → 873F68), follow the owning actor's r_hand_prop_attachment
  at the child root. Render a separate skin, not a fixed point on the
  actor, a world pickup or a new child inheriting every matching bone.
  No independent model choice from appearance. No holsters, alternate
  prop types, player idle draw, grip solver, muzzle effects or drops
  inferred from this lookup.
* Installed test installed_light_soldier_and_player_follow_separate_original_prop_sockets
  loads one skin and two textured primitives per prop, checking each
  child root against its carrier's posed socket for the measured 0.176
  and 0.592 s animations (max matrix component error < 8e-7);
  78195970 unarmed is a negative control. 12 selected and 203 normal
  tests passed. Private a89d1fcd, same P218 track byte-for-byte,
  same f=100, 435 updates, same camera, positions, animation phases
  and 210+210 body/head submissions. Previously missing, the soldier
  and hero props now appear in the terminal frame, following 275 at
  3.584 and 264 at 5.184 respectively. Both the 770-update P216 track
  and the matched 435-update route retained zero missing natives and
  the pre-existing A3CB433D tag warning. No audio or public build.

### P220 · End-to-end validation of the two preplaced pose bindings

* Follow-up to P217. A 14-update P219 capture retained a library
  with 1 clip for each rig, followed by four "no bound pose" entries:
  2A7CE590 and 2C4024C2, each on body and head. The loader was checking
  the skin-only copy after emptying the clips to avoid duplicate mesh
  uploads. 10889C operates on the registered controller instead.
  actor_mesh_and_pose now resolves the exact authored SID while
  splitting the skin from that controller. The installed test uses
  the same operation and also rejects missing or wrong clips.
* 3d9db95c private, 12 selected and 203 regular tests passed. Same
  inputs as P219 (first 14, 103 and 435 updates). Lookup failures
  4 → 0. ss-train-wreck.bin +183B8/+183C8 (code +326BC/+326E0)
  instantiate ED991CEA and FA5C7781 at 1.600. Independent body/head
  pairs 269/288 and 272/286 each hold their own library and loop.
  Elapsed clock pairs 0.032 and 5.344 s, previously no animation.
  These are layer times, not unwrapped source frame numbers. Terminal
  P219 and P220 frame SHA-256 match: both placements are outside
  that final camera; only the submitted state proves this binding.
  Same held props, 210+210 live body/head updates and tag warning.
* Correction to the scope of P216. Script 025C1F76 (ss-boxcar-combat-1)
  has state +0F30. +127A8 is an event handler for 548047E7, NOT the
  next unconditional operation after +12788. Script 62880CB8
  (ss-burning-man) owns +16ED8; on the matched route the predicate
  becomes true at 6.34 and queues the line 3EA7A15A. On P219's 770
  updates, +12848 and +128B8 run the scripted effect and the car clip.
  +17388 and +173A8 belong instead to 77ADAFCF (propane-guy), state
  +2184. Its initial +2160 requires event 77ADAFCF. That path was
  not observed here. Do not add its actor animation/death to the
  other script or assume all spawned actors must leave pickups.

### P221 · Script-owned Soldier's autonomous entry, not a generic chase

* BCAS20097 train-wreck-a-fg-ingame10.pak: spawner +20110's
  6405A12B property (+202A0) resolves path 6375585D at +23804;
  its three knots are at +23D70, props C3A0A758=0, 47DD87A8=1.
  1E34B0 placement +40 → 1CF7A8 config +BC. ai.bin 8461AE52 +7AF0
  authorizes skill 31 even after ss-train-wreck +12748..+12778
  (effective 1A405C084). Previously only explicit script patrol
  commands could move an agent onto a route.
* tools/replay_nd_entry_patrol.py: hash-checked isolated original
  1CAB78 arbitration with all 10 granted profiles wins 31 at knowledge
  0–3, 29 at 4, 31 again after return to 0. Empty action queue, no
  preferred target, selected actor virtual returns and unavailable AP
  are controlled inputs, NOT a retail frame. Disabled route / missing
  key / masked skill are negative controls. 3B2A0 initializes spline
  coefficients. 296610 → 23DC90 / 23CFF0 → 23D318 / 23B6FC emits
  1A628C r7/r8 = 1/2, 1/0 (Walk, Continue then Stop) at knots 1
  and 2, not 0. Still moving, 23B068 rejects 1.1 m, accepts .9 m.
  End state 8 and 296524 clears +BC.
* Scope: ordinary, short, unparented open entry paths with matching
  properties and start projection, no per-point actions. Host movement
  speed and final stop tolerance, combat tactics, exact arbitration
  clock and live retail route timing are NOT claimed. The route is
  neither a script wait nor a replacement transform.
* Private 44e5ab1e, 203 regular + 12 selected installed checks.
  Same controller alignment (100), 435 updates at 16 ms, same camera
  and player endpoint as P220. Previously still 3.60–6.34. New:
  3.616 walk 28D0F22E (sol-p-patrol-investigate-a-fw), 4.960 goal
  2, 6.016 stopped 4.89 cm from the second target, 6.10 line
  3EA7A15A, 6.112 combat idle and 6.128 run. Body and head each
  presented 210 times. The separate legacy first-sight cover order
  subsequently takes the actor beyond his small zone. Do not count
  that order, the unchanged A3CB433D warning or full gameplay as
  solved by entry movement. Checkpoint, headless, no audio.

### P222 · Scripted actor health is state, not a successful no-op

* Located 18 five-argument calls in six installed script modules. On
  the ordinary story sequence after Flynn, ss-train-wreck.bin +12838
  (call +1B040) writes [1EABD490,1.0,1.0,15000,15000] before the
  explosion. This is not the separate defeat event. ss-ice-cave
  +16AE4 writes player [0,100,100,30]; ss-dig +14650 legitimately
  writes current 10000 > max 1000.
* Isolated EBOOT test: tools/replay_nd_health_parameters.py with
  EBOOT.elf and ss-train-wreck.bin. 221410 resolves 46038, actor+15C
  and vtable +1C/+18/+14/+10 (A2430/A21F8/A21F0/A2720): delay
  quantized to 300 Hz, recovery rate, max, then current and anchor.
  A2468 applies integer recovery since the anchor; A297C with death
  vetoed floors at one. After 15020 damage at tick 900 the samples
  at ticks 900/1200/1499/1500/2400 were 1/1/1/2/5. With death
  allowed the lethal control returned zero. The probe supplies actor
  lookup, component dispatch and clock, not a live retail session.
* ss_player previously silently dropped these calls. ss_npc now
  resolves live agents or the player, shares the existing recovery
  clock and keeps scripted component points/fraction in sync. Existing
  ordinary fractional hit arithmetic is not asserted retail-exact.
  Private 10954e03: 204 regular + 15 selected checks. Same 770 updates,
  train-wreck-flaming-boxcar forward input, headless and no sound.
  Both versions report 100 at 8.448 s and the same death-veto release
  at 8.67; at 8.832 and 12.288 s P221 still read 100, P222 reads
  15000. Identical terminal frame digest 0848d7645ff14c…; no missing
  natives, same A3CB433D warning. Not evidence for a kill, pickup
  drop, full chapter or live retail timing.

### P223 · A placed encounter zone limits first-sight cover goals

* The snow boxcar actor's 3AE640B8 at train-wreck-a-fg-ingame10.pak
  +20110 selects aiz-propane-guy-1 (+1C500), radius 0.5, half-height
  2. Host first sight was redirecting the actor to the nearest corner
  (FEATURE_DB_2, train-wreck-a-ingame10.pak +166E0) without filtering
  by this zone. The raw corner is not the navigation goal.
* tools/replay_nd_cover_zone.py: EBOOT 200A88 and 2025AC–202658 give
  Soldier class and clearance input (four class controls, explicit
  7E8C1423 override retained); 2AE090 gives clearance 0.53027624.
  197F10, 1B52A8 and 271010 → 192B94 → 1B5510 → 254B98 on the
  installed records give goal (-20.929686,3.687928,-53.598492),
  XZ distance 3.025914 from the actual zone center. Rejected; the
  translated and at-boundary controls pass. Eleven eligibility cases
  with one candidate, supplied enabled controller, active zone index,
  no target, config 0x20 and static parent. Not a live trace of retail
  skill selection. Host filters the equivalent first-sight case only;
  no new ranking, dynamic parents or dual-zone arbitration assumed.
* Private aa736c80: 205 regular + 16 selected checks. P222 vs P223,
  byte-matched 435-update direct train-wreck-flaming-boxcar input,
  headless, no audio. Update 432: (-21.37,3.90,-54.21) became
  (-22.05,4.49,-56.48), remaining by the entry marker with combat
  active. Presentation binds 5/5 idle leaves and the carried prop.
  Same player HP 93 → 86 at updates 384 → 432; no missing natives;
  A3CB433D warning unchanged. Does not establish full AI parity or
  ordinary death/loot behavior.

### P224 · Inventory release boundary (original probe only)

* tools/replay_nd_inventory_release.py EBOOT.elf
  train-wreck-a-fg-ingame10.pak exercises the installed +20110
  placement's integer keys through 1E3C20–1E3CC0. 1CF7A8 passes
  actor+6068 to 1E34B0; A126BC5F defaults to signed -1 at +6190
  here. A controlled integer override 7 is retained; type 4 is not.
* Soldier D677D8 vtable +1BC (1BD7C0) and +234 (1BD550) both
  conditionally reach 1BCB18. This is not proof of death in a
  particular frame. In isolated single-row fixtures, the ordinary
  branch (+130 → 1B672C, 23EE68/23FC50, 23F518) removes a valid
  type-1 inventory slot, clears item+480, sets +552=0.1/+802=1.
  Negative count reaches 86F840, zero and positive reach 872D14;
  veto (+6232 bit 34), stale handle and a different slot skip release.
  The probe supplies inventory, actor and flags, and stops before
  quantity generation. It does not exercise special replacements,
  other modes, the separate scripted defeat, the world item's motion,
  a landing or pickup. Host contact with placed WeaponPickup spawners
  is distinct; no synthetic drop or static loot patch applied.

### P225–226 · A scripted look is not a one-time turn

* BCAS20097, ss-train-wreck+127E8: a slot-1 look-at-object on
  1EABD490 names player CDE4B742 / targHead 9C4FB3B0. 222EF8 →
  1A2C88/1A1BCC stores a generation-checked request at +5696 +
  80×lane, not an absolute position. 2218FC → 1A2BB4 clears one
  lane; 221188 → 1A2D60 sets a point. 1A721C gives lane 1 priority.
  1A3AA8/1A4F88 refresh the joint or invalidate stale handles.
  52996C registers the player target. 1B56B4 → 1FFC68/1A4674
  registers targEye on the Soldier head (+Z 0.07, +X quarter turn);
  1B0814 caches the posed result. 1A72C4/172D78 damps the target.
* 2E3610 copies state+0xC to layer+120; 2E278C/2EC578 weight
  flag 0x10000. 1A95C4 → 205B30 (>0.5, no override) corrects
  previous posed-eye error rather than using the absolute 205CC8
  branch. 20587C and 21F044 supply +140/+144/+148/+152, **not**
  body navigation or aim. tools/replay_nd_npc_look.py EBOOT.elf
  runs 20 original angular samples, four branch decisions, five
  target updates and the head registration in isolation.
* ss_object/ss_misc and adapter/gaze.rs now carry and consume both
  slots. P225 a17b71fc moved the two look-add leaves off their
  fixed 0.05 s samples, but feedback still saw the bind pose:
  actor_mesh_and_pose registered an empty-clip rig after separating
  skin and animation bank for GLB. P226 preserves the full rig for
  CPU sensors only. The installed two-pose check compares decoded
  sparse sampling against full head transforms at identical base time.
* P226 private d72dfa12, 208 regular, 19 focused and two additional
  installed guard checks passed. Against P223, byte-identical direct
  train-wreck-flaming-boxcar input, 435 headless updates/no audio:
  210 paired body/head presentations, zero part mismatches, zero
  unrelated leaf/state changes. First change at 5.312 s after the
  5.30 request. Angle from sampled eye to current player target
  77.1° → 4.7° at 5.920, back to 40.1° during the turn at 6.144,
  8.1° at 6.944. These are host measurements, not retail frame
  deltas. No missing native; A3CB433D tag still absent. Independent
  forward track, 770 updates: 482 gaze samples, all seven watched
  actor/event calls match P222 including the 4.59 request, 8.59
  health/explosion, 8.67 death release and 8.93 dialogue.
* Scope: ordinary unparented Soldier, homogeneous graph contributors,
  point and player targHead targets. Other sockets, mixed ownership,
  AP/scripted overrides, external vision jobs and reactive AI remain
  separate. Neither direct fixture proves a continuous chapter run.

### P227 · Released item state request (original probe only)

* D85E48+84 → 874BF8 → E7B78 (Active, C82FA912). With a valid
  binding (+807), E57FC consumes +552, clears attachment flags
  +803/+804 and dispatches +110 → 86EDC0 → 709014 → 708B9C.
  tools/replay_nd_item_expiry.py EBOOT.elf: four 8-tick isolated
  fixtures, 16 ms. From P224's 0.1 s timer, tick 6 remains
  attached; tick 7 requests Dropped (FF44A856, priority 4).
  Disabled binding never advances. A pending priority 3 blocks the
  request but not detachment, priority 5 permits it.
* 874040 → E896C → 3E7A60 resolves looks+0x10 → 2EEB60 and
  requires a live physics body. The installed 396011BB package has
  one COLLISION_DATA_FOREGROUND at E4C0 (1001, one entry E4D0,
  joint 0, wrapper A390, embedded packfile A3B0). Presence is
  not a live binding. The isolated timer probe supplies binding
  and omits callbacks; 86EE7C → E71D0 world entry, 87396C →
  E802C motion, collection, and actual owner death on the route
  are not established by it. No host loot spawned by these tests.

### P228–229 · Standing upper-body layer ownership after first visual contact

* BCAS20097: installed 1EABD490 after ss-train-wreck+12748..12778
  has mask 1A405C084. 1CAB78 prioritizes eligible skills. In the
  isolated ordinary branch 1BB940 → 24E2E0 → 1D57C0, D69CF8+C →
  290F68 selects 18 on a confirmed contact; not a blanket action on
  birth. Higher interruption predicates and the live acquisition
  schedule remain outside this probe. See tools/replay_nd_entry_patrol.py.
* 1B56B4 registers r_shoulder as targRShoulder (3411880A);
  1B0808 caches it, 1A1288 returns world coordinates. 2914E8 →
  1DAC90 produces the segment from that joint plus 0.25 m Y to the
  remembered contact. 1DA9C0 / 292424 reject pending work and
  accept a clear segment or a hit at or after 75 percent.
  295458..2954E4 selects 238208 or 238EC4. Slot 5 D69148+10 →
  2387DC → 9244A0 advances a ten-substep spring at 17 or 4, keeping
  velocity across reversal. 206178 → F3704 → 2D2BB8 writes +80.
  tools/replay_nd_upper_pose.py checks the original producer, six
  decision cases and 75 consecutive 16 ms steps against info+80.
* anim-npc.bin 9EDC41EF tree 6340 → E058/1949C: +80 selects
  6C4F9DF4 with 100A2B27, or that base with three FCBFE6B0
  additives. The independent +5C/+60 axes are not the head look.
  The installed full-pose regression samples 0, 0.5 and 1 and checks
  that the lower/base weight and posed hand actually respond.
* P228 af6dcb43 passed the isolated checks but never activated in
  the encounter: the Soldier retains demeanor 1 and no guard-specific
  anim_gunout override. P229 c767d4f0 uses the real armed controller
  selection instead. Direct train-wreck-flaming-boxcar, same 435
  updates as P226: entry patrol ends 6.016, host sight 6.096, graph
  switches 6.112. A conservative all-four-target gate still delayed
  the blend until 6.752. At 6.944 the upper weight is 0.8698796,
  not a discrete shot. 210 multipart samples, zero body/head
  mismatch, 13 changed, same watched script calls. 210 regular,
  21 focused and two additional guard checks passed. Host sight is
  still generic for this class; no claim of retail contact timing,
  full combat behavior, or player-to-chapter continuity.

### P230–231 · Post-Flynn snow: observed point and independent upper-body axes

* BCAS20097 57D818 → 52AC9C → 3DF30 → F5640 → 708AFC,
  57C400 → 52C3F4 → 3F6A0 → 708BEC: ordinary player flags.
  52996C resolves spined/F83E8 and registers targChest/4F62CD9D.
  F6D80 → 172890 chooses slot zero; FB518 → 1723E4 → 171F98
  refreshes the alias from the posed rig. 2519D0 calls F36E4 for
  this branch, not the 8848C special case. 252F60 → 252040 records
  the endpoint on success via 1D6FE0 → 23A97C → 29AF4. 291458
  reads the primary contact through 1BB940 → 23A808 → 29B6C and
  1A7980 writes the local point. This is not a requirement to see
  all four corners of the target. P230 75097e44 retains the observed
  posed point, not a continuously updated unobserved player. 6.112 s
  weight 0.0316479, 6.944 s 0.9999895. 211 ordinary, 22 focused
  and two guard checks passed.
* 1AB490 → 1AAC50 → 1A9184 reads slot-five status BEFORE the
  2063B8 update. 23813C/238D80/238200 gate the switch to feedback
  at prior weight 0.9153158 on tick 15. 205CC8/205B30 consume
  actor+5648 minus actor+5376, with/without the preceding visual
  axis. The rig has an empty +0x88 name and zero +0xB8 rotation;
  872FC0 → 86FC88 resolves fallback joint zero and 86E148 →
  1D638 → 1DFAC → 2A204 supplies its posed +Z. D68408 slot six
  runs at 7, not the head rate of 14. This concerns in-game pose
  only. See tools/replay_nd_upper_pose.py and replay_nd_upper_axes.py.
* P231 ec284488 vs P230, identical 435-step direct flaming-boxcar
  diagnostic input (includes a view control, not campaign acceptance):
  6.112 s first changed pose; 6.352 s first feedback; 6.944 s phases
  [0.5413259,0.5432416]. 53 of 210 paired body/head samples changed,
  zero part disagreements, same four watched native calls. Separate
  770-update forward input matched all nine selected events vs P226
  through 8.93 s including 8.59 s shake, 8.70 s car animation. 213
  ordinary, 24 focused, two additional guard checks passed. Missing
  Boolean tag A3CB433D remains. This does not establish the exact
  console sight schedule, death, dropped items or full encounter AI.

### P232 · Post-Flynn boxcar camera: two distinct original impulses

* Installed BCAS20097 `ss-train-wreck.bin` +12848/+12858/+12868:
  event settings CDE75E83 at CF200271, authored effect entity AAC07D2A,
  then camera-shake 409CFF29 (amount 3). Do not replace the effect entity
  with the settings ID. EBOOT 14A348→EE608→1581BC→158048→EE098 reads
  `explosions.bin` +1150, group +56 null vs camera +104 non-null.
  The separate entity, train-wreck-ingame10 +1D0A0, owns the particle
  group. Distinct from the soldier death state (+17388/+173A8).
* 366880 samples distance to the player, not the camera, with gains 1
  at 8 m to .05 at 30 m. 13FFAC→140250→3669C8 supplies its own gain.
  Both reach 366730 with no name, not one refreshed instance. Vtable
  D6C0B8+14→366A28 and 900E68→1CD48 resolve 827A8E14, the global
  dummy-camera-object.pak, animation 7F36E1FE at +16DE8, 45 samples.
  The old level-only lookup missed that source. The adapter now keeps
  phase and damping per request; 36491C/366C64 advance and retire,
  3657D0 damps motion, 364B2C/364CB0 use the negative translation
  relative to frame zero; 365ACC applies a separate masked lens delta.
* Isolated hash-checked retail probe `tools/replay_nd_camera_impact.py`,
  installed test `installed_boxcar_camera_impacts_stack_then_expire`.
  Six 16 ms samples (1,2,5,10,30,91) match the isolated reference
  with max position error <0.000001 m, max quaternion component error
  <0.000006 and vertical FOV error <0.00002 degrees. Expires at 92.
  Not a trace of an entire console game or every camera mode.
* Private 05beaada48ce7b1aa84731ab87a6c251dc5ecaf64cc03d082c6d199e7e057465,
  214 ordinary, 29 focused, 3 extra installed tests. P231 same direct
  train-wreck-flaming-boxcar 770-update track (16 ms silent headless):
  P232 records two births 8.592 s (.9145906 and 3), 91 samples EACH
  from 8.608 to 10.048 s. Same logged view at 528 and 672, different
  at 552; all nine tracked script calls at identical times. This does
  not establish console-scene parity, effect audio or death/drop behavior.

### P233 · Post-Flynn snow: scripted gameplay cards are not modal

* BCAS20097 ss-train-wreck +127F8 emits spawn-message 96AE1001
  with no source element while the player is still in control. Its
  message.bin +F40 row selects A5E60736. No literal translation
  replacement: 2.common, 11.common, 16.common have authored strings.
  Existing host action for this branch was a log entry (only three
  different museum profiles had an implemented card).
* D46D4 → D45C4 uses the first three arguments. D2E18 operates on
  eight slots, compacts pointers independently of timestamps, drops
  duplicates, then pushes to the front. D1AF0 gates the non-modal
  lane, D0448 draws only the first eligible item and ramps opacity
  over 75 ticks. Only the 22/100 verified equivalent catalogue rows
  (literal-true triple, no element or source, four seconds, flags 4,
  style 0x22) are added. The modal museum route is separate.
* tools/replay_nd_message_overlay.py (local EBOOT.elf, message.bin):
  176 isolated observations including display at 0, 1 and 1199,
  removal at 1200 (300 Hz), hints off, difficulty 4, supplied player
  cancellation. Also ten queue operations including a duplicate and
  capacity, and six opacity samples 0/1/37/74/75/76. The script
  callbacks and player service returns are supplied, not a console
  playthrough. The actual 576240 player-state cancellation, multiplayer
  and other callback profiles are not claimed here.
* Private 3b4c1f571cda66dc99f874e6f158be71471da39e8762a73c03080691e186c935:
  216 regular, 33 focused (overlap) and three additional installed checks.
  Reused P232's 435 and 770 update headless/silent tracks, fresh profiles,
  starting train-wreck-flaming-boxcar. At 435 the 5.296 s trigger has
  produced the actual localized instruction and both inline button icons.
  P232 → P233: 3810 pixels differ, all within [482,800) × [570,595) in
  the final 1280×720 frame. The 770-step instruction at 4.592 s has
  expired by the last frame (zero differences). 19,614 / 37,592
  native log rows, 422 / 1092 actor visual rows and 184 impact rows
  unchanged in order. Route lines match as multisets. This is an
  encounter checkpoint, not new-game progression, audio or proof of
  every tutorial. The foreground geometry seam remains visible.

### P234 · Facing gate at the train-wreck boxcar door

* Original BCAS20097 train-wreck-a-fg-ingame10.pak +EB10
  rs-flaming-boxcar-door-1, locator +1C250. ss-train-wreck.bin
  +16F08 checks levels then +16F28 → +2D28C obtains the locator,
  +2D29C asks player-facing-position? 120°, +2D2B0 draws button
  6AA81A8A. Input is checked separately (script-funcs +1F4);
  +16F58/+16F78 request the player and door animations. This is not
  the earlier cattle-car squeeze. Of 177 compiled DC modules, seven
  calls: two in ss-train-wreck, three ss-global, one each ss-gompa,
  ss-gompa-tunnel. Five use 120°; two use a variable.
* 678678 → 678810 flattens the target delta but not the actor's
  transformed +Z axis (2A204); at length² ≤ 1e-30 use world +Z.
  6788C8 excludes equality. tools/replay_nd_player_facing.py:
  105 isolated EBOOT observations, including pitch and the absent
  query case. Services 575744 and the 1A9688EE result are supplied.
  +X against +Z fails at 90 and passes at 91. At coincidence facing
  −Z, 120 now fails instead of treating the zero vector as 90°.
* ss_player::facing_position, installed_boxcar_door_facing_gate_controls_the_retail_prompt:
  the installed callback selects the prompt in four directions and
  two coincident cases with neutral input. Release test executable
  045be48a47d55fc2fbd5002349f05844169632fd87c134a0e9c7d927b03a9a98:
  217 regular, 35 focused (overlap), three additional checks. Not a
  new desktop executable, no claim of improved passage from this
  boundary correction. The regular player locator still supplies yaw
  only; full query-service ownership is not attested here.

### P235 · Post-Flynn static start, after the burning-tree encounter

* Negative control: P233 private player 3b4c1f57, fresh headless,
  no audio, --start-task train-wreck-burning-tree, retained-through.json
  e1fbcce84e2eed549de8d50790708c6cfa5394575553da44e55c85f7018966c8,
  14,900 normal 16 ms updates (camera via the mapped right stick).
  Cattle car 53.504 s, flaming boxcar 132.128 s, rs-5 139.392,
  rs-2 140.288, rs-3 142.400. The third event (1C68AF5C)
  selects ss-train-wreck.bin +12838 (health 15000), +128B8
  (door animation 142.512). It does not establish the other
  +17388 defeat/+173A8 kill or a dropped item. Actor 1EABD490
  (body med-01/head-03) moved, HP on the player fell to 37.
  No missing natives. Two retained diagnostics: empty vox at
  the squeeze, missing Boolean tag A3CB433D. Do not suppress these.
* Door trigger 147.376, actors 148.640, rail 09332876 at 149.776,
  control back at [-21.86,6.32,-69.46] 152.912. Same location as
  historical P63 at 836.032, **not** same subsequent heading:
  stick-relative ground travel is now projected onto the visible
  rail. Do not revert the camera from this observation. Jump
  162.272, two ledges 163.456/164.576, knee→run 167.808,
  run 168.192; still at [-13.947157,11.213109,-67.826614] at exit.
  Four attempts to jump land the update after jump-long, multiple
  movement states without translation. **No tanker or Chloe.**
* On the installed train-wreck-a mesh (45,166 triangles), the
  exact last root has floor Y=11.213109, but all four .04 m
  horizontal head steps are zero and a .06 m rise has fraction 0.
  Feature #425 in train-wreck-a-ingame10 +A2B0 matches top and
  facing; not a trace of that exact AP index in the P233 replay.
  587D08 → 6C5CD0 on authored points 10/50/90% emits a crouched
  sweep r=.30 at y+.60 from .30 out, inward .65625, then r=.20
  down .60 from .45 inside. It does not test upright clearance.
  The matching first and second queries in Ground::mantle_clear
  pass on the three samples. Do not reject mantles just because
  the upright envelope overlaps at the eventual handoff.
* anim-player.bin +9D10→218DC climb-onto-1-75m^run and +9CC8→21740
  idle have +236=0, while run (+9188→1F2B0), run-idle and idle
  have +236=1. See P198, P201 and tools/replay_nd_ground_stride.py
  for the supplied 63B840 callback → 546230 → 545F7C. 543A58
  collects two r=.50 starts before 544E18's lateral motion; this
  work does not change AP or climb animation movement. Previously
  only registered moving foregrounds reached that response on host.
* Private p235/v3/entries.py and compare.py, using the installed
  disc and ELF, same SPU job/PPU harness as tools/replay_nd_player_overlap.py,
  162 stationary sphere/triangle pairs at the stuck root and two
  rounded controls. Stuck: 20/29 negative lower/upper SPU starts,
  nearest triangles 5913/5904 PAT 0x11, depths .284696/.369592 m.
  Separately feeding the two five-entry collectors into original
  543A58→544E18 (subsequent motion supplied miss) yields
  [-.363924,0,.051186] m; supplying the host primitive's contacts
  instead differs by <8 µm. After the original correction alone
  the .06 m rise succeeds and all four .04 m legacy head probes
  translate. The two control points have no upper contact. This is
  isolated evidence, not a PS3 world capture or a claim about the
  exact collision masks, competing bodies, or first offending tick.

**P235 private regression, not a replacement for P233.**
`ground/stationary.rs` added level-only stationary contacts (one
five-start collector per ball). `ground.rs` separated the projected
sweep from rounded-body ownership. `adapter.rs` invoked it for
unowned, non-aiming, controlled Move after an upper lateral start.
217 regular and 41 focused tests passed, including the installed
pull-up contact, on the Release test executable 3b6ce361. Nonetheless
the private desktop release
`90bed391b97bdfd3c795e451e897cddd78ae0996805f0b92c588726f10fe39b2`
**failed**. Normal-input segment starting at train-wreck-burning-tree,
fresh profile, 14,900 × 16 ms, same track as P233 (3b4c1f57)
`e1fbcce84e2eed549de8d50790708c6cfa5394575553da44e55c85f7018966c8`.
First level response T3597, not at the later ledge. Cattle-car
53.504, squeeze region 67.584, entrance animation 88.112. Missed
the 94.624 s return into the car. A subsequent jump did re-enter
the region at 162.368, but the run ended still in cattle-car
[3.14517, 2.41434, −49.80806]. No flaming-boxcar or tanker.
Do not call the door a permanent lock or the 168 s problem fixed.

### P236 · Reacquiring a level support through a center-ray miss

* Existing saves contain task progress, not the state of these dynamic
  contacts. Replayed the same P235 hash/track from the same task to
  5,980 steps; ND_TRACE_TASK_WINDOW=5700:5970 yields **pre**-step
  roots rounded to mm. T5792 [3.663,2.249,−48.656] -> T5793
  [3.663,2.525,−48.643]. A legacy ray already changes height here.
  T5793 (92.688 s) logs command [.015466681,0,.033067744], upper
  start [.08562636,0,−.17385748], swept zero, down
  [−.04193397,−.03893864,−.04159227]. T5794 starts at
  [3.707,2.486,−48.859]. No new start was logged after T5793
  during this window. T5795/6/7/8 Y=2.483/2.478/2.471/2.461.
* Original-first probe: validation p236/window/{complete.py,pairs,
  pairs.full.json}, installed level AABB candidates only, original
  Spherecast SPU contact routines, 543A58 starts with paired
  five-slot collectors -> 544E18 motion -> 5432C8 downward casts
  -> 545C38, with supplied SPU results. (No live mask or prop
  traversal. For simultaneous hits the offline harness supplies
  the first matching level-order minimum, not a demonstrated retail
  tie order.) At rounded T5793 both collectors' strongest entry
  is #5387: −.178215/−.193996 m, PAT 0xe. The PPU result
  [3.70646,2.48578,−48.85889] agrees with the observed boundary
  to <1 mm. All three 540DD0 probes latch #1907 PAT 0x1c
  (normal.y=.994), leaving **+256=1**. The enabled 4FE530
  modifier clears velocity on that bit (see also
  tools/replay_nd_player_ground.py).
* Divergence: this position's center ray hits Y=2.27089, **21.49 cm
  below** the stance. Only a moving platform could previously retain
  standing in adapter.rs; the level contact therefore lost grounded
  status and skipped Move. At the preceding solver result, supplying
  the same command for one more step instead selects lower #4852
  (PAT 0x10000093, a NoStand **start**, not a floor). It gives
  [3.56792,2.49073,−48.93732]; support #30609, PAT 0x20000,
  normal.y=.996 on all three probes. Both of the paired host
  body solves differ from their isolated PPU samples by <2 µm.
  This is a two-step fixture, not six-step parity. A separate later
  input with simultaneous impacts differs by 2.53 cm, unresolved.
* Scope: preserve the immediately preceding level Move's supported
  point when the existing center check misses. Require the identical
  root, same owner class and current 545C38 sensors. A revalidated
  continuation may have a lower start or none. No synthetic carrier,
  height override, per-map coordinate adjustment, input edit or new
  collision threshold. Do not attribute all prior trajectory drift
  or general scene traversal to this one issue.

P236 validation: 42 focused cases and 217 regular cases passed.
Private release `1f0d5a43e92ed6943e03700590d1c6bb1d63492d5e7904e379647602ddd754a1`,
`p236/p236-route`, P233/P235 retained input SHA-256
`e1fbcce84e2eed549de8d50790708c6cfa5394575553da44e55c85f7018966c8`.
All 14,900 updates of the 16-ms, silent, headless checkpoint route
from `train-wreck-burning-tree`, isolated profile. Not New Game;
the existing track includes camera controls and is a regression
fixture, not a recording of someone playing this revision.

* Same T5793 pre, command, sweep and post as P235. At T5794
  [3.706903,2.4857965,−48.85852], center 2.2708693: standing
  now retained. T5795 [3.5678515,2.490697,−48.937515] still
  supported. At 93.776 Y≈2.50 (P235 ≈2.26). Interior rail 95.264,
  regions 95.456/95.488, first failure 102.512, lock 121.552,
  success 123.152. Flaming boxcar 132.128, combat regions 5/2/3
  at 139.392/140.288/142.416, door 142.528, vertical door
  trigger 147.344, rail 09332876 at 149.824, handoff 152.912 at
  [−21.86,6.32,−69.46]. This does not demonstrate a combat kill.
* T10508 at 168.128, upper PAT 0x11 correction
  [−.36392385,0,+.05118097] at the P233 blocker; original
  isolated initial correction agrees within 6 µm. A fresh climb
  at 173.696, catch at 174.880, and 185.984 genuine
  `rs-task-flaming-boxcar-complete-2` → `train-wreck-tanker-exp`.
  Thus both previously failed transitions hold in one run.
* **Not accepted past tanker.** P63 at matched time 183.792
  (absolute 866.912) had grabbed [−14.87,15.48,−67.28], waited,
  then shimmied left at 190.448, climbing up at 192.208. P236 at
  183.840 grabbed [−14.98,15.38,−68.09] and climbed at 183.856
  under the same held forward input. On top in run at 187.456
  (P63 195.808), off the far edge at 188.384, fall-death at
  189.440 before even the first release at 190.128. Other deaths
  194.880/200.320/206.912, reloads 191.424/196.864/202.304/208.896,
  terminal [−14.05608,16.77131,−68.64172] in tanker, one
  `tag-boolean: no tag 0xa3cb433d`. The old sequence no longer
  steers at the summit in time. Neither that nor the different
  ledge choice proves an original game fault; do not change
  traversal logic to accommodate historical absolute-time input.

### P237 · Audit: the moving query has two outputs

The P236 supplied sweep was useful to isolate standing, **not** a
faithful replay of the moving selector. In particular the previously
unexplained 2.53 cm fourth-position difference compares the host to
a harness that never wrote the moving query's second output. It is
not an estimate of the game's position error. No retail frame here.

* 5452A0/5452B0 passes sp+336 as the ninth argument of 543A58. The
  caller uses both a hit record at sp+400 and this resolved center.
  5440FC/411C read travel for each slot. 3C52D0..3C52EC clips the
  stored fraction at zero. 54413C/4154 load the two normals.
  5442E4..544310: if only one slot hits, use it. If both hit, slot 0
  wins only for strictly smaller t. At equal fractions slot 1 wins.
  544270..5442C4 forms origin + travel × t + normal × .001
  (EBOOT data B05000), stored by 544310, 544C2C, 544CF4 or 544D9C.
  545630 advances by t, 5457F0..54586C substitutes the resolved center
  if within radius; 54563C projected travel still uses (1−t).
  No such extra offset is inferred for 5432C8 or for standing.
* Replaced the moving r9-only supply in a separate original-only
  fixture, not the older raw proof. Feed the actual PPU two moving
  slots through the async boundary including 3A7D40/3A9350 reads.
  The six orthogonal controls (equal t=0 and .25, both strict orders,
  lower-only, upper-only) all select the expected axis and produce
  normal × 1 mm. A fraction of .25 on the lower wall with step.x
  .024244 yields Δx=.0050602; both slots at zero yield Δz=.00099999
  on the upper wall. These test the PPU, not the full PS3 world.
* Local, installed SPU sphere/triangle jobs → supplied pairs → original
  543A58 (stationary **and** moving), 544E18, 5432C8 and 545C38.
  p236/window/native-support.json, p237/next.json. Re-evaluate the
  same rounded first foot and command: [3.700613,2.484723,−48.866179],
  then feed this answer as the next input with the held command:
  [3.567799,2.490211,−48.938059]. Standing remains true, respectively
  #1907 and #30609. Of six independent inputs, a private host probe
  using the new selector is within 6 µm on five; one is .481 mm off
  at an intra-slot simultaneous edge. Real world masks, props and
  the original same-slot tie order are not certified by these samples.

Implementation and paired checks: ground/stationary.rs applies this
selection and resolved position to the moving samples. Includes a
replayable probe in tools/replay_nd_player_body.py. P233, P235 and
P236 source manifests, private executables and retained input intact.

* p237/matched.{json,host} are 18 **independent** one-step samples
  from the earlier T5794..5811 window. At T5796 the recorded pre-foot
  [3.5591128,2.5003262,−48.918945] and step [.015466681,0,.033067744]
  put lower #5452 and upper #5387 at t=0. Original selects #5387,
  then #4852 at t=.694710672. Original post [3.576740039,2.50052528,
  −48.91147964]; P236 [3.5815449,2.506869,−48.90811], difference
  8.642 mm. P237 differs by .0004 mm here, ≤.0022 mm on 17/18,
  .481 mm at T5795. Neither accumulated error nor same-slot order
  is certified. At the later, independent P233 stuck point the four
  directional controls agree within .102 mm, the actual T10508 step
  within .0078 mm. The moving-carrier path still adds host support
  corrections, with two supplied probes differing by <.9 mm.
* Release: 42 targeted + 217 regular passed. Private desktop SHA-256
  1c24faaf813636f64543c903969e7b3a0666e178c05949cf23acd20eed3b559b.
  p237/p237-route: same 14,900 × 16 ms as P233 from burning tree,
  no debug transition. Cattle car 53.504, squeeze region 67.648,
  entrance animation 88.240. Different approach phase now: upper
  PAT 0xe at 92.752, stable near [3.575,2.504,−48.903] at 93.776.
  Door mechanism 121.552, door 123.152, flaming-boxcar 132.128,
  combat regions 5/2/3 at 139.408/140.304/142.416. T10508
  (168.128): upper slot PAT 0x11 depenetrates [−.363924,0,.051181],
  T10509 [−14.315,11.214,−67.780]. Reaches last grab 183.840,
  climb-up 183.856, tanker 185.984 via rs-task-flaming-boxcar-complete-2.
  Like P236 this is not a finish. Top run 187.456, old W still held;
  fall-death 189.440, 194.880, 200.320 and 206.912. End task tanker,
  [−14.0561,16.7713,−68.6417]. No proof of reaching the slide.
  The older normal route needed a lateral shimmy here; its run state
  was 8.352 s (522 ticks) later, so replay timing alone is no longer
  an aligned control past the last grab. No controller retuning.
* Residual tag-boolean warning A3CB433D is not by itself the blocker.
  Cattle-car-exit-1 6375EBA5, installed +21780 (25 props) and class
  +1558 (40 declarations): +2759C reads the key at +275E0; absent.
  Isolated original 7D4400 returns false after 7D4584 warning. Controls
  902E1BD4/E85F9421 true, 871AAB05 false. Do not synthesize a tag.

### P238 · Inside-region setting and the in-place fallback

* rs-kill-jump-1 (E21EE31D, train-wreck-a-fg-ingame10.pak +11FD0)
  → ss-train-wreck.bin A5E92DDC +9C8, +27D8 FD1C5374 (inside,
  1155CC), +66EC, +112B4 → lambda +18A88, +34360 calls
  player-disable-flat-jump. 672124 → 15F480 owner 8F89203B, byte
  F504E7, true, priority 100, zero extension; expires only when
  end=now+9 falls below the current 300 Hz clock (15ECB0).
* InPlaceJump DC0ECC, table D80948 → +8 6C7F38 eligibility, +16
  6C6EBC → 6C6F48 → 4FD72C requests EED96072 (jump-in-place).
  tools/replay_nd_in_place_jump.py executes the hash-checked PPU
  against isolated RAM, supplying the single upward cast response.
  For fractions −1, 0, .5 and 1, only −1 with suppression OFF passes.
  This does not implement the original clearance query (mask 474) or
  prove behavior of distinct wall/heading/edge controllers.
* Divergence: ss_player.rs mirrored 1 in a short-lived host settings
  table, but player.rs always issued the neutral jump and upward lift.
  P237 direct tanker checkpoint, fresh profile, 242 updates: enter
  1.600 s, E21EE31D/660027D8 native at 2.86 and 2.88, no stick,
  Cross T180. jump-in-place at 2.880, Y 16.771 → 17.306 at T189.
  This is separate from the earlier held-W walk off the car.

Implementation and paired result: ss_player.rs sends the setting to
World::suppress_in_place_jump; adapter.rs keeps the 300 Hz expiry
and passes the live decision to player.rs. Only the unforced, neutral,
no-target fallback queries this setting. An installed +18A88 fixture
confirms immediate, +9 and +10 expiry; 47 targeted and 217 regular
Release tests passed. Private P238
9dab54c3ebc8f9b87e3d8d6f21d2f819847002be0a44c7fe29293c689d3c38b5,
p238/neutral.json, p237-flag and p238-flag. Same authored inside
event, times and Cross: no jump-in-place in P238, Y 16.771 at both
T189 and T220. This does not globally suppress directional jumping.

The old absolute replay is preserved separately. p238/aligned.py
uses the last completed climb to map P63 natural and P237 direct
ticks. Removing the P63 origin 42695, the tanker task, climb-onto-
1-75m^run, camera rail 8 and run (54841/54909/54922/54933 in P63,
11624/11692/11705/11716 in P237) all differ by exactly 522 ticks.
Keep all 156 input events through T11018, omit the unneeded lateral
shimmy controls, subtract 522 from all 44 events starting at T12225.
First changed input at T11703. Separate route, not a pass on the
unchanged track or a teleport; p238/aligned.json SHA-256
5ccc77f46acec3e8d65b3c356c3982e9247f997f153789deb42a6e31d6bfa152.

Full phase-aligned P238 result: 14,900 updates from the burning tree.
The complete nd-boundary and nd-move-body streams T5700..11702 match
P237 (concatenated SHA-256 e72d2c59d43fe028cb605c03bb4a19398df8fce28354f41d5ecbbc2030b3d7b6).
The 92.688 s and 168.128 s windows passed; tanker at 185.984.
Aiming 187.472, aim-run-forward 187.680, idle 188.336. At 188.656
**already falling**. Cross T11806 (188.896) at [−12.529,15.177,−70.134]
is 15 ticks after the fall state; T11817 rs-jump-down-2, not the
historical -1. Death 189.712, 195.152, 200.592, each reload +1.984.
Ended on tanker [−14.0553,16.7714,−68.6417]. One earlier A3CB433D
warning. Neither the old nor the phase-aligned inputs reach the slide.

### P239 · Tanker deck: distinguish action selection from support

1. BasicJump DC0EE4, constructor 6C8268 → 6C7368; D80A68+8 →
   6C84E8, nonzero heading input and no optional candidate supplied.
   D83608+4 → 6FC5A0: 6C5258 sphere casts r=.2, mask 282.
   With F504E7 active, an extra obstruction probe is submitted from
   1.5 m up for 3 m along heading. Then a 4 m (otherwise 2.5 m)
   downward probe off the end. The result matters to 6FBB20, not a
   blanket veto on every jump. Original PPU with both flag values,
   supplied static spherecast pairs at the old run-jump-long position
   and P238 T11771: active path misses twice, eligibility returns 1
   either way. Not a live-world test: heading supplied, no optional
   candidates, dynamic bodies, actual winner or control scheduling.
   Separate launch D80A68+16 → 6C82D8 → +128 6C7740 → 6C783C:
   0, 1.99, 2 and (1.6,1.2,0) at actor+576 request 47B1DCB8
   (idle-jump-long +12B18); 2.01 and vertical 3 request 0D00228C
   (run-jump-long +12BA8). Host uses the latter for all directional
   basics. Do not infer +576 from measured horizontal travel (P197).
   Private p239/basic.py, supply.py, top.py, action.py.
2. First missed stance: T11771, Q released, idle, horizontal step
   (.027,0,−.029) reconstructed from adjacent rounded boundaries.
   Input foot (−13.290,16.758,−69.757), static center 16.757648.
   The old contact_at at the legacy destination reads 16.611614,
   outside the existing grounded branch. T11772 Y 16.755; T11773
   center 7.531788. Only the lower ball overlaps 6064/6120, PAT
   0x11, no upper. The normal active 63B840 → 546230 → 545F7C
   (P198, P201) is not conditional on an upper overlap. On the
   supplied stationary/moving pairs, 544E18, 5432C8, 545C38 give
   (−13.26521,16.77104,−69.78687) supported by #6064, normal Y
   .986. The same standing decision survives with 545C38 queried at
   the unadjusted horizontal destination (separate from Move), as
   used in the +4-clear 54660C case. No proof of a live +4 byte.
3. Twelve isolated steps T11769..T11780, not integrated trajectory:
   both supplied series have 545C38 standing through T11775 and
   false on T11776..T11780. T11775 full Move normal Y .712 on
   .15, others miss. T11776 full Move #6120 normal Y .397 on .15,
   others miss. These are bounded installed static results, not
   evidence that waiting until T11806 should work. On host the
   matching body_move already returns the supported response in
   isolation; level_wall_move demands upper overlap or a prior
   body_move result, so the route never asks. Private p239/stance/
   paired.json, unadjusted.json and host. No prospective fix may
   force support after losing the actual contacts.

* Independent cross-check on the cattle exit, T8260..8270 P238:
  same rising lower PAT 0x0E, no upper. At T8262 old translated
  center 3.297785 versus foot 3.358. The first 545C38 sensor hits
  #5504, normal Y .990; #5499 and #5504 on the others. Original
  isolated standing 11/11. Host body_move in isolation, provided
  the actual lower start: 11/11 agrees on standing; maximum position
  difference .995 mm. On the tanker 12/12 (7 supported, 5 misses)
  with maximum supported difference .006 mm. No conclusion about
  the live motion-owner command or how much longer the actor can walk.
* Only when the old grounded level controller would lose the
  center, with no prior registered step, no carrier, no non-additive
  script or aim ownership, allow the same lower-only body branch.
  Recheck native foot support at entry; the positive initial overlap
  alone is insufficient. Reject competing prop starts and keep both
  final move_standing and next-tick verification. Replace legacy
  displacement from the original foot, not a second step or a height
  adjustment. The existing legacy landing predicate is a host routing
  guard, *not* a proposed extra retail rule. This bounded integration
  does not yet put every ordinary walk on the original solver.

**Two independent checks; the integration is not accepted.**

* P238 held fixed (9dab54c3). From the phase-aligned input only Cross
  moves from T11806 to the nearest still-supported approach to P63's
  successful launch point, T11771, with W unchanged. Full track
  7ca1b1b40f44b5beb62c33680bee17453dd2568171699e68986d3c59539e91e3,
  from train-wreck-burning-tree, 14,900 × 16 ms, fresh isolated profile.
  This is a distinct physical input test, **not** a repair by P239.
  188.336 run-jump-long [−13.29,16.76,−69.76]; 188.752 rs-jump-down-1;
  189.024 rs-cam-path-wash-ent-1; 189.344 rs-compensate-2; 189.424
  rs-start-flash-1; 189.664 jump-long-land-run [−9.87,13.99,−74.16].
  On T11856 and T11964 W produces .0766/.0762 m commands, but the
  head sweep admits zero each time. The P63 landing was elsewhere:
  [−8.63,13.66,−73.29]. Ends on tanker [−8.146,13.902,−74.182].
  Not a continuous crossing or proof this is the intended input.
* P239, 48 narrow and 217 regular release tests passed. Private build
  45845bb62cadf8bfb898f32de5002a6e6498cd3e8fdafec035a3fbd4f4de0a10,
  same deck track. First two lower entries are much earlier on
  descending ground. Using their actual pre/command inputs, re-run the
  original isolated static pairs (p240/window/paired.json). T2072:
  [7.15149,3.48224,−12.50631], standing #15941, #15940, #15939.
  T2160: [5.70552,3.20186,−14.62262], standing #38303, #38303, #38302.
  All six PAT 0x20000; both post positions agree with the host to
  displayed precision. This establishes neither the correctness of the
  inputs delivered to the solve nor the following camera or movement.
  Rail FB7C9FAD starts one tick earlier. S+A at 51.504 now elicits
  run-180. Cattle-car at 54.688 instead of 53.504. The fixed track's
  W at 55.872 is now before the camera's 56.704 release, not after it;
  the actor retriggers rs-cam-path-burning-tree-1 at 56.224.

### P240 · What the original requests on a BasicJump ground landing

* Stock code check: python3 tools/replay_nd_ground_landing.py EBOOT.elf
  (owner's BCAS20097 ELF). Seven pad samples and 40 selector cases,
  SHA-256 ea455c8b252e8c4fce4e0eea4a76bd107fdca2597e3ec0cab204ec22d3e96dc4.
  Isolated instructions, synthetic owner with timer, arbitration, actor
  access, notification and allocation boundaries supplied, not retail
  world execution. No interpolation from clips or appearance.
* 6F12D8 → AD2BC (left, .5, 1) → 920B8, virtual D82EE8+44h →
  6EEABC stores radial amplitude in controller+188. At +48h, 6EFEEC
  loads it into F1 at 6EFF20 and calls active task+0; BasicJump
  D80A68 → 6C7A78. Before jump-long 7A92466E, 6C7BBC caches the
  amplitude at task+100 on the update path with no alternative
  receiver. 6C7DEC sets task+96, so this is not a fresh heading read
  when the actor touches the ground. Radius .5 is zero, .501 gives
  .001999974, .75 gives .5; (0,1) and (.6,.8) give 1.
* 6C7F1C / 6C7DC0 load that field → 6FF790 / 6FF8D4. 6F5F24 registers
  GroundLanding, priority 2, F750A8, D83088. D83088+0 → 6F5808 checks
  nonascending velocity and 540A24 support. D83088+8 → 6F54F0,
  6F5568 active state, 6F55A4 / 6F55AC actor+576 lane 1, DC2390
  −5 m/s. For a regular jump-long, nonzero cached drive and Y > −5
  requests 01370F40 (+12CC8); Y ≤ −5 requests C99EE3C6 (+12D10).
  With no drive the corresponding requests are DBCC08B2 (+12C80)
  and 5A870D74 (+12C38), in that order, not inferred from their
  names. Both rope mid states 4AA4878C and 3D11A5EB select 7EF8138B
  instead; 672D6EA1 sets a separate flag. These are not the ordinary
  fall grade or the script's force-hard-land setting.
* Host player.rs used only the current heading to choose run or idle,
  omitting both the cache and the split. The regular and hard moving
  landings have distinct graphs with the same authored auto → run
  destination (+A78C8 / +A7B3C); neutral auto → idle (+A7430 /
  +A76E4). Whether a changed request affects the wash obstruction
  remains unknown; motion and contact are independent checks.
* P239 full 14,900 × 16 ms **failed** before the squeeze at
  [−3.9958844,2.1590629,−35.6310844], still on cattle-car. This is a
  regression of the retained input, not deferred acceptance or a
  successful tanker retest. Preserve the P233/237/238 baselines.
* P240 caches BasicJump's selected input before the state switch
  and passes pre-support Y velocity to the four requests above. Local
  installed graph test changes the stick after the decision and checks
  the landing pose, auto destination, −5 equality, both signs either
  side and no input. Release 49 focused and 217 regular passed. The
  six graph cases are not an end-to-end run.

### P241 · First camera-owned discontinuity after the recovered contacts

* 3,615 × 16 ms, same 7ca1b1b4 input and fresh profiles. Matched P238
  and P239 both reach [2.240,2.697,−29.884] with no travel against the
  contact under W; visible scripted rail FB7C9FAD, four keys, .75,
  started at 36.608 / 36.592. At T3216 facing +1.863 / +1.864 rad.
  T3219 S+A triggers the host run-180 request only in P239. At T3228
  speed 1.850 / .441, and camera release 55.520 / 56.704. The second W
  is thus under a different camera. The approximated player.rs
  absolute-angle > 135° branch is **not** retail evidence. In particular
  63F1E0 → 63CAD0 additionally tests state, active context and a
  dot of −.6 (DBCAEC); 638FD4 is a separate selector. That does not
  justify changing one angle constant or suppressing this one turn.
* Original BCAS20097: 352E94..9C AB040CDB → 35315C → 3531C8/CC
  (r9=1), 353018..20 EC5E3B7F → 3531DC → 353248/4C (r9=0).
  Both call 3691BC, store the mode at +304. In 367720 the mode
  dispatch 3679E4..A08 bypasses the 368130 damper for mode 1.
  This is a lens producer difference, not a pad source. See P203
  for 35C740 → 3432D8 and E19CC consuming the same EDF300;
  no second orbit at that boundary. The independent 64B7B8,
  movement filters and action selection downstream remain separate.
* Host ss.rs camera-enable → Stage::camera_rail → Stage::sample_rail
  → presented camera_view handles both paths. But ground_input used
  this basis only for EC5E3B7F; in AB040CDB it used the hidden follow
  orbit which also adjusts under walls. Actual spline FB7C9FAD is in
  pak22/train-wreck-a-fg-ingame10.pak (+C408). Only ground, pad
  enabled, non-directed, non-semi, non-named rail control is in
  scope. No claim that correcting that contract preserves an input
  captured with a different lens, or that retail follows these positions.
* Installed rail fixture: unblended settled (not an as-played retail
  trace) at [4.990,2.375,−24.212], W maps to (−.298614,−.954374).
  At [2.240,2.697,−29.884] W maps to (−.648976,−.760809), S+A to
  (−.079078,.996868). Reconstructed both lens quaternions from
  forward/up; actual installed PPU E1BE0 + 57A9AC supplied with the
  same lenses, two actor bases and compensation 0/1 (fresh gate).
  16/16 within 3.48e−7 of host. Private p241/ppu-follow.json SHA256
  f5f1b59d181baaf30eda37591e25a44f4c8356cdfb8d6e85ed1cc775b80fd8ac.
  Release 53 focused including DAMPED and FOLLOW and 217 regular
  passed. This is a projection comparison, not contact acceptance.

### P242 · Separate movement-row permission from the lens

* T3216 and T3228, P238/P239: both authored movement slots report
  3808481689 (walk-hurt); current state immediately before S+A is
  run. 640770 at 64107C and 641988 at 641DF8 call 63F1E0. With
  drive and active state 25A767CF (run), 63F2EC → 644E54 reads
  actor+1296+12, 644CE8 scans installed +FC4 (108-byte rows,
  +64 ID). For the assisted turn, 63F334 checks 63A6FC (run
  +9188 → 1F2B0 +236 = 1), 63F398 checks the forward dot and
  63F3D4..D8 separately rejects movement+80 == 0. In that case,
  63F3A4 → 63D748, run → 63D92C / 4FED6C requests 25A767CF.
  It does not issue 5182722B. Idle includes different logic.
* Raw walk-hurt +5468, index +76 = 14, +80 = 0. walk +4F58 also
  has 0; run +4E80, run-hurt +5324 and run-fast-hurt +54D4 have
  1. 63CAD0 → 638FD4 is a separate 8-way selector (22.5°, 67.5°,
  112.5°, 157.5°, side exchange via 527BFC). Do not assume a
  nonzero row means the caller must queue run-180, or that pose
  side, phase, mode producer or other animation owners are known.
* Private p242/turn.json SHA256
  432c76da7b81d7e5c6e9ebd285d360fcf49669005cf4d6a479f89819fc2525dd:
  5 installed movement rows × 9 nonzero directions on the isolated
  original 63F1E0 path. Includes 134.99°, 135°, 135.01°, 180°.
  Supplied run state, its installed custom record, +224 command,
  identity transform, simulated clock, mirrored flag off. Stubbed
  owner/asset lookup, name lookup, event queue and allocation.
  Each walk and walk-hurt case keeps the run request, independently
  of that tiny angle change. Separate 638FD4 fixture, both mirror
  choices, 200 samples, p242/selector.json SHA256
  27835eca11e632c9bd68f5c985ff3be26827267e5c4c67c44a9ec2004cfc34c3.
  Host Graph::load only keeps +64 and +76, and player.rs decides
  a running reversal solely from |relative| > 135°. First prevent
  that request where the installed row prohibits it. This does
  not resolve the positive case or override world movement.

* P242 test result: `tools/replay_nd_ground_turn.py` against the
  retained installed ELF and anim-player.bin reproduces both output
  files. 54 targeted installed/owner regressions and 217 ordinary
  tests pass in Release. No distinct P242 route result yet.

### P243 · Follow rail to valve cut: ownership of the movement basis (pre-edit)

* Same P239 deck input on the private P241 executable: W now
  reaches rs-tree-burn-4 at 46.656 (2916 × 16 ms), rather than
  arriving after SA (53.504 on P238). At 46.656 camera-disable-all
  then camera-enable(175F1995, BE348D4D, 0, 12). 46.688 still W,
  run-180. The changed task is not a stage reset. The new 2118F0AD
  movement type (walk-fast-hurt, anim-player.bin +5540, index 16)
  also has +80 = 0. Preventing the turn animation does not address
  the separate reversal of the movement command.
* train-wreck-a-fg-ingame10.pak +1C1C0 = cam-burning-tree-valve-2
  (175F1995), +1ACE0 = cam-burning-tree-valve-1 (1A1C3F4C).
  ss-train-wreck +34D08..34E30: first a fixed shot, second
  E3B546DF with 2.0 at 47.664, releases at 48.672. Do not confuse
  the two controllers. BCAS20097 14C908 → 356770; 352E28 fixed
  selector → 343870 reads the spawner axes. The second controller
  uses a different virtual initializer; exact blend is not proved.
  The P241 trace has allow-camera-cut-compensate on every tick of
  the shot (including T2915..3045). 142674, 142698 TOC
  *(*E0FF74−31664) = EAF414, 1426C8 / 15F480 writes the setting
  FAA7265B with 9-tick expiry. E19CC reads EAF414, uses shared
  EDF300, conditional E1720 (see P203). It does not clear the saved
  input orientation on a camera type change. On the host,
  Stage::ground_input clears ground_view for every fixed spawner,
  even while the setting and ground controls are active.
* Original E1BE0 → 57A9AC, two settled P241 FB7C9FAD samples
  then the actual +1C1C0 quaternion, W, direction change, release,
  age controls, two actor orientations, latch on/off. 112 rows,
  p243/ppu-latched.json SHA256
  cb1e87a75d612d120ebe45a6d9e219d444669cb6b98af0a8b8e6597bf987a5d2.
  E.g. the [2.24,2.697,-29.884] control holds (-.64898,-.76081)
  through tick +900, switches to (.98352,.18080) at +901;
  disabling compensation switches immediately. This is an isolated
  input proof, not an original play trace or the exact moving rail
  sample, impulse or additive pose.

* Superseding observations: the *unmodified* 14,900 × 16 ms deck
  validation on private P241 SHA256
  7d5b7a72ca817b1672c9598971bb1b4e3015deb6c84da2352abaf705973ac208
  ended at train-wreck-cattle-car [-4.00817,2.16834,-35.53635],
  no VM errors, no squeeze. p241/p241-deck/run.log SHA256
  a726e1b6fd7a460f37917b33414d1d0278b96ce310acfa3b12f937a74a50e50b.
  Early key arrival and matching an isolated original branch are not
  full-route acceptance.
* The fixed shot now calls GroundView::motion using the submitted
  camera fed by Stage::camera_view, with the same permission and
  300 Hz age guards as the rail. No interpolation was added. Two
  actual installed rail samples through script natives into the first
  valve spawner, on/off, held/released/rotated stick, ages 5/900/901.
  P243 extends tools/replay_nd_ground_turn.py with walk-fast-hurt:
  54 turns + 240 selectors, matching all 45+200 prior rows. Host:
  54 targeted and 217 ordinary tests pass in Release.
* **Full control did not finish the route**: unchanged deck input
  7ca1b1b4… over 14,900 × 16 ms from train-wreck-burning-tree,
  private c077ed339943e3d98ffb65e3361396443742f02073c1036c93e1263bc0529bcc.
  At 46.656 s rs-tree-burn-4, W holds heading −2.087 instead
  of reversing under the fixed cut (P241 at 46.688). Oil-right
  at 47.584, turn-off-fire at 48.624, S+A at 51.504 now backs
  away. It recovers by normal movement: cam-path-cattle-car-1
  at 70.224, no-roll-1 at 78.288, squeeze at 80.000 and camera
  release at 87.072. Fourteen consecutive script landmarks including the
  linked clips agree with P238-deck plus 772 ticks. The unchanged
  T5080 key arrives *during* the squeeze. Final task cattle-car,
  [7.94685,1.96819,−47.27664], no missing natives or VM failure,
  one empty VO argument diagnostic. p243/p243-deck/run.log SHA256
  7023f59a21dc97a4b22c714b81554bc4e9d57b889a880ea311ad7f937e6c8c7d.

### P244 — second valve shot is a pivot, not another fixed camera (audit before edit)

* Script `ss-train-wreck +34D08..34E30`: first cut is fixed (P243).
  The next enable at +1.008 s in the P241 trace is
  `1A1C3F4C E3B546DF 40000000 0000000C` (pivot, blend 2 s).
  It releases after only about one second. The second camera's presence
  does not explain an earlier turn at +32 ms. The host mode dispatcher
  in `ss.rs` previously treated this mode as an inert spawner lens.
* BCAS20097: 14C908 → 356770 → 353C48/353AE4 loads the
  camera.bin F0B7F216 common block (+42D0) then 33E164 reads the
  spawner's EFFA69C5 local target, 6FBD6D25 FOV, eye and basis into
  +10/+20/+30/+40. Camera cam-burning-tree-valve-1 is in
  pak22/train-wreck-a-fg-ingame10.pak +1ACE0, FOV 75, no offset.
  The default actor comes from 575744 (F40424). 352E28 mode E3B546DF
  → 33EAC0 / 363544 (CameraControlPivot, vtable D6BF18), slot +98
  → 3639DC/3634E4/363464 captures checked actor, configuration (+104)
  and eye (+304). Slot +70 → 36370C gets actor vtable+44 then
  88468 slot 2. Eye stays fixed; forward points to slot + rotated
  local offset with Y up (12350); 3573C0 consumes FOV.
* F40424 player vtable D72488, +44 F36EC returns actor+316's
  64-byte store, created via 52C614/88950/88364. 883D8 reads +32
  when byte +56 bit 4 is set. +188 52A674 refreshes this slot;
  +19C 5786C4 falls back to 5291C4 on no event 9E2C1D8F answer.
  Ordinary untagged path: actor position + Y*(1.3+min(0,0.5-1.5*f))
  with f the previous valid support fraction, not this frame's.
  The next query at 6C4620, captured at the actual call boundary,
  starts +0.7 Y, sweeps −1.5 Y at radius 0.2, mask 011E.
  3FFEC damps Y at 5…10, 172D78 damps XZ at 20 for ordinary
  Move. First sample initializes, distance over 6 snaps the position.
* Original isolated experiments `p244/{pivot,cast}.py`, with supplied
  focus rows or a controlled fallback actor and query results in
  emulator RAM, never a rendered PS3 capture: 18 lens rows (two
  spawner poses × three offsets × three anchors), 110 support/clock
  rows. Maximum absolute vector error below 1e-6 using double-precision
  reference arithmetic. Unresolved: actor event overrides, moving-parent
  deltas (5418F8), special tags, full mask parity in the collision backend,
  camera blend-out, scheduling relative to the live retail game.
* Implemented the placed player pivot and unparented ordinary
  Move focus clock in camera_rail.rs, ss.rs and adapter.rs. Tool:
  tools/replay_nd_pivot.py; 57 targeted and 218 ordinary Release
  tests passed. Private SHA256
  4499bae234f013d81e5feb2343bf9f4fec86ba3197468ca1e71fda0cec2c6e60.
  The next control is explicitly **event-aligned, not identical
  absolute input**: unchanged through T5000 (W), append the original
  deck events after T4228 shifted by +772. p244/align.py verifies
  the 14 anchored events. squeeze.json SHA256
  617690b36a8c7904758d33eae6dd5b0d7786274ccdb3f69a493441a6e1005342.
* P244 finished 15,672 ticks at 16 ms from burning-tree (not a
  fresh save from title), p244/p244-squeeze/run.log. Of the two
  camera owners, 63 pivot samples 47.680..48.672; squeeze 80.000,
  camera return 87.072, lock 133.904, exit door 135.504, flaming
  boxcar 144.480, rs-boxcar-combat-5/-2/-3 151.728/152.640/154.752,
  ordinary climb to tanker 198.336. Jump from (-13.29,16.76,-69.76)
  200.688 reaches rs-jump-down-1, wash camera, compensate-2 and flash;
  jump-long-land-run-hard 202.016, run 204.000. Still only tanker at
  timeout (-5.626,13.694,-73.482), no fatal script error or unknown
  native, still an empty vox and tag A3CB433D errors. NOT chapter
  continuity or combat acceptance.

### P245 — BasicJump GroundLanding owner and separate motion curve (before edits)

* Failure boundary in that trace: T12627, support 714/1, center
  floor y=13.896773. No registered Move until T12750 (run). T12627
  ..T12749 translates ~1.5 cm horizontally despite the stumble;
  on T12750 the delayed lower contact 714/0 PAT149 pushes by
  (.271165,0,.242911). Analogous in p239/p238-deck T11855..11978.
  player.rs forces 0.1 for all four requests, Animator::present
  reuses the visual weights for a mean clip speed. adapter.rs
  foreground_move_state excludes these requests; on this contact
  the horizontal fallback consumes no forward command.
* BCAS20097 EBOOT.elf: 6F54F0 allocates a 28-byte D72208
  request, D72098 motion owner and D72798 task (+1C motion, +24
  request); D720C → 527A2C → D79F8 slot 0. D8538 (527630,
  52D66C, 5290B8) ticks it. State 3 from 5258EC does not remove
  the last node under the ordinary zero slot flags: mode 1 still
  reaches 525208 → 4FD9E8. That function takes actor+592, zeroes
  positive Y only, computes actor+576 via 54317C and uses 546230
  / 546174 → 545F7C with r7=1, the full body, not 63BC5C or a
  head-only sweep. p245/proof.py controlled slots and actor, QEMU
  with allocator boundaries, intercept before 545F7C: 48 samples
  across the four request IDs, two dt's and six supplied deltas.
* DC237C / DC2360 are .2 and .4. Separate original 4FCE28 →
  2E7B88 / 2E7C38 → 2E6C58 → 2E6B20 → 2E67C0, stop at 2E3610
  dispatch (p245/request.py): phase 0, pose .2, motion .4 all four.
  2E291C / 2E29BC set the two clocks. 2E4318 → 2E2A5C → 2E5010 →
  2D6B60 → 52AE9C with supplied paired nodes and real actor27/proto
  align channels (p245/paired.py; 1,504 sample steps): +216 is
  the linear pose fraction, +228 the linear motion fraction.
  Local step = lerp of the two clamped per-tick align differences,
  then rotate into actor space. At outgoing normalized phase .63,
  first 16 ms for either run: local (.00001245,-.06453354,.08026545),
  pose .08, motion .04. This is NOT a full game timing capture.
* Scope: anim-player.bin +12BF0 jump-long, +12CC8 / +12D10
  land-med/hard^run-stumble and +12C38 / +12C80 land-hard/med^idle.
  No phase callbacks at these addresses. No extrapolation to rope,
  ledge or other tasks using the same animation name. Mixed previous
  owners at impact, active orientation overrides, exact live task
  lifetime and downstream tanker progression are not proven.

P245 implementation and verification

* player.rs Animator::begin_ground_landing / ground_landing_step and
  adapter.rs foreground_body_move use the two clocks, signed align,
  grounded body movement and the selected contact. Fallback remains
  for mixed or missing prior bindings. In the installed fixture the
  outgoing motion continues at step 17 although the visible jump is
  gone; checks cover both sides of the vertical speed threshold,
  stick reversal and all four requests. 57 selected / 218 ordinary
  release tests passed. Pinned private SHA-256
  d80dd96c85a7de6d24a236e2ae35e23ee461d3c2a72aff4eb9cf321e1995ae61.
* P244 and P245 p244/squeeze.json, identical controls, 15,672 headless
  updates from train-wreck-burning-tree. First visual weight .16 → .08
  at 113.072; rs-cattle-car-exit-1 113.536 → 113.520; 135.504 success,
  144.480 flaming-boxcar, 151.728 / 152.640 / 154.752 combat 5/2/3,
  154.864 boxcar track and 198.336 tanker held. On 202.016 T12627
  command (.032998,−.100587,−.058345) now goes directly to the lower
  714/0 PAT149; initial separation (.278696,0,.249658), immediately
  followed by 714/7 responses including (.040588,0,.534330). This is
  not evidence that actor approach or contact is retail-identical.
* P244 never entered these four regions. P245 212.064 wash-middle
  and jump-to-rail, 212.672 target-car, 212.704 wash-exit. Input ends
  214.176; final T15671 ambient-stand-a2 [−3.687,14.801,−77.986].
  No death, no missing native, no fatal error; NULL vox and unresolved
  assertion tag A3CB433D still reported. Does NOT validate hill slide.
  p245/route.py retained 174 events through release; from first idle
  T13448 [−3.693,14.797,−77.970] reinstate the stick P63 held at
  T55232 [−3.64,14.81,−78.02] and shift later P63 controls by that
  difference alone. Spatially close (~7.4 cm), different state,
  yaw and clocks; separate route, not fixed-input acceptance.
  p245/rail.json SHA-256
  a3f483454ca772421699ea6020553b2c2deba66ff2c9fb5a10b5c2bd2949a6d8.

### P246 — BasicJump before GroundLanding (audit before edits)

* P245 player.rs Controller::step directional request applied 4.5 m/s
  immediately, .1 fade, no +A6E8C predicate, used actor facing for
  motion while airborne. adapter.rs applied 9.8 m/s² from that tick.
  P245 T12543 200.688 yaw 2.48 Y 16.758; 200.944 jump-long Y 17.57:
  +.81 m during run^jump-long, before original ballistic ownership.
* BCAS20097 6C84E8 sets task+48 and normalized +64, 6C82D8 derives
  target +80, 6FF2E4 clears +32 (6FF8D4 / 6FF790 can install another
  owner). 6C7740 / 6C783C → 4FD72C, 4FCE28 → 2E3610 with supplied
  slot: phase 0, pose .2, motion 0, both requests (p246/request.py).
  anim-player.bin +12B18 / +12BA8 share 457C4CEA and identical +3C /
  +44 code and ID constants. The chosen binding, not horizontal XY
  displacement, matters. Their auto records +A6C74 / +A6E8C, conditions
  +DBBF8 / +DBCBC → +F9628 / +F9734 select jump-long at phase .9,
  not clip end. p246/{idle,gate}.py 2E3A50 and 2E7FC8: 14 supplied
  original cases including .899 false, .9 true, stop before installation.
* p246/paired.py: 120 original paired accumulation steps (both entries;
  supplied previous nodes and selected run^jump-long). 2E2A5C →
  2E5010 → 2D6B60 motion weight 1 even while first pose weight is .08,
  maximum vector error 6.04e-8 m. p246/pre.py: 2EB898 real proto ANIM
  +7CE410, 7 intervals / 30 Hz, 15 clamped samples per side per view.
  D71FD8+4=1; 4FE68C rotates actor+592 to task target relative to
  F39A8, calls 54317C, intercept before 5464D4. 120 samples, error
  <1.22e-8 m; whole clip local (±.055907,0,.723097) m. Do not use
  full-clip total as the displacement up to the phase gate. 6C7BBC →
  92AE58, F4B88 intercepted: 35 directed yaw samples, shortest-arc
  fraction 5dt, error below 2.7e-7 rad for dt up to .2.
* 6EFD38 checks the newest 7339D08C node. On 7A92466E, 6C7DEC sets
  +96, replaces slot 0 and calls D80A68+140 6C74D0. 6C7E94 →
  6F1F48 → 6EFB34 records velocity +128, position +144, clock+176,
  acceleration +196. 6C7EB0 → 6C7CD8 with +32 absent → 6C7ED4 →
  6F007C / 6F0800 and +132 6C7448 → 54317C; intercept 5464D4. Use
  p246/arc.py (not the earlier lift.py with supplied zero origin).
  54 cases with nonzero origin, three headings, 3 multipliers and six
  times: P(T)−P(T−dt), T=elapsed/300, P=origin+v0*T−Y*5*T²;
  v0=multiplier*(5*heading+Y*2.75). Max difference 5.73e-5 m/s.
  Default at F504F4 is 1 (577EF8, 5780F8, 578270 → 15FD54). .9 is
  an override (67219C, 5BE17C, 62A01C), not a fixed speed.
* Unknowns for integration: live winning child in +32, dynamic
  multiplier, exact host tick ordering across task vs graph dispatch,
  actual +576 selector where no producer is known, and collision.
  5464D4 → 5462C8 uses 544E18(...,0,0) and 545C38, **not**
  545F7C's grounded (...,1,0) + 5432C8 path. The probes stop before
  those contacts; no new retail world-position claim.

### P245-rail — preserved continuation baseline (P245, not the new P246)

* Pinned private release SHA-256
  d80dd96c85a7de6d24a236e2ae35e23ee461d3c2a72aff4eb9cf321e1995ae61.
  The p245/rail.json track described above retains p244/squeeze.json
  until the wash exit, then re-anchors the later P63 inputs. It is NOT
  unchanged P63 or a run from the title. p245/p245-rail/run.log:
  15,672 windowless, silent 16 ms updates with fresh profile. Delete,
  Home, PageDown are right stick in pad.rs. No viewer or debug step
  (ND_DEBUG_TASK_STEP unset; inspection_step returns zero).
* 0.000 burning-tree 1F79E1FF, process 71; 46.656 cattle-car;
  144.480 flaming-boxcar; 151.728 / 152.640 / 154.752
  rs-boxcar-combat-5 / -2 / -3; 198.336 tanker-exp; 212.704
  rs-cam-wash-exit-1. Resume W 215.168, wash-back 216.320, actual
  run-climb-ledge-grab 219.504 (T13719), mid jump 219.664,
  rs-dyno-jump-success-1 219.808, ledge-grab-climb 219.936, next
  ledge jump 221.456, climb-up 222.688. rs-hill_slide-1 224.256:
  simultaneous player drake-washing-machine 17.33 s and 3 car slides;
  tanker-explode-1 227.056; drake-washing-machine-idle 241.600;
  249.600 movie-intro-flashback-chloe. Last update T15671 250.736:
  task started, movie=true, end_ms=352725. No prediction about the
  remaining movie/decode, audio or the Museum. The new movie session's
  empty warnings cannot clear prior gameplay warnings or imply AI parity.
* Reproduce with the matching build, empty temporary data directory and
  the 185 events actually in range below. Test fixture omits 28 later
  records outside this window; parsed event equality checked, SHA-256
  47fd05dba86c3d19a1a81ba87378a9a56a258fd16e6e11004763a4a89e1377a6.

```sh
ND_DEBUG_TASK_STEP=0 ND_TRACE_TRAIN_ROUTE=1 ND_TRACE_TASK_WINDOW=12400:15672 \
  "$PLAYER" play "$UNCHARTED2_ROOT" --headless --no-audio \
  --start-task train-wreck-burning-tree --frames 15672 \
  --input-track crates/crysirror-naughty-dog/tests/data/train-wreck-burning-tree-to-chloe-p245.json \
  --data-dir "$(mktemp -d)"
```

### P246 — directional preparation and free-flight commands

* Narrow reproduction `python3 tools/replay_nd_basic_jump.py EBOOT.elf
  anim-player.bin proto.pak`: 14 paired predicate/selection checks,
  120 alignment steps (worst rotation mismatch 1.214e-8 m), 108
  unassisted flight commands at 16 ms and 1/60 s (worst 8.865e-5 m/s).
  The 16 ms samples use nonzero +144; reduce cancellation in the host
  via the equivalent velocity form, not a second gravity integration.
* Native registry DBEC7C +12 → B50188 player-force-shorter-jumps,
  DF9EF8 → 67219C → 15F934, 4-byte override, F504F4=.9 until clock
  +9; 4D95EDB1 is the setting owner, NOT the script ID C4EAAA65.
  The unrelated 5BE17C / 62A01C owners are not synthesized. Host uses
  mapped heading for the normalized direction, not a claim about the
  available rail/target solver. Only direct, grounded directional
  requests own the new motion, not scripted jumps, in-place jumps,
  ledge launches or actors forced to a similarly named clip.
* The installed controller test steps actual animation graphs through
  14 preparation ticks at 16 ms. First pose weight .08, full first
  translation (±.01675774,0,.049583826) m, total (±.050660945,0,
  .694173455) m when time=.224 s; yaw, two launch multipliers and
  retained trajectory with the input reversed and setting expired
  are independently asserted. 57 selected (including installed)
  release checks and 218 default release checks passed. Guarded
  private player SHA256
  21d6fa0164e72339f5bad1ab1eb4d9caae44f86b7557ee6033c1de4f64090c70.

### P247 · BasicJump landing ownership, before any host change

* Local command: `python3 tools/replay_nd_jump_receivers.py EBOOT.elf`.
  6EEE08 → task at +184, D80A68 +56 → 6C6C30 returns false;
  5C23F8's unrelated generic falling grab isn't an extra receiver.
  During preparation (+96=0, +32=0), 6C7DCC → 6FF8D4 → D836B8+8
  (6FF28C) accepts only receiver category 5. 6F5F24 installs twelve
  receivers; 6F11EC returns the list. In this exact table only
  FreeRopeLanding qualifies. It is **not** a general release from
  a BasicJump to a wall rope, ledge or landing while preparing.
* In flight 6C7CF0 → 6EFDC0 → F3704 / 2D2CB0 (7339D08C) →
  2E4804 head +808 → 2E2718 phase +232. 6C7D08 compares to DC0E50.
  When +32 is clear, phase .1 is still closed, .10001 starts the
  full 6FF790 search (D836D8+8 / 6FF284). If +32 already has a child,
  6C7D18 calls its +12 regardless of phase. 16 original gate cases.
  At 6C7D50 the *separate* 6FBB20 (task+208+52) condition selects
  whether an unclaimed jump requests completion at phase >.9
  (DC0E60, nonzero result) or >.65 (DC0E58, zero). 24 isolated
  cases stop at 6C7D80 or 6C7BB8. No replacement for the real support
  test can be inferred from the animation clock alone.
* Original reverse walk 6FF5F0, priority fields +12: free rope and
  three wall ropes (9), hand (7), bar (6), chest (5), waist (4),
  knee (3), ground (2), vault (1), wall hit (0). Seven dispatches
  execute the original traversal and filters. Geometry hits at the +0
  methods are deliberately *supplied*; no claim as to which would
  win a particular live frame or as to the relative update order
  of scheduler and graph. Stop before executing the child skill.
* Host discrepancy: player.rs controller consumes wall rope before
  free rope, then edge or support, without the owner's phase gate.
  adapter.rs even retains a free-rope handle before the state choice.
  Keep collision itself distinct from accepting a landing action;
  forced animation, scripted arcs and bar releases are not evidence
  of a D80A68 owner.
* GroundLanding D83088 +0 = 6F5808: ten isolated vertical velocity
  and support combinations (including ±1e-5) agree with actor+576.y
  nonpositive **and** support at +768. The admission test does not
  itself constrain the PPU callback order in the live game.

### P246 matched run result — not accepted

The private P246 release completed the **same** 15,672-update run
as P245. The scene regressed. Cattle car 46.656, squeeze 80.000 and
entrance 100.464 are intact. T7014 / 112.224 s at
(-3.654,2.960,-50.384), heading -1.706 rad, matches P245. At T7015
P245 had applied immediate vertical lift (3.030); P246 is still
in preparation (2.960), enters jump-long 112.448 and lands 113.008
without crossing the object. The next press at 114.224 also fails.
T15671 is still cattle car (-1.152,2.812,-48.736), **not** Chloe.
Changing the BasicJump height or removing the wall is not justified.
The local Ground window finds the lower forward ray hitting PAT
0x40095, upper +1.2 clear, no X movement, apex 3.379 below the 3.924
crest. The question precedes the flight task: which owner should
receive this button?

### P248 · On-foot obstacle action selection (static and isolated only)

* Ground action 6F2EFC → 6F2A78 → 6EF5A8. 4FC568 → 4F6DE8 fills
  24-byte candidates. 4F6924 → 4F6848 masks Y with B125B0 =
  (1,0,1,1), clamps the XZ projection, then interpolates XYZ, not
  nearest-vertex or Euclidean 3D. The predicate gets the projected
  point at +12. Candidate broad phase itself is not reproduced.
* Execute 6C8168, 6CEB5C, 700BC8 with (1,65535); group zero at
  F73E38 contains 20 enabled entries. D82FB8+4 → 6F0D70 takes them
  from the last index down to the supplied minimum, dispatches +8
  for entries with enabled byte +28, stops on the first success.
  Ladder (20), wall ropes and stiff vine (17), TruckJump (16)
  precede Vault (15); VaultOver1M (14) is a different owner.
  BasicJump is 1, InPlaceJump 0. The short ground climb branch
  does not outrank Vault.
* Offline + matched-window probe: import the actual static edges
  18 (0x8012) and 19 (0x8010) from the foreground scene, T7014
  rounded actor position, unit input and heading above. 4F6924
  returns (-3.838105,3.924292,-50.474525) and
  (-3.748627,3.919062,-50.430531). No dynamic ladder, vine or
  wall-rope list, TruckJump override, equipped special carry or
  collapsing-building flag supplied. QEMU runs the actual reverse
  walk, not a manually selected winner. F75750/D836F8+8,
  701110 → 700210 / 7020D0 chooses #18, 7004F8 / 7023A8 #19.
  Intercept 6C5258 and supply nearest approaching contacts from
  the original HavokWwsSpherecast job on the retained local
  level triangles, not the whole world's filtering machinery:
  return sites 702C98 and 702D00 (radius .2, mask 474) miss,
  702D88 (.1, 282) returns triangle 5374, PAT 14, t=.188496292.
  702E04 reads bit 6 of hit+32; not set. Winner F75750, +160 = 0.
  With F5052E set, the same non-grab pair is rejected by 701110.
  This is direct evidence for a missing host action, not proof
  of the live console's full candidate set or exact frame.
* 29B6C on the result returns entry +48 (-3.568934,3.924288,
  -50.342060), exit +192 (-3.838012,3.924288,-50.474716);
  both world quaternions (0,-.849171,0,.528118). D836F8+16
  701DC4 binds the first AP to 7339D08C via 2E4B5C; >2.0 m/s
  (DC2994) selects run^vault, otherwise idle^vault. D836F8+0
  **6FFBB0**, not VaultOver1M's 700D20, tests phase >.8
  (DC2858) before directing a non-grab exit and binding +192.
  The observed host instead goes from walk-hurt to run-jump-long.

**P248 host and branch limits.** In adapter.rs, the grounded Move
candidate now reaches player/vault.rs before BasicJump or a ground
ledge. Preserve the direct 6C4344 pair intersection, world-space
entry and exit, and switch exactly at the skill's two boundaries.
4FDCF0 on D720B8 (+4=0) uses 54660C, not 546230: an AP step is
not a velocity to collide against the same front face a second time.
6FFBB0 takes the *current* jump-stick decision (6EEABC) when the
entry phase has passed .8. Non-grab vault^run and vault^idle release
after .3 via 6EE594, 6EFE10 and 6EFEC0; this is not the end of the
presentation clip. This scope does not cover the mounted, rotating,
grab, redirected crossing (>25 degrees), special skill or rope
branches. The fixture exercises ordinary level edges, not the
complete PPU query filter and moving/body arbitration.

**Original AP replay.** Run tools/replay_nd_vault_motion.py with the
locally provided EBOOT.elf, anim-player.bin, proto.pak and
anim-proto-hurt.pak in that order. Prebind a pair of installed leaves
and supply unrotated APs (0,1,-.3) and (0,1,0), a clock, state metadata,
and two sparse channels. Advance 2E7FC8 to 2E81C0; read 2D5C80 and
2D6408 against a separate sample via 2EB898. Entry uses walk-hurt
relative align, pose .2 s and motion .4 s. For exit the outgoing AP
is *also* absolute, still sampled beyond the handoff using the old
anchor, and both fades take .2 s. Compare the inverse reference
including its rotation (not simply minus the translation). 156/156
steps (six leaf pairs × 26 updates of 16 ms); largest error of the
reconstructed translation vs the original mixer was below 9e-8 m.
That is a numerical mixer check only, **not** an observed console
position accuracy or a demonstration of host live gameplay.

### P248 · Matched release replay, not a campaign pass

Private 2fbb37d5728d0ed59fa65cdc3548e3d3eea56d8bdd7dfac9762b9dfc5ba52b55,
same burning-tree checkpoint, empty profile, 16 ms, 15,672 ticks and
P245 input (SHA256 a3f483454ca772421699ea6020553b2c2deba66ff2c9fb5a10b5c2bd2949a6d8).
No change of input to clear the cattle car. All 9,122 traced task
boundaries T6550–15671 present. T7014 on the same foot: idle^vault
112.224 → vault^run 112.624. T7055 (-4.286,2.924,-50.456), T7060
(-4.382,3.002,-50.490) beyond the edge. rs-cattle-car-exit-1
114.816, door 135.504, flaming boxcar 144.480. The failed interaction
at T7179 still shows (-8.791,3.480,-51.637) → (-9.894,3.322,-51.391)
at T7180. Script handoff alignment/smoothness is **not** signed off.

The late segment still fails. Combat regions 5/2 at 151.744/152.640,
W+Cross T9635 (154.160) at (-18.966,3.514,-52.072), heading -2.823,
jump-long 154.384, jump-long-land-run 154.928 without passing the
second obstacle. At 156.752 the propane vehicle animation starts,
death 167.184, reload 169.168. A different walking approach after
reload *does* enter combat region 3 (194.400, T12150 at
-21.407,3.802,-52.783) without the jump. Death 204.096 and reload
206.080; T15671 still flaming boxcar, not tanker or Chloe. Keep the
preparation-free P245 result as history only, not a reason to restore
instant lift. Death timing alone does not prove which damage caused it.

### P249 · Injured vault leaves and the second decision

* anim-player.bin +44944, +44E48, +44FD8 distinguish row 11
  (run-hurt) from 14 (walk-hurt). Row 11 emits idle^vault-hurt and
  vault^idle-hurt even for the exit state named vault^run. Retain
  these leaves at the clip loader. installed_level_vault now checks
  three entry/exit pairs including the actual exit position. Guarded
  private binary 1ebad177c442b75c0764235281d07a48a3ac0f3f04ef3a9d5f94a3113a2d55b3;
  58 narrow release checks (including installed) and 218 default
  release checks passed. This is not a fix for T9635.
* Offline T9635 window: 14 supplied level edge candidates, original
  4F6924 projection, group-zero 6F0D70 walking the enabled entries.
  Vault 701110 rejects, as do 703380, directed 6C86C8, 6DA01C
  and 6C88AC. The 19th callback, D80A68+8 → 6C84E8, succeeds at
  F6E7C0 with target byte +97 zero. The 6FC7C4 down cast sees local
  face 2, normal Y .366754, before face 33173 (.957519). The nine
  6D9894 sweep rays at Y=4.814 encounter the near face; center
  fraction .174595, local triangle 1143, PAT 0x18011. PPU control
  code and original SPU narrow phase, **supplied** static hit records,
  rounded host input, empty posture query and no live dynamic world,
  actor state or broad phase. This supports the host action family
  but neither proves actual retail trajectory nor justifies adding
  a second forced vault. Camera-relative steering around the side is
  a separate playability check, not a matched fix to this failed press.

### P250 · Burning tree through Chloe, ordinary side approach

No further runtime changes since P249. P249 private 1ebad177, track
`crates/crysirror-naughty-dog/tests/data/train-wreck-burning-tree-side-route-p250.json`
(5f8ae7a9c8c07d31afc6fa48e6c3328b53bb976fefeb9968a938fd54317a965f).
Run `play "$UNCHARTED2_ROOT" --headless --no-audio --start-task train-wreck-burning-tree --input-track <track> --frames 15776 --data-dir <fresh>`.
16 ms per step. No state injection, debug camera, reload or skip.
The old P245 route remains separate. Same prefix through T9552,
split the right-stick yaw into two parts, walk around the side of
the second obstacle instead of jumping at T9635, then retime
T10062 onward by +104 ticks. This does **not** establish that the
old failed jump should work, or that every intervening interaction
is correct.

* Cattle car 46.656, exit attempt 114.864, second gate animation
  133.904. Flaming boxcar 144.480, rs-boxcar-combat-5/2/3
  151.744/152.640/156.192, door trigger 161.568, player and door
  paired actions 162.656. T10304 matches the P245 T10200 actor
  position (-22.158,6.369,-69.333); same again at T12647 vs
  T12543 (-13.290,16.758,-69.758). Routes do differ subsequently;
  the first dyno success region is reached **earlier**, 212.880.
* Tanker task 200.000; rejoin by T14120 vs old T14016 at
  (.499,19.080,-81.925); slide 225.920, explosion 228.720,
  washing-machine idle 243.264. Chloe flashback movie starts
  251.264 and is still active at last update 252.400. End-state
  script_errors=[] and missing_natives={}; not proof all transient
  diagnostics absent. Not a title-to-museum acceptance or an audio,
  visual or controller hardware check.

### P251 · Live BasicJump node underneath a located script

* P250 at T7179 (114.864), hero (-8.791,3.480,-51.637).
  `jump-long` has been active since 114.448. At the button edge,
  the first gate attempt starts. T7180 (-9.894,3.322,-51.391)
  instead of motion from the outgoing action; a 1.14 m step.
  Internal land-run starts 114.880. The host had not retained
  the previous jump when placing an actor on a new script root.
* Original BCAS20097 ss-global.bin +26320/+26340/+2634C check
  regions and aim. +27190 tag CED4A760, +271D0 get-spawner-locator,
  +27208 wait-animate (or +272C0 reverse and +272F8 wait-animate)
  request player, keys 2=.30, 4=.50, 7=locator, 20=posture.
  No explicit grounding check in those lambdas. The exit spawner
  is at train-wreck-a-fg-ingame10.pak +21780; pos-cattle-car-1 at
  +1C910 has no moving parent. This is not proof of simultaneous
  airborne eligibility in every upstream script / console schedule.
* EBOOT 2DB0C4 → 2DA900 +0C/+14/+34. Player 66FD00, +34 posture
  cases rejoin before 67000C → 2E7B88(FFFF) (clears pending, retains
  active) → 670028 → 7BFA10, 670058 → 2E7C38 type 1; no separate
  airborne veto inside this request path. For an accepted request
  the outgoing actor is not immediately replaced.
* Extend tools/replay_nd_pipe_entry.py with --gate <owner's unpacked
  anim-train-wreck-a.pak> alongside --player, --proto and --rail
  as in P190. Original anim-player.bin +12BF0 (0), +BC90 (1074),
  proto.pak +7CE390 jump-long (40 keys/30 Hz), gate package
  +100A40 cattle-car-exit-drake-fail (70/10). Three supplied outgoing
  phases (0/.32/.56), 20 samples each, 16 ms, identity binding.
  Existing isolation constraints apply: supplied node metadata,
  resolved leaves and actor, no collision, events or retail frame.
  2E4318/2D5F04 use the full three-axis align difference in carried
  actor space, 2D60F8 incoming AP, 2D6408 mixes absolute results,
  2D6B60 returns local delta. Max absolute yaw and Euclidean
  position/local errors <1e-5. Not a frozen pose, scalar velocity,
  timer retune or extra ballistic step.
* adapter.rs JumpCarrier and entering_jump_script retain this
  predecessor for the unbound mode-zero waiting case only. Both
  region/camera and submission use the same pre-move frame. Keep
  only a resolved full-weight single leaf with enough keys left.
  The successor's pending land controller is not the outgoing pose.
  Installed test compares the three mid-blend poses to the original
  outputs, rejects a phase passing its last key and a different exit
  mode. Release 59 selected (incl. disc), 218 ordinary checks pass.

### P252 · P251 through Chloe and the first real post-wake departure

Private 0b49048954a3e2bf370d0a3c6d05538864600629ed64803bdba91facc6387ab7.
The first run disconnected at T11332. A new profile restarted the
same track (461cc341cd5fa4aafd7c8e99cbd3c5d7216cfc0477c69110fa606937117a20ea).
The P250 side track through T15775 is unchanged, then P63's ordinary
wake-to-sewer tail placed at T22144. No debug changes. No world edit
after P251. 16 ms updates, headless, no device audio.

* Compare P250/P252: same buttons on all 9,225 common samples from
  T6550. T7179→7180 step 1.14109 → .07944 m, largest step over the
  next 21 intervals .19031 m. First departure resolves by T7199.
  Do not claim identical downstream positions: 884 sample deltas in
  all, a further millimetre at T9043 grows to .699 m at T10001.
  Last differing sample T10166. Flaming boxcar 144.480, combat
  regions 5/2/3 151.760 / 152.640 / 156.320, boxcar event 156.432,
  paired door 162.656, tanker 200.000, dyno 212.880, slide 225.920,
  explosion 228.720, wash idle 243.264, Chloe movie 251.264.
* Original DC1 tasks.bin: BC0CC7F4 → 4BF2360E → 01C7E6B4 (level
  train-wreck-b, script 1F79E1FF) → 1C6B76F1 → 11285028 → F48B464B
  (end lambda 1B168), then node museum, start 1D0FAEAF. Compare
  task.rs next, adapter.rs game_next/enter_task. ss-train-wreck
  +309FC, +30A38/40 (14D574), +30B84, +30E84 drive idle, input
  test, sit and rise. On P252: wake task 354.400, idle 355.632
  (64 ms later than aligned P63), sit 356.864, get-up 363.568,
  boxcar-1 368.576. At 369.024 both at [37.45,8.99,-70.25]
  but W now gives idle-run-b, not P63's idle-run-r. Cross at
  372.848 x39.75 rather than x41.44; not inside the jump setup
  region on the active input. Re-entry 373.104 is too late.
  Original rs-fall-to-death-11 at 374.304, death, reload 376.320.
  A second attempt after reload did select the target but from
  [41.93,8.69,-69.06]; still a death, not a rail-grab pass.
* Repeated reloads and the stale suffix are **not** a success.
  P63 is historical. Do not change the lens, target, launch speed,
  gravity, grab volumes, fall test or camera release to pass an old
  sequence. P203's proved input source changed how it must be played.

### P253 · What an unclaimed jump can return to

Before changing any more movement code: `python3
tools/replay_nd_jump_receivers.py EBOOT.elf --disposition` supplies
the graph head, no-child result, predictor and below-body support.
Twenty isolated BCAS20097 outcomes. +260 zero requires phase >.65,
nonzero >.9, not ≥. 6C7D50 → 6C7D80 → 6EE594(1) sets F75098/99.
D82EE8+48 → 6EFEEC and 6EFE10, D80A68+4 → 6C6D6C returns.
In 6F1548 → 6F16D4 → 6F17C8, case zero 6F1A8C → D82EE8+54
(6EEB8C) → D80A68+20 (6FF2F0, no child) and 540A24 distinguish
support. No support gives 6F1A6C → actor D72488+220 → 5BDC2C
(Fall). With support, +1AC → 64948C. Stop before executing either
next owner, not a measured console trajectory.

At P250 tanker T12647 a supplied −13.29/16.758/−69.758 origin,
heading .917896/0/−.396822 derived from later flight, 6C84E8 →
6FC5A0 and 6C5258's radius .2 mask 282 on the relevant static level
pairs give no initial candidate for either F504E7 value. The host
retains jump at T12714 while already unsupported. This is not
evidence the original prediction, pose phase, dynamic world or
later receiver search would be identical. No timeout retune.

### P254 · Recovering an actual input path under the active camera

Installed ss-train-wreck +391E4/+39270 enables 119C1F70/EC5E3B7F.
train-wreck-b-ingame10.pak cam-wash-back-0/+A1E0 and -1/+A290,
middle +A150, exit +9BB0. rs-jump-to-rail-1 (+5230, planes +5260)
rides wrk-passenger-car-02 (+B8D0). +5578 set-player-jump-spawner
targets 2C810A91 (+BD70, pos-post-wash-rail-jump-1) on a different
car, wrk-box-car-02 (+B680). 67314C F50548/6C84E8 → 6C8668 →
6FEB08, 6FEFD0 → C0E60 → 7FA3C use the parent horizontal locator
and a dot threshold (40.107 × π/180, not its cosine). Host ss_player,
adapter and Stage::holds_point: on P251 the feet are still below
the setup plane on Cross, not inside it until 18.784. A successful
catch does not by itself prove the targeted receiver was selected.

No code change. P251 direct train-wreck-boxcar-1-wake-up at 16 ms,
silent/headless: P203 reads the lens yaw −2.234, not the hidden
orbit +1.73. D+S on exit, D+W into Cross, reach body 281 edge 59
at 19.664; corner at 22.336; re-grab 36.544; boxcar-2 at 37.728.
Right-stick turn from +.50 toward −1.26 rad before the next Cross;
door 43.712, jump 45.248, broken-floor landing 45.904.
Actual trap door at 63.232, player drop clip 63.568 for 9.00 s,
controller release 72.576. The old D → W egress now steers at
.775 rad and stops in a wall. Turning to +1.93 alone is insufficient:
the automatic follow rotates back to +1.66 while accelerating.

Matching the older shot's +1.20 heading with a later right-stick
move hits real triangles 15162 and 17280 (10010082) at T4716,
[31.243,6.711,-89.227]. There is a traversable alternative. Hold
PageDown T4573..4579 from the released camera +.338; press W at
4580 (heading ≈2.60) and climb the clear ramp into rs-task-knife-found-1
at [34.11,8.83,-98.09], 78.336. Movie-wrk-find-dagger → museum-start
at 258.384. This is an input solution, not an engine code change.

**Long verification, P251 private release 0b490489.** Fresh profile,
headless, sound off, start task train-wreck-burning-tree (after Flynn),
16 ms per update. Reproduce using the same installed data:

    "$PLAYER" play "$UNCHARTED2_ROOT" --headless --no-audio \
      --start-task train-wreck-burning-tree --frames 43427 \
      --input-track crates/crysirror-naughty-dog/tests/data/train-wreck-burning-tree-to-museum-p254.json \
      --data-dir "$(mktemp -d)"

218 normal pad events, no task-step switch. The verified 10 task
entries with no reload were burning-tree → cattle-car (46.656) →
flaming-boxcar (144.480) → tanker-exp (200.000) → Chloe movie
(251.264) → boxcar-1-wake-up (354.400) → boxcar-1 (368.576) →
boxcar-2 (392.032) → dagger movie (432.640) → museum-start
(612.688). Both enter-sewer-001 requests (614.576, 616.240)
and 4.21 m of controllable movement after entry. No claim of
audible voice, rendered output, New Game or the rest of Chapter 2.
The empty final diagnostic list describes only the museum session:
the direct post-Chloe controls separately found six premature
museum script requests before the level transition.

### P255 · Falling catch interrupted at the rail (audit before edits)

* P251 boxcar-1-wake-up, same input and 16 ms ticks as P254. The
  controller remains on carrier 281, edge 59, s=.083085686. At
  T1360/21.760 the state becomes ledge-grab with .98 weight on
  falling-ledge-grab. T1361/21.776 is ledge-shimmy-right with
  .98 on ledge-hang-idle-base, **no catch**, and the controller
  moves from (43.26861,7.2782173,−74.39767) to
  (43.35359,6.4603777,−74.34087): 824 mm in 16 ms. This is a
  controller discontinuity without a change of attachment, not a
  measurement of visible hand displacement or a fall off the rail.
* BCAS20097 anim-player.bin +97B8 → +20B80 falling-ledge-grab.
  +67FF8 permits ledge-grab at phase 1 with an .8 s cubic fade.
  +67B0C/+67B30 permit direct left/right requests at .12 or later
  (.2 s fade). +68680 permits right from ledge-grab. At the last
  catch key, the inverse grip reference 76655CC5/EB87513F from
  proto.pak +7D2410 is approximately (+.043,−1.430,−.50).
  The hang idle at +7D1190 is (−.060,−2.247,−.50). This difference
  accounts for both the vertical and horizontal controller step.
* Reproduce with tools/replay_nd_falling_grip.py EBOOT.elf
  anim-player.bin proto.pak anim-proto-hurt.pak, using the owner's
  installed data. PPU 2E3A50 confirmed the three transition predicates
  at seven boundary phases each. 2EB898/2E27D0, 2E2A5C, 2E5010,
  2D6408 in the isolated original produced 51 ordinary, 14 interrupted
  and 14 direct AP observations. With the right request on the update
  following the idle entry, the first/sixth movement update
  Y is −1.444373/−1.810608, NOT an immediate −2.247.
* Corresponding host: adapter::clip_infos omitted this grip track.
  player::Animator::present did not retain the automatic exit as a
  GripTail across interruption. The default clock also counted the
  terminal key as a further interval. Restrict handling to this
  entered action. The test supplies the states/ages and an identity
  attachment. D74928+10 → 5A5A78 → 5A7260 → 2E5110 and the
  predicates do NOT establish the live request timing, contact
  eligibility, or which receiver retail BasicJump selected here.
  No change to those decisions is justified by these samples.

Matched post-Chloe replay, P255 private release f5b3bca3, 21,300
silent/headless updates. On carrier 281 edge 59 at the same contact
parameter, catch → idle at 21.648, shimmy at 21.664 with .98 catch
and .02 movement. T1354→1355 first displacement 14.91 mm. Across
T1300..1385, consecutive same-parameter samples peak at **96.74 mm**
(T1359→1360), formerly 824.20 (T1360→1361). This verifies the
controller discontinuity was removed, not exact console hand motion.
Corner at 22.224. Upward jump 35.200, boxcar-2 37.728, trap 63.232,
drop 63.568, dagger feature 78.336, museum 258.384, both sewer lines,
4.21 m under control and idle. 218 ordinary tests and a separate
60-test selection including the installed replay; not additive.

### P256 · A cached level must not start its actors' scripts (pre-edit audit)

* Before edits: P251 post-Chloe at 920 updates and later snapshots.
  Six script errors: four processes and two region state machines,
  all for museum-sewer-start, long before we reach the museum.
  world-train-wreck-first-ingame10.pak +2D0, +5C8/+5D8,
  level-load-train-wreck-first-1 scheme 4 has museum-sewer-start and
  museum-sound-const in **both** lists. The no-display flag is last.
  The train-wreck-b cache list alone is not an activation rule.
* museum-sewer-start-ingame10.pak: C013A7CD +22030
  ss-museum-start-flynn-controller-1, +23290 ss-flashlight-controller-2,
  +234E0 ss-start-hint-controller-1, +2F6F0 ss-sewer-start-1;
  +3E524 rs-flynn-well-climb-1 and +41C34 rgn-control-hint-1.
  The next museum-start task explicitly displays the level (scheme 1).
* BCAS20097 PPU BA9D0 → BA258 → C11F8 → BABF0 → B51D0(level,0)
  clears bit 0 at level +10. B4E40 checks age >25 and branches to
  B4B68 (regions; B4F08/B4FEC) and 816C0 (spawners; B4F6C). The
  latter additionally tests +10 bit 3. Creation paths include
  1109F0 → 11083C → 708268 and 811C0 → 80E00 → 708268 respectively.
  Run python3 tools/replay_nd_level_script_gate.py EBOOT.elf:
  32 combinations, receiver bodies replaced by observers only.
  At 25 neither is called; at 26 both are disabled with deactivation
  requested when bit 0 is clear, even if the caller enables them.
  Not a measurement of the live loader clock or process lifetime.
* Host: Stage::level_ready already respected script_disabled_levels,
  but load_next unconditionally handed every package's records to
  Game::start plus every region state script to start_region_scripts.
  Track pending spawner and region starts by package ownership; hold
  only groups whose resident owners are all explicitly no-display.
  Drain in original order at boot, stream completion or a visibility
  transition without I/O. Do not suppress eligible missing-symbol
  diagnostics. No new timing threshold, reload or despawn policy;
  the two additional retail start checks remain separate.

P255 f5b3bca3 versus P256 2f9d3482, equal 920-update controls:
same installed data, command as P254 with --start-task
train-wreck-boxcar-1-wake-up, W T160..274 then neutral. The committed
train-wreck-first-wake-to-museum.json and tested escape track have
identical events before T920. 85 resident entries unchanged, as were
the load schemes, levels, player (.34 yaw, 1.72 view, position
37.4525/8.9938/−70.2452), and train weather state. The six missing
script diagnostics became zero.

The initial process-count equality check **failed** (31 → 30).
All other state pairs match exactly. The sole absent state,
8BF07522:8E93AC28, belongs to the seventh descriptor: region
rs-302-to-303-refl-3 +464A0, descriptor +46780, FB06E328 **does**
resolve in ss-global. The other two region offsets above are ID
fields (+4 from each record). We had actually started a museum
reflection controller while still at the wreck. This doesn't imply
a visible reflection change there. The installed museum test still
activates the controller and verifies the original 12→11 spline
at three fractions. 220 ordinary tests; separate 62 targeted + four
museum checks. Verify the paired reports with
tools/verify_nd_level_script_gate.py BEFORE.log AFTER.log. It rejects
both same-build controls.

For the P254 checkpoint replay above enable ND_TRACE_TRAIN_ROUTE=1
and ND_TRACE_SPEECH=1, keeping stderr and stdout together. Check
via tools/verify_nd_first_chapter.py --post-flynn LOG. Without
--post-flynn, it still requires the full New Game guard, rejects the
P254 log and cannot mistake this checkpoint for a title traversal.

P256 integrated checkpoint check, BCAS20097, 2026-12-14 JST.
Pinned 2f9d3482f1068a322b3ec0cfed2f1f15862ac83449b766915d3bb9b4761799e4,
ND source and private executable hashes unchanged at exit. Reused the
unaltered P254 controls (SHA256 02e41bc2…0327c4a, 218 events), fresh local
profile, silent headless, 43,427 updates. The --post-flynn checker passed:
all ten tasks from burning-tree, tanker-explode-1 228.720, Chloe 251.264,
boxcar-1-wake-up 354.400, dagger 432.640 and museum-start 612.688.
Both enter-sewer-001 submissions (614.576, 616.240); ordinary forward and
release 4.21 m to idle. No retained script diagnostics or missing natives.
Same nine task transition timestamps as the P251 run. Not an identical
per-frame output: actor-aware event comparison (not coincident order)
lost four 1.600 trn-wrk-idle starts; EFE5F5BA retained its 19 on/off
cycles but their timestamps changed. Do not infer visible or audible
equivalence from these events or credit the New Game prefix on this run.

### P257 · New Game, full Chapter 1 crossing, ordinary control in Chapter 2

This run starts at the menu with no profile or checkpoint override. It
does **not** compose two output logs. P256 private player 2f9d3482…1799e4,
16 ms updates, SHA256 of input
a72c1df0a5e46a42e10d98c12fdb4a5c2333e068958d35cfbfcc402ac588e54a.
Use the preserved input, not the historical P34 test:

```sh
ND_TRACE_TRAIN_ROUTE=1 ND_VERIFY_TRAIN_ROUTE=first ND_TRACE_SPEECH=1 \
  "$PLAYER" play "$UNCHARTED2_ROOT" --headless --no-audio --frames 86437 \
  --data-dir "$(mktemp -d)" \
  --input-track crates/crysirror-naughty-dog/tests/data/train-wreck-first-through-museum-p257.json \
  > "$LOG" 2>&1
python3 tools/verify_nd_first_chapter.py "$LOG"
```

The recorded verification additionally requested ND_TRACE_TASK_WINDOW=
7100:86437 and ND_TRACE_GROUND_FROM=43000. No script jump, start task or
preloaded save. 125 ordinary inputs of the P206 fixture followed by the
218 preserved P254 inputs shifted by 43,010 updates (the earlier
Flynn end-clock boundary, not a skip). On this build the actual Flynn
end was 37 updates later; first movement still followed the feature.

- 19.184 cliffhanger, 88.752 climb, 260.096 bench, 397.200 treadmill,
  441.456 Flynn, 688.752 burning tree, 734.800 cattle car, 832.624
  flaming boxcar, 888.144 tanker, 939.408 Chloe, 1042.544 wake,
  1056.720 boxcar-1, 1080.176 boxcar-2, 1120.784 dagger and 1300.832
  museum-start. 938D6926 soldier-propane-boxcar at 844.464 is the
  scripted prop clip, not proof of a Soldier pose. 5F460505 actually
  starts tanker-explode-1 at 916.864.
- All 15 task changes in order. Guard: three window views, three
  shutters, three summit and five treadmill beats, zero treadmill
  checkpoint reloads, 15 snow beats. First two sewer speech submissions
  at 1302.720 / 1304.384. Forward and release 4.21 m; v3 progress
  stores [6577A65A,1D0FAEAF] (museum, museum-start), final retained
  script errors empty, script_error null and no missing native entries.
- Compared with the independent P256 post-Flynn route: 36,777 paired
  diagnostic samples with positions, same input bits and task names.
  This is **not** per-frame determinism. E.g. up to 0.641 m separation
  on suffix ticks 9000..10166; poses re-align at authored handoffs.
  Do not infer all options, visuals, contacts, device audio, every AI
  action or further chapters from this successful path. Executable
  and ND source hash lists checked unchanged on exit.

### P258 · First activation of resident foreground objects (audit before runtime change)

BCAS20097 01.00. This is not a second change to player velocity, a
substitute for the retail level scheduler, or a claim of a visible overlap.

* At 920 updates of the same post-Chloe wake route as P256,
  level-load-train-wreck-first-1 scheme 4 both requests and masks
  museum-sewer-start. Runtime world client 1, entity 730
  mus-ladder-well:boost-ladder-1 nonetheless reports visible=true.
  The installed record is museum-sewer-start-ingame10.pak +30020,
  SID 06F4037A, process 516A073B, flags zero, no parent/task condition.
  mus-ladder-well.pak +16780 has two foreground collision entries.
  This is an allocation/activation difference, not proof of a visible
  ladder in the train camera. The same object is supposed to be live
  in the subsequent museum-start task (P256 final entity 4745).
* In the *earlier* scheme 3, train-wreck-c is held. It has eight
  auto SimpleActors. In particular +24AC0 5D2FF08C shares art
  wrk-exploding-tanker-b (+CBE20, three FG entries) with +21EA0
  5F460505 of train-wreck-a-fg. They have different poses and are not
  coincident. Gate by originating package, never by mesh or name prefix.
  Scheme 4 requests train-wreck-c without masking it.
* B4E40 tests display and readiness before 816C0 processes the group.
  811C0 checks spawner+4C condition, +28/+2C generation, +38 birth
  flags and +40 parent before 80E00 creation. In the inactive path
  7EDC0 checks D64D58+40 → 1077C; 7095F0 / 7093D8 reaches +5C →
  F555C and clears the live generation. tools/replay_nd_level_actor_gate.py
  executes the original decisions with age 26, root actor, no task,
  four high flag words, absent/live/stale handle, display and bit 3.
  Creation and teardown callbacks are *observers*. 48 cases, six calls
  to creation and eight releases, not live scene or impact comparisons.
* The host P256 package reader queues just (art, records) and
  load_actor installs visible art, idle and foreground collision on
  the automatic branch even for masked levels. P256's dispatch check
  fixes the state-script arm only. Among the inspected train, museum,
  ice-cave and Shambhala packages, 489 named automatic SimpleActors
  belong to levels present on at least one no-display list. These are
  potential candidates, **not** 489 simultaneously active defects.
  All are unconditional roots. 289 share art across level names.
* Scope for a host change: prevent the first automatic appearance
  before display, preserve explicit actions, unmasked resident owners,
  viewer and package queue order. Do not assert full actor retirement,
  reactivation of a removed generation, parent/child permission, live
  age/bit-3 scheduling, or particle and NPC lifecycle behavior.

### P258 · Deferred automatic root, paired controls and post-Flynn replay

* Private release b0a1f3159112e4641bcd67df93a702cc5199c497cbb3e692b85e0ed95ae6f82f
  vs P256 2f9d3482. In adapter.rs, Load::Actor retains the level;
  adapter/level_scripts.rs defers auto activation, foreground body
  and idle for task-owned SimpleActor roots in the serialized hidden
  level set. Residency, asset order and explicit spawn calls remain
  independent. Drain the pending birth before preparing collision on
  first display. Not a simulation of live generation retirement.
* 221 ordinary ND tests, 64 targeted checks. Installed ladder FG
  probe: the selected ray cannot hit this body while deferred, hits it
  on release. Paired release reports: run
  `tools/verify_nd_level_actor_gate.py OLD_WAKE NEW_WAKE NEW_SEWER --controls OLD_TREE NEW_TREE OLD_SEWER`
  (arguments are logs; see tool header). Wake 920 updates with W
  held 160..274, 14.688 s: same 85 packages and 275 entities; only
  #730 mus-ladder-well:boost-ladder-1 visibility true → false. Museum
  start 220 neutral: #269 stays visible. Burning tree 220 neutral:
  eight cached C objects become hidden; A-fg #327 remains visible
  with *the same art* as C #931. Wake scheme 4 shows all eight.
* Post-Flynn direct burning-tree start, temporary profile, 43,427
  updates, headless silent 16 ms. Input 02e41bc2f37053272be3de80bb1f3865e3afe07ab4594c4b8a0c322710327c4a.
  `tools/verify_nd_first_chapter.py --post-flynn LOG` passes all ten
  tasks in order, both opening speech requests, 4.21 m sewer motion.
  P256/P258 36,777 matched nd-boundary samples T6550..43426, zero
  task or key differences and zero distance at logged precision.
  This is not a fresh continuous New Game on P258 or a second-chapter
  completion. No public player replacement.
* Inventory refinement after the initial audit: the 489 figure
  excluded zones whose artist name lacked the level-load prefix.
  Selecting by serialized properties across the same 60 sampled
  packages gives 15 instead of 12 zones, 513 candidates, 511 roots
  and two parented objects (cart-wall-1 and -2); 295 share art across
  level names. Additional 24: 20 museum-courtyard-1, 3 belltower,
  1 sewer-end. None of these counts estimates simultaneous issues.
  The 36-case parent probe used 812F4 → 7ECF0 → 71124C and +AC →
  10788. A missing/stale parent prevented creation. No parented
  actor behavior was generalized from the parentless ladder test.

### P259 · Continue from P257, short-climb first divergence (static + isolated original)

* SHA256 b0a1f315… P258, a copy of the real P257 post-Flynn save
  (42b892b7…), accepted through title **Continue**, fixed 16 ms, same
  museum-continue-first-well.json (ef08dcfa…) as the old well tests.
  Both the long run and its first 2,202 ticks in isolation stop at
  museum-start. W at 2000, Cross at 2140 against rs-hint-x-climb-1:
  foot (-115.18178,-29.498169,71.67791), heading
  (-.7526395,0,.65843284). A .85713 m lip is not a high ledge.
  adapter::targeted_ground_ledge requires flag 0x24 and 1.5–3.5 m,
  VaultTarget has no answer, so player::step selects run-jump-long.
  Do not change BasicJump height or force the historical path through.
* BCAS20097 6C8168 / 6CEB5C / 700BC8 then 6F0D70 with supplied
  group zero, movement + unmounted branch and the observed samples.
  Private p259/exact.py loads all 1,227 local edges from installed
  museum-sewer-start-ingame10 including real +38/+3A/+3E links;
  4F6924 populates the nearby candidate points. Cast services use the
  original isolated SPU sphere/triangle job on local static triangles,
  nearest approaching results, not a captured PS3 world/filter list.
  701110, 703380 and D80EB8/6D64CC reject (6CCCA0 has t=0 hits on
  14748 and 14892). F6F120/D81148 wins. 6CB9AC→6CFE44→6D5FE8
  accepts bit 2 (edges 822/1021 coincide, 8012); 6D5D60 projection,
  +80=20°, +84=2.5 m, +B8/+BC=.6–1.3 m. Three radius .2 casts
  at 6D6418 miss. 50A82C→509B90 insets .10 m from p0 (adjacent
  507D7C links are not 0x24). AP (-115.267113,-28.641035,71.721313),
  q=(0,-.413259685,0,.91061324). No moving/linked hang generalization.
* p259/action.py: isolated 6CA4BC→6D4B40, 6CBB68 normal launches
  C6CA34EB/EAFD1533 (actor+576 speed >2 or two prior short-run
  states), +300=807E13D8, pose/motion .15/.15. +12F08/12F50
  → +A8914/A897C, midjump begins on update 14/10 at 16 ms, 13/9
  at 60 Hz, 6/4 at 30 Hz. 6CA598 checks the head, +B0 6D8E9C
  selects jump-onto-1m^run (proto +7E50D0) for destination reference,
  inverse AP (0,0,-.17999995) on both mirrors.
* p259/landing.py: original D81108 child, independently moved
  parents; +12F98 / +422C0 → +A89E8 reads info+352. At elapsed
  75/300 s the endpoint is reached; 77/300 is past expiry.
  +B4 6CFDAC→6CFB50→6CF7C8→4FCE28 requests 1284C021,
  climb-short-run at zero with **.10/.20** pose/motion, not hang.
  The original 6CFB50 tail reads 2EAD8C(+296 clip) / child+76,
  min 1 (6/30 s over >=.25 s), and movement row+36 times
  .29673591256, min 1. Replay with supplied installed rows and
  158288 on +42458 / +A8BF8 using 2DB580 and module +10B8:
  instance +296/+300 = (1,1.18694365) for run/run-hurt, (1,1)
  for walk/walk-hurt; 20 phase samples. DC +A8BAC auto→run .90,
  idle→run-idle .80. This is a measured action contract, **not**
  a fully observed live actor +576 producer, IK or contact replay.

### P260 · Static low lip traversal and a fresh Continue into storage

The P259 contract now drives the unlinked, static low-climb decision,
destination AP, short clip, motion reference and landing in
`adapter/short_climb.rs`, `adapter.rs`, `player.rs`, `anim_tree.rs` and
`anim_state.rs`. The first installed clip test caught an omitted moving
`jump-onto-1m^run` reference. The corrected selection passed 68 scoped
tests (including installed cases) and 221 normal tests (168 ignored).
The present speed uses the host achieved-speed proxy; actor+576, moving
or linked low lips and higher-priority D80EB8 arbitration are not proved.

Private release SHA256
`0e4449e915a1ccaf461e6b87fbb5dd75190794fb947ca3fb92a1589ac603263b`.
Paired with P258 and the **old** first-well input, the approach through
T2140 is unchanged. Edge 822 takes idle-climb-short at 34.224, midjump
at 34.448 (10339→10416, +77 clock ticks through expiry), climb-short-run
at 34.720, run at 35.200. At T2201 Y is −28.644 instead of −29.498.
This fixes the first failure but does **not** pass the whole old input:
its next reverse jump at T2340 is about 3.8 m short of the high platform.
That trace still stays in museum-start across 18,900 updates.

The new input keeps W for another 67 ticks, reverses and jumps at T2407
from (−119.65924, −28.634727, 79.54689), then steers west using the left
stick to correct the later landing offset. The old interaction inputs
resume at T7525. No checkpoint jumps, state edits or progress overrides.
The exact fixture is `museum-continue-first-well-p260.json` (SHA256
6207f680d879c64b481a43f35238618d6a18c54ee096a07eb620440b35b6bddd).
Use a **copy** of the real P257 profile from the run above (the v3 file
`naughty-dog/local-installed/save/naughty-dog/uc2-progress.json` was
42b892b7c3024d672e7464643c0074b47a34d711039eebea0f9751cc17952d76).
This is a separate title Continue, not one continuous New Game through storage.

```sh
set -eu
test -n "$P257_PROFILE"
pair=$(mktemp -d)
fixture=crates/crysirror-naughty-dog/tests/data/museum-continue-first-well-p260.json
for role in well up; do
  out="$pair/$role"
  mkdir "$out"
  cp -R "$P257_PROFILE" "$out/profile"
  frames=18900
  if [ "$role" = up ]; then frames=11900; fi
  python3 - "$fixture" "$role" "$out/input.json" <<'PY'
import json,sys
events=json.load(open(sys.argv[1]))
if sys.argv[2]=='up':
    for e in events:
        if e['frame'] in (10772,17155):
            assert e['pressed']==['v']
            e.update(pressed=['up'],down=['up'])
json.dump(events,open(sys.argv[3],'w'),indent=2)
PY
  ND_TRACE_TRAIN_ROUTE=1 ND_TRACE_SPEECH=1 ND_TRACE_TASK_WINDOW=1950:$frames \
    ND_TRACE_GROUND_FROM=1950 "$PLAYER" play "$UNCHARTED2_ROOT" \
    --headless --no-audio --input-track "$out/input.json" --frames "$frames" \
    --data-dir "$out/profile" > "$out/run.log" 2>&1
done
python3 tools/verify_nd_museum_well.py "$pair/well" "$pair/up"
```

Positive: museum-start-pipe-room 56.704, rail 71.648, jump 73.040,
grab 74.224, transfers 79.344/83.024, rs-flynn-well-climb-1 114.912.
D-pad up looks up, Triangle at T10772 (172.336) starts Flynn, Drake and
ladder together. Flynn climbs at 207.056/255.776, exit manhole starts
274.464, storage / museum-steam at 291.920. The D-pad-only control
through T11900 remains in museum-start-pipe-room with hint 6AA81A8A,
no boost. The second changed key is beyond that run. The verifier
passes with **two** separately reported storage errors: contact process
and NPC preoccupation fail for CB820B4D. No unbound native. This is
not acceptance of the next room, guard logic, sound or presentation.

### P261 · An invisible rigid prop is not an empty package (pre-edit audit)

The installed museum-sewer-storage-ingame10.pak +2B780 records
mus-steam-blocker-1 (1204535C), SimpleActor 516A073B, parentless, flags
40000000 at (−148.72,10.86,99.90). ss-museum spawns it at +162EC and
kills it at +165BC. mus-steam-blocker.pak: ARTGROUP_DATA +1518,
FOREGROUND_SECTION +1CB0, COLLISION_DATA_FOREGROUND +1A00 (header
+19E0, referenced at ARTGROUP+30, not +28). Type 1001, one joint-0
motion-type-6 body, 12 triangles, pattern 08010001; **zero rendered
triangles**. The adapter returns before PropCollision::read in this case.

Retail PPU 47928 (CC12811D) resolves ARTGROUP via 8FE990 and the
foreground collision through 1CDC8. 2EE5C0 registers 28-byte rows
(+4 collision, +12 name); 160F58 → F8568 (physics enabled via 3AD3F0)
→ 399608 looks up the process art parts (+284 → +444 count, not an
offset in ARTGROUP_DATA). Active 44-byte look rows +32, name +4 feed
2EEB60, collision header +20 must be 1001, then 397C30 → 3E76F4.
There is no draw-triangle prerequisite on this path.

An isolated host probe on the unmodified art, manually registering the
decoded shape at its spawn transform, gives an X hit at t=.1265961
from (−147.72578,12.834132,98.91436) to (−149.30559,12.834132,98.91436),
normal +X; no hit while disabled or after disabling it again. This
establishes source geometry and the loader omission, **not** the
live player obstruction, valve behavior or cause of the guard errors.

**Follow-up, private P260/P261.** P260 was also paired with P258 on the
post-Flynn input (P254). `verify_nd_first_chapter.py --post-flynn`
accepted all ten tasks from burning-tree to museum-start, 43,427 ticks,
museum at 612.688, then 4.21 m of sewer control. Across 36,777 logged
boundaries (T6550–43426), same task, key mask and position to log
precision. This is a checkpoint regression, not a replacement for the
P257 New Game evidence.

P261 adds `adapter/rigid_nodes.rs`: admit only script-owned, parentless
named SimpleActor rigid foreground groups with an unambiguous fixed
joint-zero body, no render triangles or hang features. Keep the empty
node on the same spawner activity gate as other prop collision and tear
it down without releasing a nonexistent mesh. The installed test
`installed_museum_rigid_node_obeys_spawn_and_kill` (prefix:
`installed_museum_rigid_node`) checks absent → spawned/hit → killed/absent
and non-scripted rejection. Compare to the real x of C314B8BB
(−148.72160339), not the rounded spawner display. 69 selected tests and
221 ordinary tests passed; 169 ignored in the ordinary run.

P261 SHA256 5035739b0a500ed84cbb11a6323f3f7c9141b89cc0f2475b218cc7a5be770c34.
Repeat the P260 Continue pair above: boost 172.336, manhole 274.464,
steam 291.920 and the up-only control remains in museum-start-pipe-room.
Load another copy of the resulting museum-steam save (8d7885e17211dc15fb3258fb2ea7164a90610a864f8276dcff9b7fc26b4dce60)
from title with `museum-steam-storage-to-valve.json`, 9,140 ticks, log
from T1050 with ND_TRACE_NATIVES=entity. Spawn 1204535C at 18.560
both times; now a scene node with the original transform, no geometry,
visible/active, previously absent. Across 7,979 boundaries, all
positions (logged precision), tasks and key masks agree. This route
still stops below the valve; no claim of a live kill or valve pass.

### P262 · Which NPC is missing in storage?

Installed ss-museum.bin C3430824, ss-cover-transition-tutorial-1
(museum-courtyard-1-ingame10 +6BA80), +1C1BC and DC9C9854 +1D95C:
level 9EB59025 and both actors required. Despite the storage location,
regionshape-7252 appears in the trace. `script-funcs` +194/+3D4 and
`script-user-funcs` +414 identify 13E68C9F active, F1360136 complete,
4D2BF414 neither. +1C1CC/+1C1DC permit waiting for or active on
BA5C7494 (lower balcony), +1C1EC exits when complete. After .5 s
(+1C1FC), +1C20C zone, +1C21C contact and +1C22C preoccupation
reference CB820B4D. This is npc-courtyard-3, +71DE0, flags 40240000,
not automatically spawned. +1D96C for active lower balcony sends
652585CA then 188EFA1C. The alternate process 76950377 track 3
(+19FCC→+19FDC, 20970115, +1DA0C) sends 652585CA later; +1D98C
spawns at pos-npc-courtyard-3-spawn-1.

The two retained errors have retail counterparts: 227D88→711028
(missing contact, 7CFA48 / B1B338) and 224910→1E2968 (absent NPC,
7CFA48 / B1A8D0); compare ss_npc.rs. This proves neither console
timing nor an early-spawn fix. 140E50→1384C8→B6A30→7F838/7F6A8/7F358
inspects registered spawned counts, the host level_spawned proxy uses
residency/display. Keep the errors until the courtyard lifecycle is
observed; do not force the NPC into the previous room.

### P263 · Storage obstacle, second traversal owner (pre-edit)

The old T1290 foot (−141.818,−2.499997,89.688), direction
(−.935969,0,.352084), fails both vaults, then the low climb. Original
6F0D70 takes D80A68 BasicJump just like the host. Increasing the jump
height or removing the obstacle would not repair arbitration.

Instead, follow the slanted beam's long face. P261 Continue with a
left-stick approach and Cross T1324 (7059ba96db9cab108bb2680a12d9ab0603b3305fa8f56a72da9c2630dadf68f4)
at the logged foot (−142.092,−2.500,92.365), yaw about −1.83,
goes to run-jump-long, clips movement against the near side, returns
to the same floor. Supply the rounded foot and unit aim (−.96659,0,
−.25631) to 4F6924 + 6F0D70 under the P248 fixture limits on
museum-sewer-storage-ingame10's static edges and the neighboring
museum-sewer-storage triangles. 701110 rejects; 703380 succeeds,
F75AB0/D838F8, destination 0. 702C98 and 702D00 miss; 702D88
hits triangle 15589, 08000001, t=.187356487. This is an isolated
retail PPU/SPU test with supplied contacts, not a retail frame trace.

For pair 334 / 333 (~.97 m), ordinary D836F8 +132→6FFAB4 reads
DC2820=.70, D838F8 +132→6FFAF8 reads DC2830=1.02. 702300/703270
exclude bit 1 on both faces before ordinary ranking. 703380 copies
+48 to +288, offsets entry by −.5 local Z, +288 by .1 world Y.
29B6C gives three world transforms; 700D20 reads existing node phase
via 6EFDC0→2E2718 (+232), interpolates +48 to +288 via E5A28, binds
via 2E57A8 and 2E4B5C before 6FFBB0. This is not just a width
constant. Original interpolation sampled at 0, .25, .5, .8, .832 and
1, e.g. phase .5 = (−143.025375,−1.538505,92.105247). Previous host
`player/vault.rs` implements only D836F8.

**P263 verified, private Release** `567ade9e0c764afc0b6f686580d09cd9789ba9035c8447d14c72a0fd599fb745`.
`player/vault.rs` now evaluates the two direct static skills in order.
`player.rs` binds the sampled entry AP before the existing phase switch.
No global jump impulse, collision radius, actor teleport or map branch.
`adapter::tests::installed_museum_vault_over_1m` checks all six PPU
interpolations, actual facing and exit against the installed room.
70 selected checks, 221 default checks, 17 installed Museum checks all
passed (overlap; not additive). No change to the public executable.

* Same actual menu Continue save (P260 well; 8d7885e17211dc15fb3258fb2ea7164a90610a864f8276dcff9b7fc26b4dce60),
  same input above, equal logged task/keys/foot T1200–1324. New
  run^vault 21.168 → vault^run 21.568 → run 22.368, over the beam.
  Signed distance past exit at T1490 −1.0498 m → +1.7208 m,
  both on the y=−2.5 floor. Not a fix for the unrelated T1290 approach.
* Continue moving to rgn-boost-2 at 24.384; hold Triangle T2071–3019.
  33.120 entry, 35.248 Flynn vault, 38.576 joint performance + ladder,
  44.224 handoff, 48.384 Flynn traverses, 50.864 ladder drop.
  Single-press control T2071/release T2072 returns the prompt, no boost.
* From the new camera azimuth −1.01, turn left 22 ticks to face the
  ladder. First grip T3795 at 60.704, .90 m lower than P52; old
  release T4340 stops holding body 583 at y=1.08. Three more 70-tick
  cycles of forward input reach the lip at 70.784, pull up at 70.800
  and return to run at 72.496, upper platform (−150.651,2.991,89.141).
  No claim that the initial choice of rung matches retail.
* Both inactive 0xCB820B4D guard errors and two voice warnings
  (3B6FA41C, BDD87938) remain through the boost. No missing native
  reported for that pair. These are windowless silent 16 ms runs on
  installed data, not console captures.

**P263 valve and ordinary input fixture.** Arrival at
`rs-drake-close-to-steam-1` 91.280, `rs-valve-cam-1` 107.008.
As in P52, 22D2A4DB +1631C only accepts the action in the actual
region. In `museum-sewer-storage-ingame10`, regionshape-4163 +BE90
→ +BEC0 (six planes). The earlier +210-tick input continuation
re-entered at 111.776 yet T7100 was already outside (~.10 m at the
limiting plane). No geometry/trigger modification. Keep the approach
and press at T7020 instead (inside, ~.15 m). Single press/release
T7020/7022 starts turn 1, no turn 2, prompt 527AE032 at the end.
Repeating thereafter triggers aligned actor+valve turns at 112.304,
114.576, 115.952, player exit 117.280 and **museum-steam-vault** at
117.568 with control. Flynn traverses after gas at 120.432. Same
four warnings as the boost, no missing natives in the positive run.
The resulting isolated v3 progress file SHA-256 is
`3c71eb64736f246786d3981334f4beed67036fa6afcf2c4ae901c6d17e0d30da`.
This is an actual title Continue, not a debug task change. It does not
cover the remaining storage traversal or the courtyard.

Leave P52's original track intact. From the P260 (or matching) well
save, the five runs for `tools/verify_nd_museum_steam.py` are all
prefixes of a single fixture except the early release of the hold.
Use a **fresh copy** of this temporary profile per run.

```sh
set -eu
test -n "$WELL_PROFILE"
test -x "$PLAYER"
check=$(mktemp -d)
fixture=crates/crysirror-naughty-dog/tests/data/museum-steam-storage-to-valve-p263.json
for role in hold tap ascent valve once; do
  out="$check/$role"; mkdir "$out"; cp -R "$WELL_PROFILE" "$out/profile"
  frames=$(python3 - "$fixture" "$role" "$out/input.json" <<'PY'
import hashlib,json,pathlib,sys
data=pathlib.Path(sys.argv[1]).read_bytes()
assert hashlib.sha256(data).hexdigest()=='12e8441e441a5159b6a446ad25e7b443e8ce440220ed6b5e9f670bb5fe9c8dd3'
role=sys.argv[2]
cut,frames={'hold':(3020,3600),'tap':(3020,2700),'ascent':(4550,4660),
            'valve':(9999,8460),'once':(7022,8460)}[role]
track=[r for r in json.loads(data) if r['frame']<=cut]
if role=='tap': track[-1]['frame']=2072
pathlib.Path(sys.argv[3]).write_text(json.dumps(track,indent=2))
print(frames)
PY
  )
  ND_TRACE_TRAIN_ROUTE=1 ND_TRACE_SPEECH=1 "$PLAYER" play "$HOME/Downloads/game-Uncharted2" \
    --headless --no-audio --data-dir "$out/profile" --frames "$frames" \
    --input-track "$out/input.json" > "$out/run.log" 2>&1
done
python3 tools/verify_nd_museum_steam.py "$check/hold" "$check/tap" \
  --ascent "$check/ascent" --valve "$check/valve" --one-press "$check/once"
```

P263 extended regression on this same private player: the post-Flynn
burning-tree checkpoint replay completed 43,427 updates through the two
movies and wake-ups, the first two museum voices and 4.21 m of museum
movement. No retained script or missing native diagnostics in the first
chapter verifier. The 36,777 comparable P260 boundary records all matched
task, pressed keys and position to printed precision. The separately earned
museum-start save, title Continue, 18,900 tick positive and 11,900 tick
negative routes also passed verify_nd_museum_well.py: up + Triangle
at 172.336 s, manhole at 274.464, storage at 291.920; up alone remains
at the pipe room. Same resulting save SHA-256 8d7885e17211dc15fb3258fb2ea7164a90610a864f8276dcff9b7fc26b4dce60,
two CB820B4D warnings, no missing natives. Not a single New Game run.

### P264 · Steam vault to courtyard reveal, without a runtime edit

Private P263, unchanged. Copy the P263 three-turn temporary progress
file (3c71eb64…30da) to a new test profile at the same relative path.
Use normal title Continue, fixed 16 ms per tick, no task override:

```sh
ND_TRACE_TRAIN_ROUTE=1 ND_TRACE_SPEECH=1 "$PLAYER" play "$HOME/Downloads/game-Uncharted2" \
  --headless --no-audio --data-dir "$fresh_copy" --frames 10120 \
  --input-track crates/crysirror-naughty-dog/tests/data/museum-steam-through-courtyard-reveal-p264.json
```

- P53's first Cross at T2920 is now outside the P148 original input
  phase window (0.96154 before updating); T3270 is valid, and releases
  on the later swing. T2952 in this track is preceded by 0.19785,
  giving release 47.264 s, museum-catwalk 48.128, 2-hand-grab 48.144,
  2-hand-grab-2 49.088, ledge-grab on #176 at 49.984. Releasing movement
  T2957 hangs on the same edge; holding tops out by 54.688. This is **not**
  the older fall-grab-edge trace expected by verify_nd_museum_swing.py.
- The root enters rs-fall-to-death-wide-1 at 48.256. This is not by
  itself a death. BCAS20097 museum-courtyard-1-ingame10.pak +407C0
  D8AD3609, planes +407F0, 1157C38C +40D50: lambda +40D68/+40D78,
  +40D8C 1B000002 tests F1360136 (script-funcs +3D4) on museum
  6577A65A / museum-courtyard-2-rooftops D23D8957. +40D90 2F0D0000
  branches to return +40DAC when incomplete. Only true reaches
  2722ADE3. No death/reload was observed. Keep P53's historical checker
  separate rather than weaken it to accept either result.
- Window jump T3990, rs-flynn-to-window-1 64.320, catch 64.816,
  hang 66.800; Circle 75.984 to lower hang 77.280. After traversing
  to edge #502 over the landing, stop T6210, drop T6260, grounded at
  100.576. Earlier release T5910 still outside the landing was rejected.
- rs-drake-in-range-1 139.152. Original ss-courtyard-reveal
  +1A87C..+1A8BC opens modal 5E6C478B, waits one frame, disables
  controls explicitly and waits for approach. No input leaves VM tick
  7538 paused. A fresh Circle at T8780 launches the paired Drake /
  Flynn courtyard-reveal clips at 141.392; 87540E6B releases the
  camera and ground control at 155.904, (-128.367,7.440,81.518).
  This is the reveal, **not yet** the storage room beyond it.

### P265 · Close short climb before the storeroom (pre-edit audit)

Same profile and preceding track plus the historical turn and approach:
at (-117.799,7.500,81.383), aim (.994043,0,-.108987), T10667,
P263 takes run-jump-long then jump-long, blocked at x=-117.799
below the 8.5 m platform. Do not restore the old BasicJump height.
Original 6C8168 / 6CEB5C / 700BC8 proximity and 6F0D70 arbitration,
isolated with supplied group and collision queries on the installed
museum-sewer-storage data, selected F6EE70 D80EB8 (6CB9AC/6D64CC)
before ordinary D81148, not BasicJump. #125 flags 8012, projection
(-117.5,8.5,81.383), 6D5D60 aimed AP (-117.5,8.5,81.350220).
6CCCA0 clear; both 6D6A04 paths clear; 4F6BD8 exterior hit #18052
t=.085; 6EFFA0/6C5CD0 upper horizontal clear, down hit #15532
t=.66667. Previously adapter/short_climb.rs explicitly discarded
the first clear case. Not a live PS3 broadphase/filter capture.
6CB418 / 6D4B40 / 6CBB68 / 4FCE28 request 63C75C5E or 7A87BD5E
with .15 pose/motion. anim-player.bin +12DA0/+12DE8, original 158288
and sampled +36 selectors 0..2 resolve idle^climb-onto-1m F3171640.
2E265C / 2E06E0 / 2E3A50 / 2E7FC8 change at phase 1 to +12E30
0DAB777C (climb-onto-1m F42C44DE) with no crossfade on update
11 / 10 / 5 at 16 ms / 60 Hz / 30 Hz. 6CA598 / 6D9210 / 6F1DF8
use the inverse climb-onto-1m^idle reference. 6D860C / 6D7A54
sampled (0,1,.299) at .25 s, expiry next 1/300 tick. 6CFDF4 /
6CFB50 / 6CF7C8 / 4FCE28 request D28C92B7 or BE3A75EF with .05
pose and motion in the two isolated +184 cases. Original execution
of supplied inputs is not evidence of all action modes or live AI.

6F12D8 / AD2BC uses the radial left-stick threshold .5. 6EEABC
stores +188; 6EFF20 / 6CA598 / 6C9DD4 carry the value into +184.
+12E78 close-idle and +12EC0 close-run are separate from the regular
short jump. The run leaf uses +7E5390 and exits via +A8664 / +A8688;
idle exits via +A8434. Original 158288, supplied rows, 4 movement
rows × 5 phases: all 20 matched the existing movement rate calculation.
Host: adapter/short_climb.rs, adapter.rs, player.rs, anim_state.rs.
Limit admission to static horizontal tops with the observed clearance
and support. No task whitelist, nudges, teleport or gravity change.
Speed is the achieved-speed proxy for the original fast/idle request;
the entire native +576 producer is not reproduced. The 0x24-flagged,
moving and sloped cases are not asserted by this test.

Original `museum-sewer-storage-ingame10.pak` +D750
rs-task-catwalk-complete-1, +D780 plane limits X [-119.801,-112.584],
Y [8.006,13.006], Z [77.834,79.343]. +DA30→+DA48/+DA58 calls
81A97A4C(6577A65A,C49B5FD6). `script-funcs.bin` +304/+9BC →
32EA7B74 / 143358 and D4050C6E / 13F5E4. `tasks.bin` +21A8
museum-catwalk → +69B0 museum-storage-room (8DEAEE97). This is a
physical region after the platform, not a time cue or progress
granted merely by the climb. `ss.rs` task dispatch and `task.rs`
successor logic are unchanged. Page Down / Delete are horizontal
right stick in `pad.rs`; `inspection_step` in `adapter.rs` is off
outside the viewer with ND debug stepping unset.

**P265 scope and exercise.** The two installed_museum_short_climb
cases, ordinary and close, are included in 71 specified and 18 installed
Museum tests; 221 default tests passed separately (sets can overlap).
Private release 167e08b612ed906a1f64a01905e6e8425dcd7e3616dac75b62bad15b192a59d2,
public executable unchanged. Continue from the earned P263
museum-steam-vault save on each player. Use normal title input,
16 ms steps, `ND_TRACE_TRAIN_ROUTE=1 ND_TRACE_TASK_WINDOW=2460:11360`,
`--headless --no-audio --frames 11360` and
`tests/data/museum-steam-to-storage-room-p265.json`
(f51788cb55219f7f1c99fc10e053aab7005247efbb6fa00c33812fdb6e34bbf5).
Keep each input.json, profile and run.log separate. No start task.
`python3 tools/verify_nd_museum_gallery.py CURRENT --before PRIOR`
checks the paired raw boundary T10667, key bits, root, pose heading
and full preceding route. Optional `--prompt WAIT` supplies the
P264 unacknowledged card control. Evidence: p264/p265-after-reveal,
p264/p263-after-reveal, p264/p263-shimmy.

Same P263/P265 approach, yaw 1.68. Instead of the blocked jump:
169.344 idle-climb-short-close, 169.504 climb-short-close-mid-jump,
169.776 climb-short-close-run, 170.112 run (-116.91,8.50,81.25).
Next a short step off the other side and recovery, then
rs-task-catwalk-complete-1 and museum-storage-room together at
177.312. Saved v3 SHA-256
bacd4ff9c3dc9dfec4e0fca612a16b2886dcbdfdf3e84dc6dfc5c848dc0bc1f3.
No unbound native reported, both CB820B4D pre-spawn diagnostics retained.
Times above are stage seconds, not host time.

### P266 · Verify the three storeroom interactions separately

Static inventory before the current run: on BCAS20097 the
`ss-museum.bin` script for AFC5D182, +3B5C, handles FD1C5374
(original 1155CC, `trigger.rs`). +3B68→+1BA7C, +1BA9C, +1BAAC
animate Flynn, lock prop, and player with the same lock-pick AP.
+1BACC posts 971E51CA to the alarm. 5177789C +298C handles the
activation event, +2998 handles the inside event, +29A4→+18CCC
and +18CDC animate the box and player. +18CFC/+18D0C post
971E51CA to the courtyard and 0B68A0CA to 6B66DA66 (Flynn).
722AE0AC +2F98 handles that activation, +2FA4→+19B2C/+19B3C
enters and waits. Only returning to rgn-open-door-2 in that state
(`museum-sewer-storage-ingame10.pak` +E108/+E138: B3189857
send-event E8D51517 to 6B66DA66, then +19B4C) advances to
+2FB0→+19B5C/+19B6C (door and Flynn). Compare `ss.rs`
send-event/animate/wait-animate, `adapter.rs` animate. A successful
lock-pick alone cannot demonstrate either the alarm or the exit.

**P266 ordinary exit, unchanged P265 private release.** Two fresh
Continue profiles copied from the earned v3 above, 15480 updates each,
`tests/data/museum-storage-to-stealth-tutorial.json` (no Square)
and that same input plus fresh Z/Square on T14660, release T14661
(the historical P72 physical pair input). No direct start. Original
stage clock is not a keyboard clock: in the current player,
`adapter.rs` logs nd-boundary before consuming the input,
`Stage::advance_time` advances by rate-scaled elapsed time and
registered messages can pause it. Legacy time/.016 was one frame
early at the first lock. Enable `ND_TRACE_TRAIN_ROUTE=1` and
`ND_TRACE_TASK_WINDOW=1000:15480` and run
`python3 tools/verify_nd_museum_storage.py CURRENT STORE --opening --boundaries`.
This opt-in mode requires the exact fresh input at each traced boundary
and its corresponding held bit. No frame tolerance; negative checks
reject a one-tick shift and W without Space. Historical mode unchanged.

- 17.584 Continue into the storeroom. T4360 Triangle: all three clips
  start at 69.744, release 92.912. T8350 Space: crate grab 133.584.
  Alarm region 139.040. T9005 Triangle: paired panel 144.064–151.664.
- Flynn enters the action at 152.384 and waits at 154.192; the earlier
  116.032 crossing did not open the door. Physical return 170.352:
  door and Flynn together. Courtyard entry 216.752, task at 227.536.
- `python3 tools/verify_nd_museum_paired.py SQUARE STORE --terminal`:
  first guard C2003023 tutorial at 231.520 in both, Square alone
  yields paired entry 231.552 and main 231.856, authentic task
  handoff 233.712, held final animation checked on body and head.
  Neutral stays in museum-courtyard-1-start. Not a ragdoll test.
  Both runs retain two CB820B4D warnings and no missing native.
  Evidence p266/p265-guard, p266/p265-square. These are headless
  gameplay checks, not console capture or audiovisual parity.

### P267 · Museum balcony descent: original-first audit

P265, Title Continue from the earned museum-storage-room slot, historical
P94 control track (no task override). The lower-balcony task arrived at
271.056 with the player **still upstairs**. At T17909 (283.504 stage s)
W+D and a fresh Cross, root (-105.97215,9.5,59.858883), stick
(-.6459659,0,-.76336634), select a generic run-jump-long and remain
behind the wall; a later Square is an air-punch, not a paired takedown.
P94 used a former unregistered generic jump to clear this obstacle.
Do not reinstate that jump or use a successful checkpoint tag as proof.

* Import museum-courtyard-1-ingame10 and museum-courtyard-1 static
  edges/triangles. Same isolated setup and exclusions as P248, current
  actor and stick above; no live console broad phase. 4F6924, 6F0D70,
  D836F8+8 → 701110, 700210 / 7004F8: first #1804, opposing #1805.
  Clearance .2 misses twice. 702D88 returns triangle 16763, PAT 1,
  t=.701181591 (supplied original local SPU results). Matching Rust
  acquire, instrumented out of tree: identical entry, exit and
  t=.70118153, PAT 1. Both attempts then discard the valid pair.
* The non-grab path at 702E04 rejects bit 6. 702E14 multiplies
  fraction by 7, rejects values below .9; **above 1.9** branches to
  7031CC, not failure. 703260–64 writes 2; 7004F8 copies this to
  skill+160. Here the original isolated winner F75750 has +160=2.
  World APs via 29B6C: (-106.021507,10.508271,59.809521) and
  (-106.257278,10.508271,59.573753), yaw quaternion
  (0,.92387944,0,-.38268372) up to sign. The prior host kept only
  +160=0, and had no high exit state or AP whitelist entry.
* 6FFBB0, 6FFD78 strict entry phase >.8. +160=2 takes 6FFF38–5C
  requesting 9FFE41B9, .2 s fade regardless of current stick;
  anim-player.bin+13F58, leaf +45178, proto.pak+7E4990 vault^fall.
  Controlled QEMU (dropgate.py, stub actor readers, no queue execution):
  idle^vault .8 does not request; .8000001 requests 9FFE41B9.
  The original exit routine at 700028–7001C0 probes only after .5,
  from root+.1Y a radius .1 downward .1 (D836F8+128), not the height
  of the balcony. Cast t=0 and .5 released via 6EE594(1), clearing
  actor+768. Misses at .51 and .7 did not release, .72 did.
  Release on time does not clear actor+768. No actor-byte equivalence
  or world mask is assumed. This is not the ordinary .3 release.
* Supplied serial leaves, P248 original mixer probe extended to
  vault^fall. 27 x 16 ms with no ground hit, period .6, phase .72,
  exit AP (0,1,0): 2D6408 returns (.2466973,.00670236,1.0805496).
  Neither a physical landing nor the second guard follows from the
  isolated probe. Distinguish the separate +160=1 grab selector.

**P265 backward check finished on its pinned pre-drop executable.**
The P254 post-Flynn checkpoint track completed 43,427 updates again:
10 tasks including both movie boundaries, museum-start and 4.21 m of
movement there. Compare P263 and P265: 36,777 matched pre-action
position boundaries; zero differences in task, button mask or printed
position. This starts at train-wreck-burning-tree, not before Flynn.
The earned-save Continue controls (well/walk vs D-pad up only, boost
hold vs tap, upper ladder, valve vs one turn) also passed:
p265/{paired,postflynn,well,steam}.json. First boost 172.336,
manhole 274.464, steam 291.920. New separate Continue: Flynn vault
35.248, boost 38.576, platform 72.496, three turns 112.304/114.576/
115.952, steam-vault 117.568. Same v3 save SHA-256
3c71eb64736f246786d3981334f4beed67036fa6afcf2c4ae901c6d17e0d30da.
These keep two CB820B4D setup warnings and on the valve branch
late say/voice diagnostics (3B6FA41C and BDD87938); not an audio pass.
This earlier executable is not the P267 high drop change.

**P267 scoped evidence.** Run tools/replay_nd_vault_drop.py on the
local executable for all eight phase and substituted hit conditions.
The mixer tool from P248 now also covers 27 frames of vault^fall
(max translation error below 6e-8 for this synthetic AP/clock).
installed_museum_vault_drop checks the retail static pair, opposite
stick rejection, held and released high exits, supplied floor touch
and ordinary miss, 19 or 27 frames, and the same terminal AP sample.
This only implements host release, not all uses of actor+768.
Private release tests: 72 focused, 19 installed Museum (overlap),
221 nonignored unit tests. Real input follows separately.

**P267 ordinary input, pinned 13701547a48595c69e95912440b677c381dca402df6eaab188edc52c11fd8ca1.**
Two isolated title Continue runs, each 21,560 updates, exactly the same
earned v3 storage slot (bacd4ff9…dc0bc1f3; see P265 for provenance),
historical P94 track and .016 s clock. No task argument, changes to
player placement, or assisted transitions. The public executable was
unchanged. First guard transition still 233.712 s. All 16,910 observed
boundaries from tick 1000 through 17,909 inclusive matched in task, keys
and printed coordinates. At that fresh W+D+Cross the P265 candidate
run-jump-long ended upstairs (−105.999, 9.500, 59.859). P267 went
idle^vault 283.504 → vault^fall 283.904 → rgn-disable-controls-1
284.784 → fall-land-medium-idle 285.168; stable (−107.398, 6, 58.473)
through the last frame before resuming W. Verified with
tools/verify_nd_museum_drop.py p267/{p265,p267}-balcony, negative
old-vs-old rejected. The 86-command prefix for reproducing this
comparison is tests/data/museum-storage-to-balcony.json, 18,120 updates.

The unchanged longer track also reached rs-put-player-in-low-cover-1
293.504, edge-cover-left 297.056, rs-around-first-corner-1 302.352,
rgn-move-npc-1 309.888, and rgn-low-cover-stealth-kill-1 317.408.
At tick 20,945 (318.544 stage seconds), despite entering the correct
low-cover stealth zone, physical Square in edge-cover-right repeated
P94's generic front entry against CB820B4D. No second-guard claim.
The two early CB820B4D setup warnings remain; missing natives empty.
Timing is stage time, not wall or the stopped card clock.

### P268–269 · Physical Square from low cover, second courtyard guard

* The same earned storage Continue, not a task launch. P268 b99549eb
  captures edge 1141, hero (−98.56441,6,50.75136), yaw 0, live CB820B4D
  (−97.40833,6.00815,51.59544), yaw .814466, knowledge 0, plus ally
  6DC8A0B3 (−99.44018,6.00026,53.40927). Both root projections enter
  the broad span of the one-metre query. The host's blanket rejection
  of this mixed set led to the same generic front action as P94.
* BCAS20097 5DC7A8 → 5DC4E4 → 5DB9E0 → 6C5258, mask C0,
  radius 2 from the locator +Y, along +Z in this sample.
  6C3CA0 (D6D468 +C) invokes 3ACB28 **before** actor enumeration.
  3AC2C8 orders by hit+1C, 3ACC54 reads a halfword at header+8;
  flags 2, not 400, keep only the earliest + .0001 window. Do not
  eliminate allies based on targeting configuration. 13 isolated
  collector controls in tools/replay_nd_paired_contacts.py.
  With measured locators, prior Backhand, supplied contact outcomes
  and the matching static casts, a controlled 5DC550 selection
  for the guard returned target but no category-3 row, then category 1
  F4E790 (Sleeper). An ally first did not. These are isolated PPU
  observations, NOT a capture of live PS3 broadphase, puppet or timing.
* Host adapter/paired_contact.rs reconstructs the last submitted ordinary
  controller layers and the 17 authored actor shapes from npc-normal-base
  and flynn-base (the latter query-only, not a new death controller).
  Resolve only one inward penetrating start where all other candidates
  are farther outside than the retention bound. Unknown, tied, missing
  or scripted poses remain unsupported. No synthesized active wall row,
  forced actor, knowledge change, script jump or case-by-name choice.
* Private P269 69cc050354ad0a83c1f5ef6956b02159ed078db11082cba5f480412b05aef6f7,
  74 focused, 222 default, 20 installed Museum tests (groups overlap).
  With the same 112 inputs in tests/data/museum-storage-second-guard.json
  and same v3 storage slot, 21,560 updates on P267 and P269;
  all 19,946 boundaries T1000 through press T20945 inclusive match.
  Guard gap −.65151 m and approaching; Flynn gap +.41711 m.
  At 318.544 s both roles enter Sleeper and at 318.848 start its main
  clip; the original marker resolves after 5.008 s. NPC-death reaches
  four script listeners. Both P262 setup warnings remain identical.
  tools/verify_nd_museum_cover_pair.py OLD NEW tests/data/museum-second-guard-ppu-select.json
  passed with the minimal isolated selector receipt and rejected OLD/OLD;
  the P267 vault verifier also still passed. This **does not finish**
  museum-courtyard-1-lower-balcony or establish PS3 visual equivalence.

### P270 · Two background patrols unblock the lower balcony

* P270 audited the *independent* background process, not a third takedown.
  ss-museum +1D97C starts 16C13068; +1DA1C tests group 308259F0 and
  variable 300889D7, +1DA2C also requires 16C13068 state B4E4034E (done).
  The action is script-funcs.bin +304/+9BC → task-find and
  task-subnode-complete(6577A65A,BA5C7494). No change to that task logic.
  +158EC and +1592C spawn npc-courtyard-22 and -23, SecurityGuard / fists,
  not guard -3 at the low wall. Their splines' +2C knot tables were ignored.
  In museum-courtyard-1-ingame10.pak +85A8C, +85ABC and +8680C the last
  knot names 16C13068 via 6F688F0E, event ID via 0F498FF3, and actor 22's
  initial stop carries AAF39867 = 3 s. ss-museum +1593C handles CC659089,
  waits 5 s and gives guard 22 route 8E8D6B4E, start -1. +1596C and +159BC
  process 98922021 and 9C533D96 after 1 s, kill each actor and increment
  755D8306 (script-user-funcs +494/+18B0 → add-int32 +404/+146C).
  +15A0C tests >= 2 before done. Neither of the alternative player region
  shortcuts (+403D8 rs-kill-intro-dudes-1, +39018 lower balcony complete)
  is required for this proof; explicitly check neither fires.
* tools/replay_nd_museum_patrol.py EBOOT.elf museum-courtyard-1-ingame10.pak ai.bin
  runs 1CAB78 → 31 under supplied flags and no live target, 23B1E8/23B6FC
  for the spline, then 23D9F0 → 23BEA4 → 710C58 → 820D0, under successful
  and empty intermediate navigation. The original emitted all three SIDs
  in both branches, with 3/13/3 vs 2/5/3 goals. This supplies arrivals,
  virtual conditions and receiver. It does not prove PS3 nav timing.
  Host deliberately accepts only this unparented one-way Walk terminal
  schema with a start projected at knot 0. No event is emitted without
  a walkable route. Wait on arrival (23D940) is separate from script wait.
* Private Release c5ff773b455aba69cc71a2ca6a6b87b81f07bbb76de62b34550476c89e1fee7e.
  Same earned storage Continue and tests/data/museum-storage-second-guard.json,
  no task flags or alternate region. Same 21,560 updates. Spawn 22/23 at
  254.432/254.448. The first event reaches the named script at 259.664,
  second order takes effect at 264.688. The final events post at 270.112
  and 272.048. Same second-guard pair at 318.544; at 323.872 the game
  changes to museum-courtyard-1-traversal-to-upper-balcony. Ending the
  subnode also completes lower-balcony-ai via tasks.bin +19748.
  The new v3 file is f00d70671846a3b31640a095459675fee0d6171fc6aa0e583375d6544b860577,
  task 6577A65A/02AC79A4. It does **not** mean the upper balcony is climbed.
  tools/verify_nd_museum_patrol.py P269_DIR P270_DIR ORIGINAL_REPORT passed
  and rejects P269/P269. P267 drop and P269 pair verifiers still passed.
  No missing natives, both prior contact-setup warnings remain unchanged.
  222 default tests, 75 focused including installed_museum_terminal_patrol_events,
  and 21 installed Museum tests passed (overlap). No public executable change.

### P271–272 · Museum gate climb, first linked inside corner

* Start from P270's earned v3 Continue at
  `museum-courtyard-1-traversal-to-upper-balcony`, not a task flag.
  `museum-courtyard-1-ingame10.pak` +42738 sets Flynn's controller
  boolean 76B1763F via `rs-drake-close-to-gate-1`. The wait in
  `ss-museum` +1C6CC follows the move to gate 2 and precedes the
  8BEA7A9A animation at +1C6DC. Upper progression is separate:
  `regionshape-5343` +45C28 posts 7451A9AA to A2CF34D6, then calls
  81A97A4C (task completion). The gate animation isn't that event.
* P270 entered the gate region at 20.784 s and Flynn ran the installed
  10.70 s climb, reaching balcony idle at 31.488. The player caught
  1923, 1921, 1914, 1919, 1916, 1917 and 922. Holding left stopped
  on 922 at s=0.101664856 for all ticks 2400..2959. FEATURE_DB_2
  (+97270, 1962 edges) explicitly links 922 (+23DD0) to 927 and
  926 to 924. The host proximity search rejected both nonconvex
  bends (endpoint separation 0.368 m, limit 0.22 m).
* EBOOT 5A5A78: 5A5E38/5A6564 choose hanging/braced. 5072E4 checks
  the linked index against the other end of the 64-byte record.
  5A6F10..64 measures current hold to *receiving endpoint*, not
  endpoint gap. For 922 it is 0.446646 m against 1.1 × 0.6 m
  (6974A4 loads AC6E6A19 from player-traversal-settings.bin +50→+A4).
  5A6D90..5A6EB8/509B90 inset 0.30/0.50 m with 0.10 m remaining.
  5A682C classifies inside. 5A6944..5A6BA4 applies the two 0.20 m
  radius sweeps, and 5A7518..5A75C4 checks reach and floor clearance
  through 4F6924/4F6BD8. D0435D17 at 5A75EC carries target +48,
  edge +80 and direction/inside +92/+93. 59F7F0→59A990→5405F4;
  anim-player.bin +688E4/+68878 map the requests to the left/right
  inside actions. These are executable addresses, not original source.
* `tools/replay_nd_museum_corner.py EBOOT.elf museum-courtyard-1-ingame10.pak player-traversal-settings.bin`
  reproduced byte-identical results twice. First twelve positive branches:
  both directions, both stances, all three links including the convex
  middle control. Eight rejection controls: missing link, entry hit,
  exit hit and floor hit for each stance. The selector and message
  producer execute in isolation, with filtered lateral, candidate
  eligibility after 596400 and collision replies supplied. These are
  not console input timing or live world-collision traces.
* `adapter.rs::linked_inside_corner` is scoped to plain static level
  reciprocal perpendicular inside bends. Reuses host foot support,
  ground casts, ledge graph and action ownership. The installed test
  resolves braced in both directions for each inside bend. It does
  not model arbitrary chains, moving rails or oblique corners. Other
  routes retain their existing fallbacks. 223 default, 77 focused
  and 22 installed Museum tests passed (overlap).
* Private Release 320a3dc22d4bcf0a83e11ddcc1e31e67e09fef124a9385a7ca022b7e110a2590.
  Same P270 save, 3,020 updates, `tests/data/museum-continue-gate-corners.json`
  (Enter through title, W/D, Cross, held A, release). First recorded
  root difference at tick 2351. Turn-in/idle → 927 at 2424, prior
  outside turn → 926 at 2608, turn-in/idle → 924 at 2798. Added four
  original rechecks at the last two incoming distances along each rail.
  PPU 5A6F64 rejects 0.662538 then accepts 0.655187 m on 922;
  0.666447 then 0.659083 on 926. Total 24 isolated cases, twice.
  `tools/verify_nd_museum_corner.py OLD NEW WITNESS` compares both
  transition pairs, both acquired anchors (<0.003 mm against logged
  values; this is not a pose measurement), the matched climb and Flynn
  preconditions. Rejects the blocked run as its own positive control.
  No missing natives or script errors. The player is still hanging on
  924, not yet on top of the balcony.
* Same 21,560-update storage-room control as P270 passes the drop,
  second guard pair and patrol verifiers. All 20,560 captured
  `nd-boundary` rows from tick 1000 and resulting v3 save byte-identical.
  Two known contact/setup warnings are unchanged in that longer run.

### P273 · Upper balcony, from a held edge to the far floor

* The task name alone gave a false positive: the opening into
  `regionshape-5343` advances to upper-balcony at 46.176 s **before**
  the player is over the rail. This is a normal Continue from P270's
  earned v3 traversal save (SHA-256 prefix f00d7067); both runs have the
  same unedited controller track `museum-continue-upper-edge-vault.json`
  (0dff095f), 3,540 updates at 16 ms, no warps. Same twelve edge
  acquisitions from 1923 to 1635, same position rows through tick 3150.
* Original BCAS20097 PPU: 59F398 reads Cross rise (+928, bit 0x20),
  braced 6EF8E4 → 6EF5A8 → 6F0A78, hanging 6F274C → 6F0D70.
  Under the supplied ordinary no-higher-transfer conditions 5A2848 →
  5A29EC → 6F2D24 → 6F2A78 → 700EC0 dispatches group 4. In
  `tools/replay_nd_museum_edge_vault.py`, four isolated retail controls:
  no press → none, braced → F75990, hanging → F75870, collapse veto →
  none. The braced top/exit APs are (-95.41819,13.5,40.05745) and
  (-95.66819,13.5,40.05745). 703670 reorients the entry; 6FFBB0
  handles the 0.8 transition. The local original job check on the
  relevant static triangles found clear/clear and floor #16857 at
  fraction 0.2 on the three casts in 701408. The portable discriminator
  **supplies** those cast results and 17 candidates, not the full world.
  700320 requires the closest passing pair; this slice covers direct
  parallel level exits, not arbitrary endcaps, falls or moving owners.
* `anim-player.bin`+13DA8 selects ledge-grab^vault vs ledge-hang^vault
  through 44998. `tools/replay_nd_vault_motion.py` adds 99 isolated
  original AP samples (including run and idle exits) to the prior 183.
  Implemented in `player/vault.rs`, `player.rs`, `adapter.rs`. Release
  tests: 223 default, 78 targeted, 23 Museum (overlap, not additive).
* `tools/verify_nd_museum_edge_vault.py OLD NEW WITNESS` passes P272
  320a3dc… vs P273 307786de and rejects OLD vs OLD. Cross+forward on
  tick 3150 formerly remained on #1635 at s=0.71432173 through 3539;
  first changed root at 3151, edge^vault 50.384 s, vault^run 50.864,
  run 51.664, rs-walk-out-1 51.952, rgn-vox-guards-spotted-1 52.880,
  standing at (-102.500,12.500,40.040). No script errors or missing
  natives. This verifies traversal only. The Continue trace runs an
  earlier AI arm than the uninterrupted route; arriving at the voices
  is **not** evidence of the corresponding guards or their interaction.

### P274 · Restore the parallel AI arm after loading a checkpoint

* The triggering region and the guard voices are **independent** of
  successful actor creation. In museum-courtyard-1-ingame10 +45C28,
  regionshape-5343 sends 7451A9AA to A2CF34D6 and also completes
  02AC79A4. ss-museum.bin +1B24C starts 17E4F96F: +1B25C and +1B28C
  request npc-courtyard-4 and -5. Before this change, a cold Continue
  started the wrong arm, leaving that mailbox unbound. Both event
  misses were in the native log, not the missing-native counter.
* Retail 7E5058 → 7E15D8 → E01788/7E6384 → 7E6108(task,0):
  the zero does not suppress +3C (7E6220 → 158288). Installed
  tasks.bin +18A18, +19748, +17D58, +19E80 call script-funcs.bin
  81A97A4C (+304, code +9BC) to complete start, lower, upper and gate
  AI respectively. task-find 143358 and task-subnode-complete
  13F5E4 → 7E6C60 complete records even without live processes.
  tools/replay_nd_museum_restore_arms.py runs this actual PPU walk
  and then independently checks eligibility using 7E40B8. Eight
  checkpoints, eight negative controls (only the four end callbacks
  omitted in guest data). Traversal gives statuses 3/3/0/0 vs
  0/0/0/0. This supplies a minimal registry, storage/catwalk already
  done and no running processes; it is not a PS3 gameplay trace.
* ss.rs select_task now projects skipped predecessor completions via
  task.rs restored_sides. Execute the real closure and task wrapper
  against a task-only receiver, not a synthetic mapping from level
  names to AI. Does not execute unrelated world-affecting callbacks,
  replay live entity state, or modify the active task-end path.
  installed_museum_resume_uses_end_callbacks_before_starting_eligible_arm
  covers all eight checkpoints. 223 default and 100 focused Release
  tests (24 Museum, overlap). Private Release
  89bb61aaa2f889c72f6367e786163ded6e0e8231ca2f38d66e722dddcb1cbf4e.
* tools/verify_nd_museum_restore_arms.py OLD NEW WITNESS CONTROL passes
  P273 vs P274 and rejects P273 vs itself. The 21,560-update earned
  storage → lower balcony control matches P272 on **all 20,560**
  logged boundaries and the v3 traversal save hash f00d7067…,
  including upper-balcony-ai, no missing natives and the same two
  earlier CB820B4D contact-setup warnings. On reloading those exact
  bytes the former start-ai now matches the uninterrupted control's
  upper-balcony-ai. With identical input, 3,540 updates, identical
  grips and logged player positions, trigger 46.176 s, NPCs spawn at
  46.192 and 46.208 s. Both uniform bodies and heads 03/05 submitted
  visible at authored transforms. No script errors or missing natives
  on that shorter Continue. P273 paired vault verifier still passes.
  The longer control ends before the upper climb. Neither test
  proves camera visibility, combat, or end-to-end gate progression.

### P275 · The upper partner event and its receiver are different contracts

* Original BCAS20097 EBOOT.elf (compiled game, not source):
  `python3 tools/replay_nd_museum_melee_state.py "$ELF"` executes the
  original 5D02E0/5FC04C initializers and isolates the 5DB0D8 handle,
  5DB1D4 gate, 5DB3F8 global and 5DB4B0 target packets. Category 1,
  rows 31–37, both upper guards. Entry emits **46176A87** (one type 3
  target symbol) *before* the separate NPC message. The receiver's
  slot 3 on SecurityGuard (D68F38, 234618) is not a combat or health
  flag. The original 2296A8 poll through 1E2968 → 23437C → 5FB404
  checks the active descriptor and the **NPC** base layer. 84 probes:
  intro 1, follow-up until but not including ratio .9, phase 3 off,
  and mismatched target false. Handle/phase fixtures are supplied;
  not execution of the entire melee selector, AI or scene.
* `paired.rs` checks both rigs and the intro/follow-up clips on the
  installed bank. `Stage::own_player_pair` binds both animation tokens
  and starts the event once on entry, not again on follow-up.
  `ss_npc.rs` reads ownership/phase; `Runtime::post_player_pair`
  reports the same target symbol to the script listeners. The existing
  front combo choice is **not** the full retail action selector.
  224 default, 101 focused Release tests (25 installed Museum; overlap).
  Private f5bf62313c4f60f2ea423027364cab7d51ee1fac826a5d0abbba4b7a69beb08b.
* P274/P275 paired Continue, save f00d7067…, identical
  `tests/data/museum-continue-upper-guard5.json`, 3,970 updates at 16 ms.
  T3150 Cross clears the top lip, 53.184 rs-force-sighting-1,
  T3490 Square (55.824 s) schedules both row 35 enters on player and
  D10446FF. P274 no partner notification. P275 one listener logs the
  target **5** and starts Flynn's handler, but BAD TARGET, five new
  script errors (1 invalid move, 2 null locators, 2 nav queries) and
  only Flynn's half of the animation. A positive event result is not
  acceptance of the interaction. Both builds also move the player
  root from (-106.738, 12.500, 39.888) to (-104.788, 12.504, 39.542)
  in the next tick; no original equivalent root comparison yet.

### P276 · Preserve typed SS event payloads across the partner dispatch

* Installed ss-museum +1B3CC listens for 46176A87. +1C82C polls
  ownership; +1C86C sends D764E03D to ss-flynn-kills-1. The
  three arguments are *tag/value pairs* (op tag 4); the receiver
  +1564C/+1565C/+1566C wants three symbols, not six raw words.
  `python3 tools/replay_nd_museum_event_payload.py "$ELF"` exercises
  the original serializer and accessor in isolation, not the whole
  dispatch. BCAS20097 83DA8 → 83430 → 82FF0 and 854F4, 81EEC then
  82E4C (record type 3). Both targets checked: D5C55B48/30703FF1 or
  D10446FF/6BD1E33B, then F1C86E47. Previously the first target was
  literally 4. +156DC takes the **actor's** locator instead of
  substituting the neighboring named stand.
* ss.rs EventArgs and ss_misc.rs net-send-event now distinguish these
  pairs from already packed native words and apply the original scalar
  read types. A vector's argument position is kept; not claiming full
  vector or network support. 226 default and 101 focused Release tests
  (25 installed Museum, overlapping). Private
  c59c4eb75e816664329ba3f7b229d59d595280a6a72c96ab308c63183ebb89f8.
* `tools/verify_nd_museum_melee_state.py P274 P275 P276 PAIR PAYLOAD`
  on three identical Continue/guard5 runs: 2,316 matched pre-action
  boundaries. Flynn starts to #4 at 55.840 s; +1577C/+157BC both
  actors begin their distinct 2.60/2.30 s actions at **56.864 s**.
  Both #4 head and body submit positive weight on the receiving clip.
  +157DC notifies five death listeners. The old bad target and five
  script errors are gone, but the stricter `--require-clean` still
  fails: a subsequent contact override cannot find dead D5C55B48.
  #5 body still lacks an animation layer at end. Neither the player
  placement nor the full courtyard fight is accepted.

### P277 · The upper guards lose their base pose upon becoming aware

* Both installed museum-courtyard-1-ingame10.pak records (+71760,
  +720E0) use the non-flashlight guard bank, holstered. ss-museum
  +1B33C/+1B34C changes demeanor to 1; BCAS20097 227118 → 1A3EE4 →
  21CDE0 → 219B04, 1EDA40/B174EC selects aware A05B6C4E. In
  anim-npc.bin +C68, tree +5684, nested mixes +B9D8/+B9F0, the leaf
  +1704C C777F305 binds grd-idle-c-nw, while 0FA531DC/4D05AE1F
  have no binding on this chain. Installed regression
  installed_museum_aware_guard_retains_base_under_unbound_pose_leaves.
* `tools/replay_nd_museum_guard_pose.py EBOOT.elf anim-npc.bin anim-security-guard.pak`
  supplies descriptors to the original 2E0C14/93245C and 2E1044.
  Root joint mask fffffffe00000001ffffc00000060000 equals the bound
  base; both missing operands have empty masks. The PPU emits one
  decode and two null/mix pairs even with blend weight 1. Controls:
  all missing → one null; identical coverage → one decode. Not
  execution of the SPU, retail streaming or a captured retail frame.
  Host anim_tree.rs Graph::evaluate_bound previously treated an
  unresolved leaf as full coverage, removing the absolute base
  before Animator::present discarded the missing leaves. Preserve
  the base for this sparse operand; no replacement clip by name.
* 226 default, 102 focused Release tests passed. Private
  41071d37f7c4c722207bca8bf9f0c99a999f641033006ca601ddee9a032ed509.
  `tools/verify_nd_museum_guard_pose.py P276 P277 ORIGINAL` compares
  the same 3,970-update Continue/guard5 track and logs #4 submissions.
  53.200–56.864 s: 230 continuous ticks per section, empty → positive
  advancing base on both head and uniform. #5's final head and body
  now carry that base too. Same 2,316 approach boundaries and
  timestamped event inventory, including the 56.864 s pair. Same
  residual post-death contact warning. #4's final submitted body
  location differs (-106.657,12.531,41.327 → -107.401,12.720,41.492);
  position, death physics and full-fight parity not accepted.

### P278 · Museum guard HP and contact-registration lifetime

* The event +1B3DC in installed ss-museum.bin handles npc-killed
  80618D78. Its for-group 34434447 still overrides contact status
  on the named members. A1BF0 → A0A88/A0CE8 → A09AC copies
  the member symbol (+4) without a health filter. Counting alive
  (220CD8) is a different operation. Guard actor +1B8 →
  1B12E4 → 1A4940 changes HP; +128 reads health. Neither
  equals the +58/+5C → 1B6C78/1CA9E4 → 1DDBE8 deregistration.
  Both 227D88 and 227828 go through 1E2968's generation-valid
  registry (EC3484+10) and the +9828 contact process.
* `tools/replay_nd_museum_contact_lifetime.py ELF` exercises the
  isolated original paths. At both 100 and 0 HP the same registered
  handle reaches 1D6748 with statuses 1/2/3; seeded knowledge gives
  0/0/1 for the confirmed-contact probe. Stale generation and
  removal both fail. Not the full contact update, contact
  arbitration, or a prediction of the exact release frame.
  Host Stage::npc_die previously evicted the only knowledge record
  with the live NPC. Agents now preserves just the defeated
  owner's contacts, not AI orders, until release/reset. Missing
  owners still report an error.
* 226 default + 103 focused Release tests passed. Private
  3e21ab028d2d3a7b339d86cd590b58e94d9811c868e743fbd3602c8ac94efc7c.
  `tools/verify_nd_museum_contact_lifetime.py P277 P278 ORIGINAL`
  on the 3,970-update Continue track: 2,970 identical input/VM
  boundaries, 462 identical pre-pair guard section samples,
  unchanged #4/#5 terminal transforms and animation layers on
  body and head (same SHA; GLB registry index can differ).
  Script errors 1 → 0; no missing natives. P277/P277 fails the
  clean requirement. `verify_nd_museum_melee_state.py` also passes
  with --require-clean (P274/P275/P278). Still not complete:
  at 55.840 → 55.856 hero jumps ~1.98 m while starting the
  controller's generic combo; #5 is not defeated.

### P279–P281 · Distinguishing the SP frame from MP clip aliases

* Same P278 v3 Continue, 3,970 updates,
  `tests/data/museum-continue-upper-guard5.json`, Square tick 3490.
  `ND_TRACE_COVER_PAIR=1 ND_TRACE_GROUND_PAIR=1` in addition to the
  previous verifier flags. P279 4f8250b5 captured the actual pre-input
  run-idle (`move^idle2`, 1.760 s) and both target states. At simulation
  55.824, #5 is ~1.188 m away; #4 ~2.092 m. The host chose #5.
  55.840 → 55.856 are *boundary*, not animation, timestamps.
* Original BCAS20097 executable: 59F7F0 → 57F9D8 → 5DC638 →
  5DC4E4 → 5DB9E0 → 5D4EE0. The SP descriptor for these supplied
  first contacts is F40E30 (D750A8), **not** the MP F4F920 descriptor
  merely because the clip IDs are the same. P275's event proof stands;
  it did not establish the SP selector or its later phase gate.
  234618 → 234504 → 233990 reads `ai.bin` archetype +A0
  (security-guard-fists +7980 → +FFCC [0,0]), not the contact's 4.
  +28 5CAFEC → 5D7134 → 68DDA8 → 29AF4 / 2BE1C places the frame
  at the **receiver**, forward along the horizontal hero-to-receiver
  line. +164 5D4168 keeps the intro frame. 5C7D04 supplies intro
  table 875656B6. Profile and difficulty controls select different
  descriptors. Reproduce with `tools/replay_nd_museum_ground_frame.py`;
  #4/#5 supplied independently, not the original first-hit arbitration.
* The initial host locator was the hero. P280 2828698c still jumped
  1.980463 m: the entry predicate compared normalized health to 100.
  P281 85b671d6ba365f12c1be3b8124f937ff5cf0980f22ae8dcdfba6555e2f74e020
  uses raw points separately from 1.0. Restrict to registered healthy
  stationary front entry with both actors' actual bindings and normal
  profile. The choice and event time are still host approximations.
* 5D3310 → 68BF70 → 4FD72C → 4FCE28 → 2E7C38 schedules
  player-combos +50 (0.2 s, curve 1) on the hero. Compute located
  world roots *before* mixing out of stationary idle. Compare with
  `tools/replay_nd_museum_entry_motion.py` (isolated original 2E27D0,
  2E2A5C, 2E5010, 2D6408, supplied leaves, no full graph).
  P281: 103 focused and 228 default Release tests passed. No entry
  jump, next step 0.05772 m. Sixteen samples agreed in position
  (max 0.011 mm raw, 0.734 mm rounded publication) but **failed**
  quaternion error at 0.001767. No claim on full-body pose.

### P282 — Museum front pair: verified entry rotation and automatic handoff

* The uncorrected P281 quaternion was consistent with the guest 0x40
  alternate; active 429D344E has flags 0x200004 instead. Project the
  incoming located hero root to yaw before mixing in
  `ScriptAnimation::presented_root`, only for the traced front pair.
* Isolated retail `tools/replay_nd_museum_sync.py`: 5CA984 → 690A10
  consumes 0.016 s per active step. 68E2D8 → 2EAD8C gives 3.0 s⁻¹.
  5D1E60 → 5D2878 → 5D4168 retains the intro frame. 5D2A70 →
  5C92DC → 5C8A80 reads the +4C receiver allowlist. The two
  player-combos.bin intros +1844/+18B0 select +9B0/+A1C, respectively.
  5D2AB4 queues the hero without a fresh 0.2 s blend, 5D2AE0 sets
  stage 2 and the pending receiver flag. 5CA4B8 installs the matching
  receiver phase at zero. No fresh edge required. Implemented in
  `Stage::advance_guard_sync` with liveness, serial and binding checks.
* Private 6b14b40545c94a7203d14195da86a31ed8527a829797f4117bb340a3d43b7baf:
  228 default and 103 focused Release passes. Real Continue, same 3970
  ticks, lower balcony. One input at 55.824, both +A1C clips
  05DDC2CF/1C82C40F at 56.160 (+21 ticks), other guard #4 handled by
  Flynn separately. `tools/verify_nd_museum_entry_motion.py --sync`
  against P280: no jump, 0.057723 m first step. All 16 hero samples
  pass (raw 0.0102 mm, published 0.734 mm, quaternion 1.89e-7 max).
  P281 replay fails that comparison. This is not defeat of #5,
  full-body contact parity or a no-checkpoint playthrough.

### P283 — timing of first receiver-side points

* `tools/replay_nd_museum_receiver_points.py` runs the isolated retail
  5D3768 receiver branch, including +84 → 5CA4B8, stopping at +30 →
  5CAD1C (animation queue) and resuming at LR 5D3BE8. With a live
  receiver and the measured normal conditions (+412=0, pending +456),
  5D3C40 → 5D4D98 → NPC +234 1BD550 → 1B12E4 → 1A4940 →
  A297C writes points on stage 2, not stage 1. Stop before +78.
  Sixteen cases: both rows, no pending controls and the discontinuous
  21→1, 20→5, 6→5, 5→5, 1→1 boundary. Neither lethal resolution nor
  arbitrary incoming attacks are inferred.
* In this owned pair only, defer generic one-third press damage to
  the actual sync handoff. Don't emit a duplicate hit or a second
  event. Check changed serial and consumed handoff independently.
  229 default and 103 focused Release passes; private
  0cf0de88e38acc80019f71e6efc3d30c5e9d82cfcf0f2bc4fc4bd30b99959bb5.
  Same Continue replay as P282: a single 100→80 at 56.160; all
  2,970 traced VM/position lines identical; all 16 root checks pass.
* Independent negative control: add a fresh second Square at tick
  3523 (+12 active steps). Same first handoff, but at 56.352 the host
  immediately acquires a generic new locator and starts idh-punch.
  Retail 5CA984 → 5CE4A0 buffers instead. In
  `tools/replay_nd_museum_chain.py` +A1C row, ticks +7 and +33 reject,
  +8/+12/+21/+22/+32 accept, and +12 delays advancement to +21
  (56.496, nine ticks later). Conditional decoded button and owner,
  not a prediction of first contact, random draw or terminal defeat.

### P284 — second-press ownership and paired follow-up

* BCAS20097 5CA984: 5CE4A0/5C87EC check the last phase using
  5C7174 before 690A10. Stage 2 on the +A1C branch buffers the
  next rising edge as 4. 5D1E60 consumes the updated phase strictly
  above +20; 5C92DC/5C8A80 use +14 on the original default combo
  and filter 11 → 10 receivers with +48. 5C903C rotates into the
  pool and chooses its first least-used pair. Reproduce conditional
  original +2740 under 90A920(1,FFFF) initialization, not the state
  of the entire game's random stream. 5D4168 uses the incoming AP
  reference, then 68D404 and 5D3B78 queue both roles. Independently
  check 22 receiver transitions with replay_nd_museum_receiver_points.py
  --chain. Credits do not assume a third strike or a lethal outcome.
* In this verified branch only, retain both live outgoing poses,
  defer points until the correct handoff, and consume the second
  edge without acquiring a new target. Private Release
  3ff0ac86405da453e9f79bb76e0f9bad063048e3afd02af47f0946b9240c2f8f:
  229 default, 103 focused tests, then 3,970-update Continue
  (identical v3, track and first 2,523 traced boundaries to P283).
  At 56.352 s phase 0.264 buffers; at 56.496 s 0.504 triggers
  55D7A23F / CF2A5EF1, 80→60. Edge displacement 1.353 m→2.73 cm,
  handoff 3.01 cm, peak 3.41 cm over 30 ticks. With actual pre-hit
  transforms, replay_nd_museum_chain.py returns locator error
  3.58e-7 m and quaternion delta 9.47e-8. verify_nd_museum_chain.py
  also checks one #5 event, one Flynn/#4 death and no script errors.
  This is neither a normal-route acceptance nor a #5 defeat.

### P285 — preserve third input until the original pair and impact

* Separate three-edge regression (Continue, not an all-chapter pass):
  identical P284/P285 v3 profile, 3,970 updates and first 2,556 traced
  boundaries. At 56.880 s P284 discarded the second pair, selected stage 3
  with no entry pose and displaced the player **1.218 m in one update**.
  This is not a claim that the old task could not progress.
* BCAS20097 5CE4A0 (+1A0) checks input before the 690A10 advance;
  5D02E0→5CDD48 reads +420, not +468. 5C87EC schedules action 2;
  5D1E60 waits for the strict phase threshold. replay_nd_museum_finish.py
  calls isolated original code with the installed specimen: +22/+48
  reject, +23/+24/+32/+47 accept. Preserve the intervening 5C9230 RNG
  draw for side 3; 5C8A80 excludes two, 5C903C selects +310C from five
  in the conditioned 90A920(1,FFFF) run, not a full-game RNG trace.
  replay_nd_museum_receiver_points.py --finish checks 14 transfers
  across seven candidate pairs: no points removed at that handoff.
  +2C marker 10/30 from 5C72D0 is separate from exit +28;
  5D1E60→5D77A4→1BD550→1B12E4→1A4940 and A297C change 60 to 0.
* Private 79904faa390fd1731d7502c168f0a2ed9afc8a125bc7a06c00a6584662f071d3,
  229 default + 103 focused tests. verify_nd_museum_finish.py: at previous
  phase .368, edge 3556 buffers and moves 4 mm; at 57.008 s phase .512
  handoff moves 1 mm to 299F209A / 1841CBE5, conditioned original AP
  error 2.75e-6 m and quaternion delta 7.47e-8. At elapsed .336 s
  (57.344 s) the same live pair settles the marker once. Both logs show
  one #5 and then one Flynn/#4 death (not an inferred reversal).
  Pre-gate starts at 58.960 s vs 59.024 s, no script error or missing
  native. Not evidence for generic melee completion, alternate inputs,
  final physics, feedback/cues, or entry into the gate.

### P286–P287 — Museum gate: dispatch, guard patrol and live route replacement

* The original entry is region 17 at +39978 of museum-courtyard-1-ingame10,
  event 7451A9AA. In ss-museum.bin +44FC state 8E93AC28,
  +1DA6C opens the gate, spawns group 2A041442, and owns the camera
  window. This flow by itself did not prove anyone walked. P285 reached
  the task with all three guards rendered at the exact spawn locations.
* BCAS20097 1E34B0 → 1CF7A8 (+BC), 1CAB78 skill 31 with no higher
  priority client, 296610 → 23D9F0 → 23B068 → 23BEA4. +2C has
  separate knot columns 0F498FF3 / 6F688F0E / AAF39867. #6 +71A70
  (717593D2, +85BAC) sends F5EFF103, 68D276C3, FC87C2D0.
  #7 +710F0 (F1E533B5, +85B7C) sends F5EFF103 at the first knot
  only. #9 +723C0 (E844A1DA, +85BDC) has just a two-point walk,
  zero wait, no sender. P285 admitted terminal-only notifications and
  therefore rejected all three. P286's installed fixture also checks the
  disabled-path negative, strict distance test and movement bound. It
  permits the existing walk controller's 5 cm stopping radius rather
  than moving actors to their mathematical knots to satisfy a test.
* On FC87C2D0 the +1DA7C receiver sets Flynn's 59936094 and switches #6
  and #7 with index -1. For unsupported orders the previous host used
  spline distance zero as an actor position instead of a navigation
  goal. P287: 22DBC8 → 1CDFC0 → 23DC90, 23CFF0 → 35DB8 / 35AE0.
  Open mode 0 becomes 2. #7 (FCA6156C, +8599C) projects at the end
  of the spline, walks toward 16 then 15 ... 0 and reverses. #6
  (7C36B50B, +85C0C) goes to 1, 2, 3 and posts 26CE6738 on stop
  before waiting 1,000,000 s. #9's separate +1DA8C command
  (E5078703, +867DC) starts at 4 in the isolated order probe, waits
  3 s at 4 in both directions and sends 0C14972C at 6. The order
  fixture checks 21 and 19 successive goals for #7 and #9, and 3
  holds at 4. 23D940 resumes only after elapsed exceeds the wait.
  This only implements the open, short-leg shuttle subset and bounded
  one-way cases. Host nearest-point sampling and navigation remain
  approximations. No unverified route teleports were used as controls.
* tools/replay_nd_museum_patrol.py ELF PAK AI --gate and --orders run
  the unmodified native routines on local retail data, with supplied
  navigation results and instrumented receiver lookup/mailbox, not
  retail gameplay. Repeat --orders --starts with #6 arrival positions
  (keys dc476026, d8867d91, e408dd9b from the installed knot fixture)
  to check the reordered goals from measured host coordinates.
  P286: 104 focused + 229 default; P287: 105 focused + 229 default.
* Private 7315803c607cf50b0dd7828e155d16ec9688e2d5570ae7e71c281bc1468edb0d
  vs P285: title Continue on the same temporary P270 v3 lower-balcony
  profile (digest f00d70671846a3b31640a095459675fee0d6171fc6aa0e583375d6544b860577)
  and tests/data/museum-lower-balcony-to-gate.json, 5810 updates at 16 ms.
  tools/verify_nd_museum_gate.py OLD NEW GATE_JSON ORDERS_JSON passed.
  80.880 region, 80.896 up, 81.392 camera and spawn, 81.408 movement,
  85.632 FC87C2D0, 85.648 both route changes, 86.912 down, 89.152
  26CE6738 delivered, 90.400 camera release, 91.152 gate task.
  No listeners for F5EFF103 or 68D276C3 there, as authored. The 484,
  721 and 154 patrol samples reached each actor's presented transform,
  maximum step 0.024014 m; scripted timing unchanged. No missing
  native or script error. At 91.17 Flynn was sent to ap-vault-1.
  This run does not prove his vault, #9's second command in live play,
  the rest of stealth, visual quality or normal entry from chapter start.

### P288 — Use the normal vault request on the gate rail, not a basic jump

Static check before runtime edits: in `museum-courtyard-1-ingame10.pak`
FEATURE_DB_2 directory +97270 the paired lips here are #462 (+1CAD0,
0x8016) and #459 (+1CA10, 0x8012). BCAS20097 PPU 6F0D70 → D836F8
skill 701110 → 700210/7004F8. The unmodified player crossed the same area
with a basic jump but **did not** reach the lower side. The two proven
host exclusions in player/vault.rs::pair:

* 7024BC..2504 measures opposing normals. 702790..7F8 keeps that first
  normal **inside** 25°, not the player's aim. Outside, 702ED0..2F84
  blends toward aim with sine weights `sin(t θ)/sin θ` for aim and
  `sin((1-t) θ)/sin θ` for normal (t = 25 / degrees(θ)); normalize.
  The resulting axis drives direct 6C4344 crossings, placements and all
  three casts. The host had rejected outside this cone altogether.
* 702DD0..703120: 378544 reads edge flags; 0x24 is a branch mask, not
  unconditional failure. In an ordinary standing request with the two
  .2 casts clear, a valid floor, PAT bit 6 clear and no forced catch,
  58DE3C tests **bit 5**. #462, bit 2 without bit 5, takes 702E04,
  7031CC and +160=2, not +160=1. Keep the latter unsupported rather than
  treat a vault-to-grab as a fall. F503FC+173 = disable-vault-to-edge
  (671EC8), +313 = force-vault-to-edge (672C9C), +36 > 10 can also
  request a catch for a drop ≥ 2. See 142788 camera-local-space and
  81ED70. Neither force/disable SID occurs in any of the installed 177
  dc1 modules. camera-local-space occurs in ss-sham, ss-train and
  ss-warzone, not ss-museum. This normal static path does not implement
  those other settings, a moving receiver, redirected endpoint or grab.
* `tools/replay_nd_museum_gate_vault.py ELF INGAME_PAK`: 8 isolated
  requests with original PPU and the owner's packed edges. Supply actor
  readers, the ten local candidates, no competing scripted owner, and
  sweep replies independently measured with the local HavokWwsSpherecast
  job on supplied static triangles: 702C98/702D00 clear, 702D88 #14935
  PAT 1 t=.486711979, depth 3.407. T6123 foot (−116.53571,12.5,47.38348),
  aim (−.9037307,0,−.42810148). 29B6C entry (−117.45049,13.506984,
  46.956913), exit (−117.752754,13.506984,46.815964). 30° gives those
  same APs, 15° keeps the root Z. Forcing a catch, +36=10.125 or changing
  only bit 5 in guest RAM gives +160=1; force + disable, or +36=10,
  gives 2. No reconstructed whole PS3 world or live PS3 timing claim.
* Release `installed_museum_vault_gate` covers actual and both angular
  controls plus the altered bit-5 negative. 106 targeted tests passed
  (including prior storage and edge starts), default 229 passed and 183
  ignored. No public binary replacement.
* `tools/verify_nd_museum_gate_vault.py OLD NEW WITNESS` checks
  P287 7315803c against private P288
  f1101ce3d802d29296106ac786d02ec473ad161a6ea5a59ec6cb8d32cbd7eee7.
  Title → Continue on the earned v3 lower-balcony profile (f00d7067);
  `tests/data/museum-lower-balcony-gate-cross.json`, 6,600 ×16 ms,
  headless, muted, no start override. All 1,020 input boundaries match.
  Positions agree T5580..6123; first difference T6124. Cross 97.952 s:
  basic jump and final (−117.309,12.5,45.486) before; run^vault →
  vault^fall 98.352, first far side T6155, fall-land-medium-idle
  99.408, sustained (−119.340,10.5,46.348) after. A transient idle
  between 98.944 and 99.104 while descending is observed, not yet
  compared with the live original controller.
* Region 26 `regionshape-5376` +3B7B8 posts FC87C2D0 and D074254A
  to E0DBD7D6. +1DA8C replaces #9's route with E5078703 at -1.
  Only P288 enters at 99.328, first order sample 99.344. #9 moves
  through targets 4..8, 3.024 s sample gap at 4; 0C14972C posted
  once, 103.632. 202 samples, maximum displacement .024008 m, last
  (−119.382,10.55,63.014) also on the visible body. No native/script
  error. Both controls: ss-museum +1C96C..1CA3C sends Flynn to
  ap-vault-1, 93.264 courtyard-1-vault-2 (1F034DA9), cover-4 95.38,
  dialogue, 59936094 101.23, cover-5 103.68 then waits for 268B21F6
  103.90. This is expected pending #9, not proof of the stealth exit,
  normal entry from the previous chapter or full courtyard acceptance.
