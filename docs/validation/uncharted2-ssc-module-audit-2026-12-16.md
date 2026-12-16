# Uncharted 2: sampled SSC/VM integration audit (BCAS20097 01.00)

Scope: installed original PS3 executable and data against the current Naughty Dog adapter. Static program/data plus bounded CPU module fixtures only; no game, chapter replay, screenshot, audio, media recording or publication. The frozen Tenzin AP/SSC completeness gate is unchanged. Addresses are original PPU virtual addresses; offsets in `*.bin` or `*.pak` are within the decoded/relocated payload.

## What the inventory measures

Original executable SHA-256: `dc31f822fc68e31f1afc2b99f77b389faacbdb5c7066fa203373cb877d43c8dd`. Native metadata starts from actual static `{OPD, object, C name, script name}` and dynamic registration records (`1538C0`); a name with a zero recorded entry is not evidence that the PS3 lacks functionality. In local retail `dc1.psarc` 1.3/zlib, conservative control-flow enumeration of 177 modules and 52,401 relocated script-lambda records found 60,033 reachable-by-static-branches direct native `Call` sites, of which 60,028 resolve to 580 distinct names in the current 836-name inventory. This is a count of static instruction sites, **not** execution frequency, number of system contracts, count of native gaps, or original world/release parity. High-level DC `CallFf` helpers, runtime-dispatched lookups and task-manager records have separate semantics. The six sampled relocated PAKs (train A/B, Museum sewer/first courtyard, Ice Cave temple, War Escape trainyard) are separate lower-bound checks; their code/statics layouts do not necessarily satisfy the same recognizer. No use of the historical “21” as a denominator or remaining count.

## Auditable cross-section

States: **missing** = no handler, or recognized name still deliberately no-ops; **partial** = handler/state exists, but a relevant original consumer or boundary is missing/unverified; **module-backed** = a bounded original/data-aware offline module verification exists, not full game parity. Some rows contain multiple independent boundaries.

| Area / state | Original reference and authored occurrence | Current host source; conclusion or counterexample |
| --- | --- | --- |
| Registered tutorial card and lifetime · module-backed (selected profiles) | `D46D4→D45C4`, `D0448/D0E08/D1AF0`; `ss-global.bin +133C4 / call +1E5C4` shows `3F633210`; `ss-museum.bin +14C9C / +1EA2C` shows `96AE1001`, `+14CEC / +1EB1C` despawns it; 39 spawn and 23 despawn direct sites. | `ss_misc.rs::{spawn-message,despawn-message}` → `Stage::registered_message/hide_message` → `hud.rs::RegisteredMessages`. Existing `installed_museum_stealth_card_uses_registered_text_real_clock_and_square` / `installed_boxcar_tutorial_is_a_nonmodal_profile_gated_card`: fresh button vs held, text and clock, retirement/overlay profile. Do not extrapolate these to every message type or boot dialog. |
| Context hints, input and interaction gate · module-backed (selected cases) | `display-button-hud=13CB68` (138 sites), `script-user-funcs.bin +6C4 / +2C00` requests HUD only on its eligible player state; same helper separately checks input. `ss-museum +1D28C` (well) uses that helper; `ss-train-wreck +16F28` uses authored door marker/facing. | `ss_misc.rs` requests `Stage::display_hud`, separately from native control and actual animation. `installed_boxcar_door_facing_gate_controls_the_retail_prompt`, `installed_museum_boost_uses_native_player_state_and_original_script_button_mask`. A prompt appearing is not action acceptance. |
| Difficulty-menu secondary text · P605 implemented, module-backed | BCAS20097 `menu.bin` `PAGE_NEWGAME +1E4`: button `+2DB4` type 2 with main key `C07F185F`, provider `0x1D`, auxiliary key `3862FCB0`. `4330C8` publishes provider +44, `401FFC→40C5A8` calls the secondary `41AF5C` selector 1 and hands the text to `40082C/400564`. Normal's installed row +2E44 has no such secondary text. | `adapter.rs::menu_rows/ui_layers` had dropped the second channel. `menu_font.rs::MenuFont::menu_label` now places the catalog text alongside the measured main label without adding a row, changing the subtitle path or leaking into the next page. Three original locales, wrong selectors, Normal and empty help checked, no rendered scene or claim about all missing menu text. |
| Plain main heading / explicit text fallback · P606 module-backed | PAGE_NEWGAME +1E4 and PAGE_PAUSE_MOVIE +2F4 store main keys at page +0x0C; 435120→417F10→41A9D8/3FE77C→41B67C and D0448@D07A8→92949C delimit those queries. | menu.rs::pages, adapter.rs::ui_layers/hud_layers and hud.rs::RegisteredMessages distinguish missing vs no query, and publish the two real headings. 9293B0 for film captions stays raw. The distinct saved Continue secondary 41FE48 is covered below in P607. |
| Saved Continue/Play inline chapter · P607 module-backed | PAGE_PROFILE type-2 provider 15, 8C6AF4→7E6D70 and 41FE48→7E5FE0→7E1238/7E3620; then raw 9293B0 or 41BC9C. | task/profile_label.rs and adapter.rs consume the selected typed save identity. Original all-494 subnode selection checksum and EN/JA/Traditional Chinese original/host tests passed. No extra row, save import, active gameplay-task substitution, or film changes. |
| Global HUD allow mask · partial | `hide-hud=13CB38` (25 sites); `8A5600/8A57E8` combine per-feature bits and active scene/movie context, then clear one-shot request. | `ss_misc.rs` records a frame, `NaughtyDogVm::hud_layers` applies a boolean exclusion and much of the presentation separately. Current data-backed HUD, optional hints and in-frame hide do not establish all original mask producers, fade or composition. |
| Unbound message operations · missing, priority not established | `display-message-id=D1360`, `hide-message(-id)=D4894/D49C4`, `disable/enable-message=D492C/D4A80`, `unhide-message(-id)=D4B18/D4BB4`, `kill-message-id=D4318`. No direct call in installed `dc1` census or sampled PAK subset. | No matching `Ctx` dispatch arms; do not count `World::hide_message` called by `despawn-message` as support for distinct native commands. Nor treat unused-in-this-slice names as the explanation for actual campaign missing text. |
| Direct script movie native · missing behavior, low established campaign priority | `play-movie=13C64C` calls `D93B8` only while present state allows it. Zero resolved direct sites in the installed `dc1` and selected PAKs. | `ss_misc.rs` prints “not played from scripts.” The usual authored movie is a task manager record, **not** this dispatcher. Nothing here connects this stub to the prologue/ordinary movie outage. |
| Authored movie timing, input and task completion · P604 module-backed for owned M2V closure; live presentation unverified | `tasks.bin` subnode +40 → `7EDEF8→D93B8`, original movie registry `DB850`; task polls actual native active byte +28 in `7EEAB8` before thunks +68/+6C. M2V controls `D9D88@DA1F0→2F03B4` and `D9D60→D9838` distinguish expired audio handle, stop request and final cleanup. Separate pause page and actual subtitle frame index are unchanged. | `adapter/movie_task.rs::Orders` / `adapter.rs::{enter_task,change_task,start_movie,play}` pin movie to task incarnation and own terminal reason, not current foreground or inferred same name. P604 eliminates the legacy duration fallback in this path. Its ND-only request binds decoder publication/EOF, the exact retained XVAG voice's first source endpoint, and both resource retirements. Their independently observed transport states cannot individually complete the task. Missing/error/cancel does not synthesize success. Actual video open/decode/presentation and original A/V pacing are not signed off. |
| Scripted movie audio pre-roll · partial | `start-movie-audio=13C5E0` two direct sites: train `+17B98/+308FC` and `+19488/+36BEC`, both authored offset 3. | `ss_misc.rs` → real `Soundtrack::preroll` consumer at stage update; native audio completion, picture synchronization and render/audible parity not established by these references. |
| Loading HUD/blackout readiness · P610 bounded committed-matte draw | `set-e3-loading-screen=14AC78` shows kiosk stills, `25590/27C80` is boot-only. Original actual task preparation `7DF94C→C62E8`, blackout request `7DFE08→87C24`, completed-setting publication `15ECB0`, logical quad `6FB38→C6170→7301A0`, retire `7DFD2C`. Real rows `tasks+7038` and `+65D4/+6A48`. | `adapter/loading_hud.rs::Preparation` takes only same-generation accepted ordinary opaque masks without a covering draw. Stock 5 s/atlas gate and retire rule tested as CPU draw commands on ordinary train/Museum identities. Boot, kiosk, movie independent; full original postprocess-setting equivalence/visual playback still unverified. |
| Ordinary vs ignore-player level gate · measured mismatch, P601 | `140E50→575744→708D98→1384C8` requires current primary generation **and** current bound active first component; direct `1384C8→BF7B0→B6A30` omits them. `B6A30` requires state 7, display bit, then eligible group readiness when attached. 586 ordinary direct sites in 20 modules, 9 ignore-player sites in 4. Matched same-level pairs: `ss-ice-cave +1C9A4/+41404` vs `+1D414/+443A0` (temple), `ss-war-escape +15BC8/+27598` vs `+181B8/+2F8C0` (trainyard). | Both names previously called only `Stage::level_spawned`. P601 separates primary process component evidence from level residency/display in `ss.rs::Ctx::call` and live Stage birth/retirement. This does **not** reproduce all native object-group/async world readiness, fix any particular loading visual, or grant the frozen live AP/SSC entry. |
| Realtime cutscene scene-info / cast receipts · P602 module-backed; live consumer partial | Original `8BDDD8→8C17B0→158288` walks ordered installed rows with signed entry/exit sentinels and an end epsilon. `cs-war-cornered-12`: definition `+A48`, ordinary row `+2704`, lambda `+A9EC`, hide operand `D94B6C47`. `cs-teaser-cliffhanger`: definition `+BEC`, explicit (0,0) `+2F64`, lambda `+B13C`, first hide operand `1A4C5F4A`. `8BBA58→8B99D0` and outer `8B8BF4` deliver `F57BA7FF` separately to scene and current game recipients; `8BB2AC→8B9B58` copies a game weak pair to scene actor `+356/+360`; explicit `8BB954` sends game-only `271AF020`. | Replaced generic visibility shortcut in `ss_misc.rs` with exact-capability receivers; `cutscene.rs::Director` owns independent scene and actor generations, ordered row evaluation, bound hide and restore. `Runtime::{prepare,enter,advance,exit}_scene_info` calls real immediate authored lambdas, not task media. Captured 30 original row-ABI + 36 weak receiver/event comparisons. The actual playable media descriptors are M2V and no matching realtime cast producer is established in this install. Scene mesh/flag work, queued parallel components and realtime clip admission are **not** implemented or inferred from the module. |
| Interaction animation receipts · module-backed for named owners, remaining scope not flat | `wait-animate=2DB0C4` (1,229 direct sites), request replacement `162BA8→7BF5D8/7BF338`; well `ss-museum +1D2CC / +402DC` and tanker `ss-train-wreck +17968 / +30390` are distinct requests. P512–P516 and P519–P528 separately cover stop/retire, navigation receipt, speech and animation ownership. | `ss.rs::Ctx::call` → `Stage::animate`, request serial/lifetime, `installed_animation_wait_holds_the_dispatched_instance` covers another instance of same clip, completion and replacement. `installed_npc_move_wait_pins_actor_when_party_role_rebinds` covers a different receipt. These neither validate arbitrary interactions nor unfreeze P600. |
| Task completion vs eligibility · partial + scoped proof | `143358/140EFC/13F5E4` called by `script-funcs.bin`; `7E6108` retires own process and calls on-end before successor drain; `7E40B8/7E1B78` check every predecessor. | `task.rs::Graph::activation` / `ss.rs::finish_task` → real task records, tested by `installed_task_activity_matches_retail_predicates_and_cross_chapter_join`. `Graph::next` plus presentation still chooses a foreground candidate while other scoped side paths start independently; not full original manager equivalence. |

## Reproduction and next boundary

- Start with `crates/crysirror-naughty-dog/NATIVE_ABI.md` and `src/native_names.rs`. Call audit uses the original opcode table (`1594E0`): walk conservative PC successors from each relocated script-lambda code pointer, retain same constant/symbol on CFG joins, resolve static `Lookup` target into the native table at `Call` (`1c`); count deduplicated (module, lambda offset, instruction PC). Do not follow computed values as native names, guess from strings or count an argument symbol as a call. Original local payload SHA-256 prefixes: `ss-ice-cave.bin cecab0555223`, `ss-war-escape.bin f39f07a6886`, `tasks.bin ffaefb3e5c8b`, `scenes.bin 5af85440e024`.
- P601's original comparison uses the installed lambda level operands and PPU entries `140E50/1384C8`, original registered-level table and readiness, with controlled present/wrong-generation/empty component states and independently resident/missing/no-display/not-final levels. No original foreground package was launched and no group scheduling was substituted with a pretend stopwatch. The host fixture executes just the corresponding authored lambdas using the locally installed script modules and actual player marker declarations; no game executable or renderer is started.
- Realtime callback/actor event scheduling is now testable in P602. Treat the downstream visual consumer and original realtime actor registration as still missing evidence. Next independently trace the ordinary movie terminal-result ownership; do not connect a movie's M2V time or result to scene-info. Leave other unreferenced natives as inventory entries until an installed caller or required boundary is shown. Do not re-open Tenzin/AP or infer full game counts/parity.

P601 final comparison: 44 isolated original calls/control rows; old optimized host incorrectly posts `go` in the actual Ice Cave ordinary lambda before player registration. Final optimized host matches the two original SSC pairs and tests missing/ready/no-display, unbound/old actor, unbound/replaced entity, hide/control lock, destruction, and invalid/multiple arguments. 265 ordinary plus 77 selected installed module tests passed (including the new combined fixture). Feature-off example compile also passed. No player route/media acceptance was attempted.

## P602 source-to-evidence detail

- `scenes.bin` (digest above) has 284 typed scene-info records and 1,956 interval rows, including 19 explicit (0,0) rows. No explicit (−1,−1) row occurs in this payload; the original branch exists, tested as a separate clock contract. The marker pair is special; ordinary rows execute if `begin <= current < end − f32::from_bits(0x38d1b717)`, including ordinary intervals covering zero at entry and again on a first advancing sample from −1 to 0. A skipped window never fires retroactively. The record pointer, row pointer and current f32 bits go to an immediate evaluator; callbacks and table order are preserved. `8BFAE8` runs entry rows before cast hooks; `8BE088` does exit rows before the bound restore hooks. Clock units are the original controller's frame coordinate, not Stage wall/play time.
- `8BBA58`: under a manager the same raw name can deliver scene→game→game; if scene missing/stale/retired, game→game; without the manager, game once. Distinct instance/receiver generations and actor admission are checked; one lane can't stand in for the other. Missing native argument uses hash SID zero (original `8D22C0` with null input), not the caller's `self`. `8BB2AC` takes game name then scene name, clears the old binding when the game receiver is absent and the scene slot is still valid, and stores the weak pair, not the name. `8BBB78/8BBFF8` hide/restore that pair, not all authored hide targets and not its same-name replacement. If the name maps to a different weak slot while the original slot still resolves, only the original actor receives show; when the original slot itself has been recycled, no show is delivered. The host retains the slot and generation, not a name to look up again. `8BB954` is an explicit game-only show. The Actor +44 retirement event gate remains separate from weak generation equality.
- Original controls use `tools/replay_nd_scene_info.py ELF locally-extracted-scenes.bin rows|actors`. Fixtures carry only site/result metadata (`tests/data/bcas20097-scene-info-*.json`); no game content is checked in. `rows` maps the real installed DC and observes original `158288` call arguments; `actors` supplies a controlled same-name/different-name weak receiver registry and records original native publication after `81FFC`, with optional drawables absent. The hosted installed tests execute both real DC row programs and verify exact receipt order, scope teardown and absence of generic visibility. These are **not** observed retail live-scene spawns or pixel results.
- The two corresponding story tasks are original `movie-war-cornered` / `movie-intro-cliffhanger` movie descriptors, with separate installed M2V. `900C40` points realtime media at `build/main/cutscene8/%s/%s.pak`; the matching active runtime cast source for these exact scene-info samples was not found in this install. Original actor events continue through `8BCD08/8BCE00` and virtual 260/264 with deferred component dispatch, and optional game model layers have their own `65270/655D0` branches. No Stage live cast or render-layer consumer was invented. No movie dispatch or frozen AP/SSC changes.

## P603 source-to-evidence detail

- BCAS20097 task rows `movie-intro-cliffhanger +7168 → manager +1B0BC` and `movie-wrk-find-dagger +71B4 → manager +1B178` both carry the ordinary manager word 1. The latter has original on-end `+1B168`. `7EEAB8` observes movie +28; while true it will not take the completion slots. The independent +AC branch while active uses real holder/clock elapsed 300 tick gating and task +236, not a media duration. Ready false/true, present two tasks, optional kiosk and intentionally set alternate manager bit are separate fixture cases. Once a task finishes, `7E6108` writes only that record to 3 before its own end lambda; it rejects an already-finished record.
- Directory registration is `DB850` / extension and StringId table. `D93B8` with absent `e3-2009-trailer.m2v` and no registry entry returns 0 with movie inactive; both proper installed story names choose their original directory entries. Exercising the accepted-name branch with an unavailable lower path provider proves a different result: the original admission is 1 and movie +28 becomes active while file/pending-open slots are both null. An `AE287C` initialization failure reports 1 in `D9D88`, but original stop at stage 4 doesn't clear that active byte. Do not call either of these a successful original EOF or assume every failure self-recovers.
- At a later M2V state with decoded pictures available, original `D9D88@DA1F0→2F03B4` takes the termination-request branch when the exact PCM handle is no longer valid, not when it remains valid. No decoder rendering was run. Original explicit skip `D9D60→D9838` can retire immediately at opening stage 0, is not accepted at stages 1–4, and enters cleanup +104=1 at stage 5 while +28 is still true. Subsequent original pumps advance +104=2 (still active) then +104=3 (inactive). This is why one decoder's EOF, pressing a button, or log/timer elapsed cannot be treated as the original terminal receipt by themselves.
- Metadata-only evidence for the real bug risk: original `english.psarc` companion `intro-cliffhanger.xvag` has 3,913,840 samples at 48,000 Hz (81.538s); the actual M2V header/picture-marker duration heuristic in `movie_seconds` yields 2,087 / 30 (69.567s). `wrk-find-dagger` is 8,859,872 / 48,000 (184.581s) vs 5,401 / 30 (180.033s). Those are asset/legacy estimator values, not logged original elapsed gameplay. Neither asset is absent. Exact real audiovisual startup, cadence, and failure behavior remain separate from playback owner lifetime.
- The independent host change binds pending/early, skip and legacy terminal observations to the actual registered task and playback instance, rejects stale/cancelled/overlapping selection and prevents an old movie from being kept when a map carries across a different task. `NotFound` remains a distinct host admission result, not native EOF; other provider errors cannot silently declare successful task completion. The candidate does **not** replace the shared world decoder or assume its EOF means original completion; the live video/audio readiness and cleanup receipt remain an explicit next boundary. Original offline reproducer: `python3 tools/replay_nd_movie_terminal.py EBOOT.elf local-tasks.bin /installed/PS3_GAME/USRDIR/build/main/movie1`; 31 observations with output in the local P603 evidence. Supplying the actual archive fixture retains the no-gameplay/no-media scope.


## P604 source-to-evidence detail

- **Confirmed difference.** The local original P603 replay was repeated, producing the same 31 observations (SHA-256 `4900585d00dbd8517fccd89dd804afe6dd39dce56554f2ca0b2648dabae17446`). Original `7EEAB8` reads active movie +28. Late `D9D88@DA1F0→2F03B4` tests the actual companion playback weak handle; a successful late stop request still needs `D9838→D9D88` cleanup +104 through 1, 2 and 3 before the manager can complete. CrySirror was scanning MPEG picture start codes at admission and completing from estimated seconds, without either transport's termination or retirement. Original `intro-cliffhanger.xvag` and `wrk-find-dagger.xvag` metadata in `sound1/speech/english.psarc` are 6-channel, 48 kHz, with 3,913,840 and 8,859,872 source frames. These give asset spans about 11.97s and 4.55s longer than the host's previous nominal timers; not measured original live elapsed times.
- **Implemented.** `NaughtyDogVm::{start_movie,play,world_video_notice}` and `adapter/movie_task.rs::Orders` admit a particular TaskManagerPlayMovie graph subnode, unique video request, and exact companion instance. `Soundtrack::{companion,stop_companion}` binds the real exclusive client channel's preparation and retained `AudioPlaybackInfo.first_pass_complete` source observation; paused, inactive, read position or vanished voice are not EOF. Normal completion requires a published picture, actual decoder EOF, the companion endpoint and retirement of both the audio and descriptor/decoder/surface ownership before the one owning task receipt. A late explicit skip has its own reason and still needs teardown. Unavailable/admission-budget/decoder/audio errors do not finish a successful task, and out-of-band replacement never consumes an older same-name receipt. `Runtime::sync_videos` transports opt-in mailbox notices only; default subscribers, resource schema, video ordinal and captions are unchanged. This is a conservative host analogue, not a claim that the PS3 checks two EOF flags or that all opening/skip stages map exactly; early skip without a published picture stays unaccepted.
- **Verified in the local working tree.** Same-source release checks: 269 ordinary ND module tests, nine selected installed-data regressions (including both original movie subnodes, both XVAG headers, real caption sidecar frames, kiosk, previous SSC gates and scene-info), and six focused tests without the `runtime` feature plus the feature-off `script_run` compile. Runtime tests inject only an in-memory picture iterator: off/on both publish exactly picture ordinals 0 and 2, even though only opt-in receives first-picture/EOF/retirement. Default missing/decoder error remains an error, the observer error is single-shot and not EOF, and the existing RGBA upload and restore tests still pass. The pinned ND CPU test binary was `facaa6dad8ec9045023c6cf2ca63f709039875e83597e7c74f9072aed69db4da`; post-merge source byte comparison and targeted reruns matched. No real movie was opened for playback, no sound output or game/chapter route was run, and nothing was staged or pushed. The exact reported prologue display failure, audiovisual cadence, text issue, original open-failure recovery and unverified platforms remain outside this module proof.


## P605 source-to-evidence detail

- **Audited three separate failure classes.** Actual root/title, new and saved profile, New Game difficulty, and movie pause primary labels in `text1.psarc/{2,11,16}.common` were compared to `menu.bin` and retail Latin/Japanese/Traditional Chinese BMFont descriptors. All examined supported main keys exist and their characters have installed metrics, as do the ordinary tested aim/stealth tutorial strings. This does not prove that a layout or scheduling path submitted every label, or prove any path's original rendering. Original `9293B0` prioritizes an attached catalog before reading the active table; `92949C` returns the pool's first entry on missing ID, `UNKNOWN STRING!!!` in these actual catalogs. Host name/empty fallback differs, but none of these main labels is a positive case of that failure. No speculative fallback-language, glyph or HUD change was made. Fourteen raw keys elsewhere in the asset sit in multiplayer/cinema/treasure provider families and are not evidence of missing offline title text.
- **Proven actual missing pre-prologue menu text.** `menu.bin` SHA-256 `c6e57e15fd891cc19c68458490dd16a48d74c0e86624b4d04736279cf63b8c88`. As above, the Very Easy type-2 row in the actual difficulty menu carries a separate answer to selector 1. Its authored English label is “Aim assist and extra health”; installed Japanese and Traditional Chinese have their corresponding strings. Ordinary Normal yields no selector-1 label. The original ternary provider and measured placement were called separately under the ELF harness: 18 provider/selector samples, six raw/fallback samples and six positioning samples before graphics. `40082C` places the secondary run at the primary's right edge plus exactly 25 logical units; `400564` uses 0.70 size and vertical alignment. The current host preserves its primary geometry and enables the second text in the same layer. The original secondary background treatment and actual final pixels are separate; no image comparison.
- **Tests.** `tools/replay_nd_menu_text.py EBOOT.elf extracted-menu.bin directory-containing-2-11-16.common` uses supplied local original program/data only and matched post-merge JSON SHA-256 `1c2ebd7dc92bec4c39245fe9df7ae1f45fb53174961ab64ded21eac0bc89ac0b`. 269 release regular module tests and five selected installed-data checks passed; feature-off `script_run` also compiled. The positive installed test uses original labels and font metrics, asserts the primary glyphs do not change, the secondary uses their one row, and it is absent on Normal or empty provider. Post-merge targeted checks confirmed title rows, subtitle frames and P604 movie owners unchanged. Binary `1a656b64d68d83592f6184c54fd595a2cef313fa338fa0aa1e9bd81d8f0fedc2`; tested source was byte-matched to the local worktree. No render, audio/video, gameplay or new media. This does not prove that Eric's other missing UI text has the same cause or that the intro now plays in-game.


## P606 source-to-evidence detail

Original revision is installed BCAS20097 01.00. Retail menu.bin and each
locale are pinned by replay_nd_menu_text.py; message.bin fingerprint is
6ac7e9072304a8570696b4df0c6185b35275bc99dfbd8e08ef8f7464bb4abc90.
No game, foreground program, video/audio transport or draw was invoked.

**Actual omitted menu text.** Page +8/+0C is main-title pointer/ID;
+10/+14 is independent auxiliary text. Original page builder 435120
hands +0C/+14 to plain provider +4/+8; vtable D6F3F8 +0C -> 417F10
tests the first text via 41A9D8, obtains it via 3FE77C -> D6FF78 +10
(41B67C), and submits it to 427460. This is not a new menu control.
PAGE_NEWGAME +1E4 (flags 0x400) has only primary title 7ACAD242.
PAGE_PAUSE_MOVIE +2F4 (flags 0) has only primary 5CC2F09F.
Both were silently discarded by host menu.rs::pages using +10 only.
Installed EN “NEW GAME” / “PAUSED”, JA “新しいゲーム” / “ポーズ”,
Traditional Chinese “開始冒險” / “暫停”. Root main +4C instead has zero
primary and C313D6F2 in the other channel, its already-rendered copyright.
Current adapter adds only the known plain primary heading to its existing
title layer. This is not final-original title layout or framebuffer evidence.

**Lookup is a caller-owned policy.** Raw 9293B0 returns null for a miss;
92949C returns the **active catalog's pool base** when raw misses.
Installed 2/11/16.common begin with UNKNOWN STRING!!!, not another locale
and not an implementation literal. A white-space entry such as actual
MENU_BLANK BDB14168 is not a miss. Plain 41B67C and 41B618 do not
query zero; 41AF5C selects provider+44 only at selector 1 and does query
zero there. Normal type-2 rows, authored headings/copyright and the known
condition-29 lane use this policy. Movie pause's type-3 toggle and the
host-only file picker/dialog are not silently changed. Movie subtitles
171688 use raw 9293B0; text fallback on that path remains prohibited.

**Registered messages.** D0448@D07A8 checks authored def+4 first. An
authored zero or SID("none") F114B39D without live +24 override is no text
lane; a nonzero +24 override always replaces selection, and a missing
override uses pool first, not the author's default text. Two real modal
contracts: stealth message 3F633210 / E8C5E1A8 (+2A8) and cover 5E6C478B /
9E52A078 (+ED8). Real +1148 message C0FB07F5 has an authored zero, tested
only at original D0448 text-selection input, not claiming the host
implements that entire message profile. The explicit missing/sentinel
overrides are controlled negatives, not missing retail localization.
Host hud::RegisteredMessages resolves the key while preserving modal
lifetime, and NaughtyDogVm::hud_layers selects active common fallback
for that text lane. Other HUD renderer/transport/hint producers remain
unchanged. Uninitialized catalogs have no known native pool value in host.

**Census.** 79 pages / 355 widget records; only one type-2 provider 0x1D
(the already delivered Very Easy in PAGE_NEWGAME). That is not "no
other secondary texts": PAGE_PROFILE BUTTON_CONTINUE +2A4C is type 2,
flags 0, provider 15. Its secondary function 41FE48 starts from the
saved subnode via 8C6AF4, 7E5FE0 and +0C; it uses raw 9293B0 and
separate 41BC9C formatting, unlike the localized pool fallback. At
least the original task data contains Chapter 1 name F7CCB86C in
train-wreck-climb +7038 and Chapter 2 FA8F9EB5 in museum-tower +6A48.
The host's current checkpoint tracks Play/Continue but supplies no
secondary there. Do not assume a saved-name/format or enable from this
slice. PAGE_NEWPROFILE/PAGE_PROFILE's page provider 33 is likewise
not a plain heading: +10 -> 420780 consults graphic state and +1C ->
41C860 formats an independent Credits input note 2A6891C3 for selector
0 only. These are kept separate from P606. Other specialized online,
cinema and gallery providers not claimed.

Exact original control: python3 tools/replay_nd_ui_catalog.py EBOOT.elf
extracted-menu.bin extracted-message.bin directory-of-2-11-16.common.
84 original lookup/producer observations in total plus case-specific
assertions. Original blocks run before layout; local test output JSON
contains ID/result evidence only, SHA-256
ff9b910cb07a9c17ce4c473e2a252a2539250a1a560943d215144c61ff27425c.

**Verified:** 271 optimized regular ND module tests, 7 selected installed-data
checks, and a feature-off script_run compile. P605 secondary glyphs, existing
profile routes, movie-caption source/picture rules and P604 transport ownership
regressions all passed. Pinned offline test binary SHA-256 2c067b616eda1fe4b14e71bd72b70aaca84368224711cde2016744efa2289b52; source-matched
local integration only. No renderer, in-game playback, new media or Git writes.


## P607 source-to-evidence detail

**Actual authored row.** BCAS20097 menu.bin PAGE_PROFILE BUTTON_CONTINUE
at +2A4C is type 2, flags zero, provider 15. Provider vtable D6FA38 +10
(41FC38) chooses Play vs Continue. Its independent +1C slot 41FE48 returns
the inline subtitle requested by 40C5A8's selector 1. Existing 40082C
placement and the host primary-row identity are unchanged.

**Original saved authority.** 8C6AF4 calls 8C66E0/8C6188 on the currently
selected profile reader's typed attribute E498E69A; 8C6060 checks
length/version/CRC before admitting it. 7E6D70 resolves the full
subnode key against the current live registration hash. 7E4518
populates the full key from subnode+0x18 and sets owner+0x44; neither a
currently running task, a duplicate same-name subnode in another
chapter, nor another profile's prior result may substitute. Original
registered graph fallback is its initial film (7E4D58) for wrong/missing
ID, wrong version, invalid checksum or missing attribute. Host retains
existing typed checkpoint policy: a missing/unsupported profile does
not create a Continue row, nor does an unadmitted boot task; P607 does not
open a path to import PS3 save files, read another client, or change what
the Start/Continue action loads. Successful profile selection already
updates the hosted profile snapshot and menu checkpoint together; the
new provider consumes only that validated menu checkpoint.

**Original predecessor and language rule.** If +36 has 0x40, 7E5FE0
keeps the selected subnode. Otherwise 7E1238 → 7E07F0 walks incoming
chapter edges in authored order. 7E414C calls local 7E0478 from the saved
subnode in the current chapter or ordered %end in an earlier chapter.
7E3620 accepts a real row with bit 0x40; 64 visited entries are kept per
walk, and stock graph data can reach another node after that fills.
When nothing qualifies 41FE48 uses the original saved record, not its
chapter entry. It queries selected subnode+0x0C through raw 9293B0;
localized whitespace is not a miss. Only on miss 41FF40→41BC9C formats
the selected owner name and subnode name with actual %s-%s (AFA168),
in 128 bytes including NUL. No fallback to the pool or another language.

**What changed.** The host previously dropped the second lane for
provider 15. MenuCheckpoint now retains the typed (chapter, subnode)
saved identity and MenuSecondary::Saved passes it to task/profile_label.rs.
The graph resolver walks original edge order and uses the same fallback
rules; it declines malformed searches that would cycle beyond the
original remembered set. It adds no focus target; the scoped label is
drawn in the existing inline label path and neither subtitle timings nor
movie/level scheduling change. Disk import, an external file changing
while a picker is open, noncaptured profile selection and original final
pixels are outside this change.

**Original verification.** Run tools/replay_nd_continue_label.py EBOOT.elf
local-menu.bin local-tasks.bin local-common-directory. The harness
hash-pins originals, relocates the installed graph, populates the actual
full-ID hash and row owner field, and substitutes only DC symbol transport
and unavailable malformed-record diagnostic output. A synthetic
memory-backed pair table enters the actual profile scan, native CRC,
fallback and subsequent real graph functions; this is not an extracted
user save. Original vformat uses a scratch guest TLS area. 494 actual
original task comparisons produce FNV-1a 07dd9f91e00dfd18 over ordered
origin/resolved full IDs. 37 other original comparisons exercise EN/JA/
Traditional Chinese, previous chapter, repeated train task name, fresh
and replaced profile, old-version/wrong-CRC/stale-full-ID negatives,
real no-caption boot row and actual formatter. For example, the selected
museum-tower +6A48 resolves museum-start +65D4 and returns “Breaking and
Entering” / “盗賊の掟” / “破門而入”. If that exact localized key is
removed in the control, all three call real libc and return
museum-museum-start. Original graph and output are unchanged after a
bounded synthetic cycle test. The output SHA-256 is
e766cfb81243e36de566e4cf08686c4b1c9216984cce95ad525361552fc125da.

**Verified:** 273 optimized regular ND tests, seven selected installed-data checks,
and a feature-off build. Host independently produces the original exact 494-identity
checksum; selector, glyph geometry, regular profile, captions and movie ownership
regressions passed. Tested source SHA-matched local checkout; pinned CPU binary
SHA-256 be3e056187798833e983d16dacafa0d709f86282412df300b36a9a988b9ed2f3. No game, renderer, media or Git/Unity writes.

## P608 in-task loading phurba: separate preparation, blackout and quad

- **Real source and ownership.** BCAS20097 `boot1/coin.dds` is a DXT1 4096×128 strip of 32 authored 128×128 frames (`b211871fa791eed1…`), despite the filename. `25590/27C80` uses it during initial boot; `C6170` draws a separate task-preparation overlay from the same texture holder `E1C708`. Not the title, `TaskManagerPlayMovie`, a narrative dagger in `movie-wrk-find-dagger`, generic gameplay spinner, or kiosk `cont.*.dds`. Ordinary `6FB38` calls the latter quad after drawing the world.
- **Actual original task entry.** The preparation component dispatch table `D84878` selects `7DF94C` / `7DFD2C` and `7DFE08`. It arms `C62E8` once when `sub+0x28` is nonzero, or `manager+0x0C` is nonzero through `sub+0x40`, or `sub+0x24` has `0x800`. Its own byte `+0x10` governs disarm. Installed positive rows: `train-wreck-first/train-wreck-climb +7038`, `museum/museum-start +65D4`, `museum/museum-tower +6A48`; the two original M2V preparation records `+7168/+71B4` may independently qualify but this is not the movie's decoded presentation or end signal. `main-menu/menu +C9E0` can arm by bit alone; `autosave-warning +C948`, `train-wreck-weather +6FA0` and `load-tw-a-high +6FEC` do not arm. A raw row's predicate is not proof it was dispatched by every original task transition.
- **Independent blackout authority.** For the continue/manager-parameter cases (not `0x800` alone), actual `7DFE08@7DFE80→87C24→87A6C/8778C→15F824` requests opcode 152 with first color transmission targeting 0 or 0.001 in the two original setting variants. It resolves a live weak owner from task wrapper `+0x30/+0x38`; the receiver input is null on a stale generation and `15F824` short-circuits; admission is not simply a task name. `7DFD2C→87F94→875D8/873C8→15F934` requests opcode 150 on the same original settings channel, not a raw operation to clear a surface. `15E628` queues a per-destination, owner-bound setting record; `15EC7C→15EAA0→15EA34` feeds the settings job. `15ECB0` consumes published rows, checks both record incarnation and owning weak handle before applying to `EB00F0+0x560`. Its actual copy/skip behavior was probed with controlled completed rows; an empty batch, a stale slot and expired owner leave the previous 0.6 unchanged, valid completion publishes 0 and 0.049. This tests the PPU consumer without claiming observed SPU composition or a live blackout.
- **Actual pre-RSX quad.** `C62E8` reads signed `E60200+236` ticks at 300 Hz. An arm edge sets start to now+5 s/end to now+1,000,000 s, repeat arm does not restart. A release before start defers start to now+10,000 s (suppresses that normal fast load); after start it caps end at now+1 s, inclusive. `C6170` uses the currently published underlying transmission, computes `dark=1−T`, requires `dark≥0.95` and `min(age,1)×(dark−0.95)×20≥0.01` before emitting. The quad is `(1030,520,128,trunc(128×scale))` in logical output, atlas horizontal UV start `floor(fmod(age,1)×32)/32`, width `1/32`. Actual original quad interception shows no display at time 5.000 despite a fully black field, appears on a later eligible sample, clears immediately if the backdrop lightens and does not force a minimum wall-clock loading duration. Only native function inputs/output were run; no captured image.
- **Earliest host gap.** `adapter.rs::begin` clears `FADE_LAYER`/stage fade before `load_next` starts exposing packages. Its `step` drives `LoadingBackdrop` at `[-100,0]`, earlier than other ordinary 2D layers, with an independent kiosk still option. In the standard Naughty Dog path without a `WorldView` primitive, `crysirror-wgpu/src/lib.rs` composites all 2D **after** the 3D/PBR main pass: an accepted opaque black backdrop can mask the 3D world, but can itself be covered by later 2D. Its old cached status does not publish the original per-task setting or priority. The `Stage` scripted fade is advanced by `play` once pending load work returns, not by matching verified task-owned settings during preparation. `change_task` may preserve a live carried map while streaming; a nonempty queue therefore is neither owner admission nor real composited darkness. The exact independently reusable original logic is in the oracle; production repair still needs a foreground preparation binding and a real same-generation renderer-setting completion/retirement agreeing with the native priority and frame handoff. Do not create an unconditional black overlay, arm all package reads, fake an asset, delay loading, or substitute boot/film state; no runtime source changed in P608.
- **Reproduction.** `python3 tools/replay_nd_loading_phurba.py path/to/local/EBOOT.elf path/to/extracted/tasks.bin path/to/installed/build/main/boot1/coin.dds`. The executable, task DC and DDS are hash-pinned. 9 original task lifecycle controls, 11 timed/visibility quad controls plus toggles, 5 blackout and 3 retirement parameter captures, 5 publication-consumer controls. Original draw implementation and unrelated scene scheduling are intercepted, not executed. Output SHA-256 `530499226f8ae716f3d12da10725a9e57b9cbc6a19d4a27dff494bd04b732c89`. No game, replay, renderer, media, Unity or Git write; P600 stays frozen.

## P609 foreground preparation producer and receipt, no draw

Installed `7DF94C` eligibility is read directly from the selected
runtime task DC in `adapter/loading_hud.rs::Task::selected`. Receipt
identity is the selected graph locator and subnode record plus a fresh
session serial; even an identical restarted task cannot accept the
old receipt. It is issued only after `NaughtyDogVm::begin`'s existing
reset batch succeeds; debug inspection and raw viewer paths do not
arm it. `NaughtyDogVm::publish_prepared_world` retires the matching
record after its actual existing startup-world submission succeeds, in
both the final-load and no-level cases, prior to `enter_task`. No
asset queue, heartbeat or M2V event can complete it. The resident
task-transition branch clears any prior preparation without issuing
a new one; ordinary camera streaming does not enter this path.
The host's startup-world acknowledgement is not evidence that the
original PS3 asset/actor asynchronous reset criteria all match.

The native f32 window is driven via the host monotonic clock on a
300 Hz timebase; it is kept independent of the VM tick. The new
`loading_preparation` readback reports owner generation and retire
phase. Source audit established that the actual renderer's existing
opaque 2D backdrop covers the ordinary 3D pass but is drawn before
other regular 2D. It can remain cached across task generations, while
movies/other UI can composite above it, so neither it nor the transparent
reset of `FADE_LAYER` is exchanged for a `15ECB0` completed blackout
receipt. No new fade, quad, mode, frame delay, artificial wait,
layer-order change, media path, or public release binary.

Release tests: `native_loading_hud_publication_retirement_is_owned`
(failed submission, wrong task, same-record new generation, late and
early retirement, proof absent/scene lighter, retained load negative);
`installed_loading_hud_uses_native_task_rules_and_phurba_atlas` compares the
nine original DC records, atlas layout and eleven P608 native logical
quad inputs. Quad comparison is test-only until the actual
same-generation blackout source is supported. 274 ordinary + 7
installed tests including Continue/title, kiosk, movie ownership,
caption and registered message guard; feature-off optimized example
compile passes. Test executable SHA-256
`064cc62d0528680b98c4568e9a2d5f339c0a9018a951fa379873ec8f288f04a0`.
No game, video/audio, render, Unity or Git write; P600 stays frozen.

## P610 conservative in-task phurba output over an actually committed matte

The original remains the P608 authority: on the ordinary continue/manager
variant, `7DFE08@7DFE80→87C24→15F824` requests the same render setting
`EB00F0+0x560` with a valid task weak owner; `15ECB0` publishes only valid
completed rows. `6FB38→C6170` gates the original quad on that published
darkness and the independent `C62E8` window. A menu-only `0x800` row arms
the timer but has no matching 152 blackout request. Runner
`tools/replay_nd_loading_phurba.py` still produces the exact P608 trace.

CrySirror only connects a narrower proven *presentation equivalent*.
At `adapter.rs::submit_client_screen` accepted payloads are reflected in
`adapter/loading_hud.rs::Composition`. An existing ordinary `Black`
backdrop is eligible only when its **natural engine submission** succeeded
while the very same P609 reset ticket was current and authorized for the
original 152 branch. An existing old black layer is not copied forward
or re-emitted for a new ticket. An empty queue, a target/fade request, movie
during preparation, or an A/V callback does not witness that publication.
The ordinary renderer writes 3D/PBR before all 2D, so the retained simple
full canvas compositor rectangle at `[-100,0]` is a proven opaque
world mask; it is neither the result of the original settings job nor
a fabricated host setting, and we do not emulate fractional transmission,
time-varying post-processing or global scene-luminance from it.

For this narrow case `Composition::transmission` uses the same CPU
`LayerSystem` frame extraction and `compare_primitives` used by the actual
2D presentation, checks the projected full black primitive and excludes
anything later that can change the proven rectangle underneath it or cover
it. It also rejects untracked operations, transforms with unknown coverage,
movie surface, potentially intersecting UI or fade, kiosk image and unknown
paint/depth/snapshot cases. Glyph/text coverage is conservative. Function
`Preparation::presentation` samples the original 300 Hz timing and only
then issues the actual atlas image immediately above the matte (`[-100,1]`,
still under ordinary foreground layers). At 5.320 s in an isolated true
black sample it emits atlas frame 10, RGB 82 and logical rect
`(1030,520,128,128)`. A competing successful layer publication removes
an obsolete phurba in that same batch. A failed engine submission is no
published layer; the observer tracks accepted operations, and the existing
current backdrop enum now changes only after its batch succeeds.

Validation: actual installed `train-wreck-climb`, `museum-start` and
`museum-tower` task identities, installed DDS and original sampled UV/weight,
CPU retained engine compositions and before/after-order blockers (including
same priority bucket/different ID). Other fixtures cover fast release,
late release/brightening, missing publication, same-name fresh owner,
movie/menu/fade/kiosk and non-overlapping ordinary layers. Same-source
release test digest `5978caba1996ac88b77d054a00b33c23de9a231a0e63bbd7b2eea5a5fa895db8`. This establishes emitted CPU draw
commands, not actual user-visible pixels, elapsed PS3/Mac loading performance
or completed all original 152 settings and release modes. No game,
renderer output, A/V, Unity, Git, wait/cap change, or P600 restart.

Final regression count: 275 nonignored module tests, eight focused
installed-data tests (including boot-adjacent data, both kiosk checks,
ordinary in-task phurba, title/Continue, subtitles/movie transport and
registered message) and optimized feature-off example compilation pass.
The startup phurba's independent phase fixture is among the ordinary tests.

### P611: first-cliff Hint ownership, Reset and spawner retirement

The film is `tasks.bin` `train-wreck-first/movie-intro-cliffhanger`
(+7168, `TaskManagerPlayMovie`, the graph entry). Its completion has
separate edges to the weather task, the climb, and `load-tw-a-high`.
Chapter 1's first *controllable* visit is
`train-wreck-first/train-wreck-climb` (+7038, `world-train-wreck-first`);
the later same-named climb is `train-wreck/train-wreck-climb` (+3F3C,
`world-train-wreck`). Museum/Chapter 2 begins in `museum/museum-start`
(+65D4), not on this train. The original `ss-train-wreck` arm 0E80BD08
uses `levels-fully-spawned?` (`140E50`, which requires the primary player
component), then queries the first-visit climb/bench task states; the Move
cue has its own authored difficulty predicate and 0.5-second wait. A movie becoming
visible or finishing does not itself activate a hint.

| Installed `train-wreck-climb-fg-ingame10.pak` Hint | `ss-train-wreck.bin` cue | Presentation / source condition |
|---|---|---|
| Move `+188F0`, `9C9E88C7` | `+13A18` mode/difficulty arm sends TurnOn after its existing wait | `HINT_MOVE_PLAYER`, English `Use \|LA\| to move Drake`, symbol face 2 glyph 15; no on-region |
| Jump `+18BC0`, `12A0964E` | `+13A28` Reset, `+13A58` TurnOn; `+13A48` sees `rs-hint-jump-1` and a fresh Cross on pad 1 before TurnOff | `HINT_X_JUMP`, English `Press \|X\| to jump`, symbol face 2 glyph 5; no on-region |
| Climb `+18EF0`, `51FB7A5C` | `+13AC8` Reset, `+13AF8` TurnOn; `+13AE8` sees `rs-hint-climb-1` and a fresh Cross on pad 1 before TurnOff | `HINT_X_CLIMB`, English `Press \|X\| to climb up onto a ledge`, inline Cross (5); authored on-region `FDCAB4CE` and `off-leave-region=1` |

The SSC helpers are not held-button or animation tests:
`35DF9F5C` = `pad-button-pressed?` (`script-funcs.bin +1F4`,
code +5B4), which calls `1459E8:pad-get-info`, reads record word 0
and tests the supplied mask. Both callers use (pad 1, mask 4);
`137B28` maps that script bit to the Cross rising edge. For the
first-visit tutorial's grouped final TurnOff at +13B18/+13B28/+13B38
the three targets are Jump/Monkeybar/Climb, not Move.

Native `A556C` loads the exact region/timing/text fields; `A4A50→D45C4`
submits the installed `hint-tutorial` template (`message.bin +11B0`,
`B23CE027`), text SID, `*hud-hint*` lane and concrete weak owner/serial
(+30/+38 on the Hint, +20/+24 on the manager row). The three installed
examples all have zero initial arming delay: `A4E9C→A47F0→A4CDC` on
TurnOn. `A5C80` TurnOff sets +201; component update enters Off
(`+74→A4C20`). It is not the Reset operation. None of these cues selects
the standalone picture at `D0448→CFB64→F30177D8`; the existing inline
formatter (`73DD3C`, `20CE8`, `symbol3.fnt`) is separate and stays
unchanged. The installed English table offsets are +59F2/+64FE/+64BC
for Move/Jump/Climb; the actual symbol metrics contain both IDs 15 and 5. Museum's `hint-x-climb-1` is a different owner with independent
on-region, off-region, off-task and authored TurnOff; not used to generalize
the first climb's activation or duration.

**Verified host gap:** `adapter.rs::Stage::native_event` dropped only the
Hint timer and observation acknowledgment on Reset, leaving the actual row
and explicit arming live. `Stage::clear_spawners` did not clear owned Hint
rows or activation on a cold world replacement. `reset_native_hint` now
retracts only rows owned by that loaded source before restarting its local
state, matching `A5C80→D2718→A4990`; an SSC message or Move already using
the same lane survives. World spawner teardown independently retires only
native Hint rows and their local state, matching the bounded ownership
effect of `A512C→D2718`. No new timer, priority, glyph, or loading logic.

`tools/replay_nd_hint_reset.py` hashes caller-owned BCAS20097 inputs and
checks live versus stale native bindings, Jump/Climb Reset and retirement
versus a simultaneously installed Move row, and original Activate/Off
dispatch. External optional process callback and literal VM cleanup are
isolated at the probe boundary. The host test executes only the four original
Reset/TurnOn lambdas in the SSC module, asserts actual cue text and picture
properties, verifies same-lane negative controls and Jump re-arming, and
uses the real pad helper with absent, held, rising Cross and wrong-button
controls. A second test verifies cold-retirement lifetime. It does not start a task,
control the player, or produce pixels. The host deferred native-event queue
still addresses bare SIDs; the stale-generation control is an original-PPC
result, not a claim that arbitrary stale queued host events are generation
safe. Full native region/TurnOff timing, registered-message cooldown/profile
semantics and Eric's exact observed screen remain unverified. No new game,
rendering, film/audio, media, or AP/SSC live work.

The unchanged baseline failed on Jump still owning the row and on retaining
a row after world teardown. The same fixtures pass with the narrow source
changes. All 276 regular module tests and 11 installed regressions passed
(including registered tutorial/observe, Continue/title, movie/caption and
phurba/kiosk); the feature-off example builds with the same patched source.
Optimized module executable SHA-256
`c08928305c586b5b90c5d7093601395d0b5b4fe69f61ecbf6832ab861816faa3`,
native probe JSON SHA-256
`61924e816eedc0806ed6f4b1e5beb86dbbb7dcf5ed060907b210186eb9046258`.

### P612: native regional Hint Initial/On/Off ownership

Two genuine BCAS20097 controls with identical `HINT_X_CLIMB` text but
different trigger ownership:

| Hint object | Main region | Disabled region | Independent original TurnOff |
|---|---|---|---|
| Chapter 1 `train-wreck-first/train-wreck-climb`, foreground PAK `+18EF0` | `FDCAB4CE` `rs-hint-climb-1` in REGION_TREE `+109B0`, carried by `train-wreck-car-b-1` | none | `ss-train-wreck +13AE8`: current region AND pad 1 Cross rising (P611) |
| Chapter 2 `museum/museum-start`, sewer start PAK `+2F7F0` | `70BA1F93` `rs-hint-x-climb-1`, `+3E840` | `7DF9394A` `rs-hint-x-climb-2`, `+406D0` | `ss-museum +1B9AC` in pipe-room branch or `+1B9CC` via the installed state event |

The original `A556C` writes **only** `50006B06 on-region` to +68 and
`83F155D3 off-region` to +6C; `A4EF8` calls `F7D94` for the former
in Initial and `A43C4` calls it for the latter before the admission
decision. Native cached membership `116898` matches the invoking
player's exact region SID, not the text or another sound/callback/scenery
field. A wrong region in each asset (train Jump 75BE4516, Museum Flynn
well climb B901FFC2) does not satisfy the Climb owner.

Four retail behaviors were checked in isolated original code with the
actual loaded properties and the supplied region-membership cache:

* Initial valid +68 schedules On `A4CDC→709014`; common off checks can
  pre-empt that. The genuine Museum volumes overlap. In the overlap,
  +6C wins even when +68 is simultaneously true, both from Initial and On.
* Both rows set `off-leave-region`. Leaving +68 from On uses
  `A6368→D2718→A4990`: only the owner's row is withdrawn and the same region
  can trigger again, **unlike Off**.
* `A5C80` `E31EE130` requests Off via +201. The row stays owned until
  the actual Off entry `A4C20→709014`, whose component entry
  `D63098+4→A512C→D2718` releases only that row. The parked update
  `A5394` has no +68 activation, even if the player exits and reenters.
* A genuine TurnOn to the parked state is received by `A5338→A47F0`
  and may schedule On independent of +68. It does not restart On
  itself (`A520C`). Cold/reinitialized independent owners start Initial.

**Host gap:** old `adapter.rs::Stage::step_hints` chose the first
region-looking *value* in a property list. Its regional branch ignored
TurnOff after the immediate owner drop and could show again on reentry.
Now `native_hint_region` uses only the two typed slots. For the verified
ordinary zero-on-delay, off-leave text profile, `Stage::native_event`
stores an Off request, and `step_hints` consumes it/cancels the owned
row, honors the separate off geometry, and distinguishes returning to
Initial from parked Off. Only explicit TurnOn or Reset reopens a
parked owner; P611 cold retirement already clears its lifetime. No
new timeout, icon, HUD style or localization. Nonmatching timing
profiles, nontext Observe, generic script HUD, title/movie and loading
phurba are not replaced by this state machine.

`tools/replay_nd_regional_hint.py` isolates the original transitions
against two hash-checked PAKs and `message.bin`; optional task/voice/input
services are excluded. It does not run region-cache production or a scene.
Host offline fixtures parse the actual REGION_TREE shapes and use the
authored train parent's transform, actual Museum on-only and overlapping
points, wrong actual regions (including a controlled non-region string
decoy), original TurnOff SSC lambdas, explicit rearm, and same-lane
same-text other-owner and cold replacement negatives. This does not
establish all original `A6368` idle/observe timers, a port of Museum's
separate authored off-task field, same-tick conflicting messages, or
generation-safe raw queued SSC delivery. No game, pixels, A/V, AP/SSC
reopening, Unity or Git write.

Baseline module tests were red on activation by non-region metadata and
withdrawal at TurnOff dispatch instead of at Off entry. Both tests now
pass on both installed Hint objects. Same-source optimized regression:
276 regular module tests, 13 targeted installed-data tests including
P611 and existing title/Continue/movie/phurba controls, feature-off
example compiles. Test SHA-256
`d2111d6028ee3b89657b881c00fc412744861fb46bc00ca7ca726ef3792ef276`.
Native JSON SHA-256
`4ae4b9e9a9fddc979acebaab7696af1fe4b215bcd9ba27096582e4ba73b45c76`.

### P613: Hint off-task uses the currently registered completed subnode

The BCAS20097 Museum `hint-x-climb-1` (`museum-sewer-start-ingame10.pak
+2F7F0`) has **two** string properties:
`F92828AE off-task="museum"` and `255E4380 off-sub-task="museum-start"`.
They are neither a region nor the current task display name. In
`A556C`, the *off* pair feeds `AC6614` with the original literal
`"%s-%s"` at `AFA168`, then `8D22C0` writes its CRC to Hint +64.
The displayed text `HINT_X_CLIMB` is unchanged. The resulting full key
`24F8FCF0` is the exact `tasks.bin +65D4+18`; the later sewer pipe
record has `80A08097`, not the same key. The two installed train visits
both call their subtask `train-wreck-climb` (`94921AB1`) but the full
keys `8724DEB9` (chapter 1, +7038) and `B071DEF9` (chapter 15, +3F3C)
are distinct. The original named registry only has a single value per
full key: replacement `7E2D0C` replaces that pointer.

`A43C4→7E6D70→7E2C0C` reads the currently registered pointer.
`7E0C28` compares the first word of the runtime record reached via
subnode +1C to **3**. This is not the active/eligible predicate
`7E4020/7E6DE8`, not the chapter's completion bit, not "the cursor
left this task", and not whether a later branch sent TurnOff.
`7E6108` commits 3 before end callbacks, including when its `complete`
argument is false; the Hint tests the published word. Missing,
unqualified, and other full keys cannot disable this Hint. No condition
is synthesized from known chapter order or the task's name.

With the real native common checker used in both Initial `A4EF8`
and On `A6368`, software PPC probes of the installed rows found word
states 0/1/2/4 do not disable and state 3 requests Off, even when the
named on-region holds and the separate off-region does not. Original
Off entry `A512C→D2718` takes only the owned row. A replaced full-key
entry with state 2 does not read the previous state 3. Off remains
parked on region re-entry. An **explicit** TurnOn to the Off component
(`A5338`) can still request an On row before the next ordinary
`A43C4` update; the original On entry reaches the original publisher
`D45C4` and the following On check still requests Off. It does not clear
or change the committed task. This is a transient explicit state request,
not an ordinary geometry bypass or a new timeout.

Only the P612-proven, directly arming regional text Hint profile consumes
this in CrySirror. `task.rs::Graph::named_subnode_complete` reuses the
authored full-key registry selection and reads the current runtime word;
`Stage::step_hints` borrows the live SSC runtime at the existing update
slot rather than storing a stale record, caching a bool, adding a timer,
or reordering runtime publication. The original script TurnOff and
separate off-region processing remain independent. An explicit native
On request goes before the ordinary completion check; normal
on-region activity alone does not. Ambiguous, missing, malformed or
uncurrent providers do not create an Off result. P611 retirement and
P612 stable owners/negative regions are retained. Other Hint profiles,
the separate on-task condition and broader original idle/observe
timings were not generalized.

`tools/replay_nd_hint_off_task.py` uses owner-provided hash-checked PAK,
`tasks.bin`, `message.bin` and EBOOT. It reads the native format literal,
supplies that formatting result without booting the retail formatter,
executes the original CRC/registry/phase logic and controls the task word
and cached region membership. Host red/green tests use original data and
ordinary module-level `Runtime::select_task`/`finish_task` commits,
including the Museum's installed cue, a coexisting completed same-chapter
sibling, the actual two same-named train records as explicit comparison,
same-key runtime replacement, no/unknown qualification, and explicit On.
No full task simulation, rendering, gameplay, audio/movie generation,
Unity/Git writes, or AP/SSC restart.

Both new tests fail on unchanged P612 at the committed qualified record
(older host leaves the Hint published). Both pass on the exact source
installed locally. Same-source optimized regression: 276 regular and
18 installed module tests, including task graph, title/Continue,
subtitle/movie, loading and P611–612 checks; feature-off example builds.
Test SHA-256
`dad77138d272902dba6e29b874eb4845aa9ba39af9c53760be82cc02d183c632`.
Native JSON SHA-256
`9089ebc759dd7ee32d68b71739c22e0de06cb3c4ec13d0ee583a8daae4cfb064`.

### P614: Scripted Fail targets the current checkpoint without completing it

For BCAS20097 the Museum cart no-response path in `ss-museum.bin`
(+1E3BC..+1E46C) blocks a control mask, waits via its own script,
and calls `task-failed!()`. The separate `ss-train-wreck.bin`
+14CC8 lambda also calls Fail with no arguments. A conservative
read of direct resolved calls in the installed `dc1.psarc`
`ss-*.bin` files found 18 sites, all zero-argument. The latter
lambda is used with an authored train bench checkpoint in the
offline control; it is not a claim to have executed its whole game
state machine. `13F388→825F0` sends `17EE2AC8` to the live
TaskManager weak pair, not to the player. The original two-argument
native resolves a named chapter/subnode manager separately
(`7E4C50`); no installed direct call of that form was observed
in the scan. It is not emulated as a current-task retry.

The death-side control is the actual `ss-train-wreck` +15278
`kill-player()` call gated after `train-wreck-battle-end`. Original
`673B28→5792D8` checks the primary actor's live weak handle and sends
`C8887624` to the player. The isolated conditional `1BD7C0` slice
also published `17EE2AC8`, but that is a separate actor-family callback,
not ordinary Drake. P615 proves Drake instead reports `8BF1E45D` on
accepting his Death state; the manager conditionally calls the same
Fail handler. The original `825F0`
weak receiver rejects missing or wrong generations; the TaskManager
dispatch `7E8970→7E9530→709014` admits the Fail descriptor once
and rejects a second equal-priority request. These are isolated original
function runs, not the entire actor damage, presentation or game loop.

`7E78EC→7EB578→7E17B8` can select the same checkpoint when
the actual +28 continue record exists, its +68 masked by 0x6 is nonzero, and
task +24 masked by 0x1 is clear. The installed Museum cart (+67E8,
task flags 108h, continue flags 42h), first train climb (+7038,
A8h/4Ah), both distinct train bench records (+6F54/+3E58,
8h/4Ah), and later battle-end (+3C44, 14h/800042h) accept this
selection. `7E53C8→7E5058` sends reset reason 0; the original
`7E27A8` reason-0 part sets these nonpersistent running records
from 2 to 0. It then calls weak-handle retirement; the isolated record
probe suppresses that teardown and does not claim its world effects. The genuine +3B60
persistent (+24 1000h, manager none) record has no self-checkpoint; it preserves
nonzero 2 under reason 0. Its zero predecessor-dispatch outcome was
tested with an empty graph control, not its authored predecessor
chain. `7E4E28` walks the wider graph before restoration; these
tests do not port/establish that entire restoration.

CrySirror's old `ss_misc.rs::task-failed!` emitted generic
`task_change`. On actual Museum bytecode that was a reproducible
module-test failure. `Adapter::change_task` can carry a resident
player/world and invokes `finish_task(..., false)` even on a reload,
then generic story-task admission requests an autosave. P369's old
CPU trace happened to choose a cold path because its streamed sets
differed; it is not evidence that the same-resident branch worked.
The fix uses a one-shot current TaskManager generation/record in
`ss.rs::Runtime::consume_task_retry`, guarded by
`task.rs::Graph::current_retry_record`. Only the ordinary nonpersistent
manager with a real player continuation is presently supported. At
`adapter.rs::restart_requested_task` the confirmed retry bypasses
ordinary completion (+3C), region/actor reuse, and synthetic progression
autosave and instead calls the existing cold `begin` route. The
host test captures the resulting record as not completed; it does not
write files. Earlier-checkpoint search, special fail states, original
manager presentation, sequence and timing of disk saves, ordinary
combat deaths' fixed two-second host timer, and whole-world/parallel
task restoration remain outside this patch. The original movie/HUD
paths, actual profile storage implementation, and frozen AP/SSC
entry are unchanged. Independently, the original explicit save native
`13C84C→7E0CE0` requires both an enabled gate and a nonnegative
selected index at save-state +180 before issuing operations 1 and 3
to `8C9EDC`. That is not evidence that a reason-0 retry or every
task start writes a checkpoint. Its gate initialization, writer and
asynchronous storage completion are separate from this fix.

`tools/replay_nd_retry_receipt.py EBOOT.elf tasks.bin ss-museum.bin
ss-train-wreck.bin` isolates pre-send, receiver/duplicate, reason and
record-controls using installed assets (checked by SHA-256). Graphics,
actor-step effects, and the actual Fail update are not executed. Control
results are complemented by hosted offline tests: both actual Fail
lambdas, a distinct Player Kill, duplicate, replaced same-name/same-index
owner, another chapter's same leaf, state already complete and real
persistent rejection. No gameplay, display, sound, movie, new media,
Unity, or Git writes.

Baseline adoption was red on the actual Museum call
(`task_change=Some((12,16))`). Optimized fixed module: 276 ordinary,
20 targeted installed tests (two P614, 18 retained including graph,
hint, profile, media metadata and loading-UI), and feature-off example
check pass. Test SHA-256
`248a8152247b776621db04a45c48323d4440cfb2caea03b95fddfc58034d44f8`.
Native JSON SHA-256
`1575578c2f92fc996679b05b06511e1a606a7e21ca2bbed053073cfed1ec83e1`.

### P615: Primary Player death has its own receiver and report

The BCAS20097 Drake vtable is `D72488`. In the actual installed
`ss-train-wreck +15278` and `ss-village-war +1BF90` lambdas,
`kill-player()` invokes `673B28→5792D8` and posts `C8887624` to a
weak primary actor with a live +38 incarnation. Merely having coordinates
does not suffice. Drake's +1C handler `5B4538 @5B5E64` first
rejects an already active native `Death` state (`4F875693`): an original
ordinary-state control reaches the branch, while the exact already-Death
control bypasses it. This request first marks health/effects and calls
Drake's actual +1C0 (`5822D4`); its knock-down alternate is separate
(`Actor+19F8→6266D4`). The sibling `1BD7C0` function tested in P614
is a different actor-family callback, not the normal Drake producer.
Drake's +1BC (`653548`) actually queues NetFight.

The **ordinary accepted** `5822D4→709014` Death transition posts
`8BF1E45D` to the TaskManager previously paired by
`7EB9D8→FF9959E6→57598C` in Player +1A4C/+1A50, before the new
phase's entry. Not-accepted duplicate/pending Death does not report
again, and `825F0` resolves that exact live weak generation. The
original `D84CE8+1C→7EDB38→7E9708` receiver accepts this death
report for this manager when its phase is **Active** (`C82FA912`) or
absent, and installed manager record +8 has bit 0. It calls the shared
Fail receiver +68 (`7E9530`), not the ordinary task completion path.
The two original task records `tasks.bin +67E8` (Museum cart)
and `+3C44` (later train battle-end) have this flag set. Actual
original function slices with these records test Active/absent allow,
Ready/Fail refuse, a flag-cleared control refuses, stale/missing receiver
refuses, and the direct scripted `17EE2AC8` control bypasses this
death-specific gate. No assumption that every task or special Player
state has those flags is made.

Original Fail retry timing is not a Player damage timer. `7E78EC`
constructs the phase and `7EB578→70A0E4` compares the original
phase's elapsed ticks, not the hit, Kill message, or actor allocation
time. Its terminal input is `int(300*max(v35+2,v36+1))` for the
native manager getter outputs. The default `7EBF9C` control has 2/2:
1199 ticks reject, 1200 accept from each of two phase-entry timestamps.
An independent active-Player predicate/three-flag control runs the
same original parameter producer with the extended 4.25-second v36
value: 1574 reject / 1575 accept. This is not evidence that either
timing is universally selected, nor that the host has the retail
Player +6961/+6962/+6963 values, Fail publication timestamp, or presentation.
The terminal route in that original phase is P614's reason 0, not a
normal task completion or synthetic autosave.

The independently reproducible host bug: the old
`ss_player.rs::kill-player` admitted as soon as a Stage locator existed,
then pushed a generic `PlayerRequest`. The actual train lambda was
red even when no primary process/birth existed. It now calls
`World::request_primary_kill` in the real Stage, where
`PrimaryDeathInbox` is published at Player creation, takes one pending
signal for that incarnation, and is retired on actual reset/replacement.
A stale command cannot change a newly created Player or turn its
presence/absence into TaskManager Fail. The already existing host
combat/presentation clock in `Adapter::step_combat` now retains the
Player lifetime **and** the selected `Runtime::task_incarnation` at
death start and drops an obsolete clock rather than applying it to a
new task manager. Cold re-entry and primary retirement also discard
that old presentation/request. Room/region co-residency or a repeated
short checkpoint name cannot make those identities equal. The normal
host elapsed-time behavior for a valid current life is intentionally not
represented as retail. The actual production Player-Death-to-Fail
bridge, eligibility/phase and accepted native phase-clock result,
fallback checkpoint selection, and avoidance of ordinary progression
autosave on that legacy timer path still require a subsequent verified
change. P614's script-Fail route remains a separate, tested reason-0
reset.

`tools/replay_nd_player_death_receipt.py EBOOT.elf tasks.bin` uses the
owner's hash-checked executable and original task rows. It uses the
actual Drake and TaskManager vtable slots, a controlled weak-pair
binding/occupancy, installs the native Death/Fail descriptor's IDs
without the symbol initialization side effects, tests original
receiver/clock functions, and deliberately does not execute the
world, death animation, Fail rendering update, or disk saves. Stage
tests use installed Script and TaskManager data without entering a
level. No game, media, rendering, Unity/Git writes, or AP/SSC reopening.

Unmodified-source RED: the installed train Kill callback treated a
locator as a live Player. Optimized fixed evidence: 276 ordinary,
23 installed (two P615, 21 retained including P614 and primary reset),
and feature-off example check pass. Test SHA-256
`1edcb6e61130d30b80e446eb956f182acb5f5f49fb9028718fccaf3346b387c2`.
Native JSON SHA-256
`e29187467c2886a89af30abc8cbe5d575649f4c582f60763119ed49678aeeaf5`.

### P616: Live ordinary Player-manager binding and death admission

Original BCAS20097 `TaskManager` constructor `7EB9D8` stores the
independent clock pointer `E60238` at process +80 and its selected
task at +88. For original Museum cart `tasks.bin +67E8` and later
train battle-end `+3C44`, the actual continuation flags (+28→+68)
are `0x42` and `0x800042`. This constructor sends `FF9959E6` via
`825F0` to the current primary Player weak pair `F40424`, not
to a spawn coordinate. The sender's real payload is the manager
with argument type 10. An invalid weak generation is rejected when
`825F0` resolves it; removing both continuation capability bits
suppresses the sender. The original later avatar path in
`7EBC30` checks the current continue-avatar and manager +224 before
virtual +A0 `7EA628`; the latter actually sends the same binding via
`820D0` and sets +224. These are distinct publication timings of
the same binding. Actual Drake handler `5B4538→57598C` replaces
Player +1A4C/+1A50 with the manager's live weak pair, including when
the pointer is unchanged but the generation has changed. These
samples use the original rows and function slices; the probe
controls the weak indices and excludes unrelated residency and
scheduler setup.

`D84988+4→7E8D28→7EBF9C` is the **actual Fail phase enter**.
Before invoking it, original `7097CC` puts the owner's clock (E60238)
+12 value into the new phase slot +20. The native commit tail
was run to the actual vtable callback: stamps 53/675/337 were
observed before entry, despite a separate clock set 9000 ticks
ahead and a preexisting +20 at 31. `70A0E4` rejected elapsed
1199/1274/1574 and accepted 1200/1275/1575 respectively. The
actual threshold calculation and update branch
`7EB808→7EB838→7EB84C/7EB91C` were also run across the
same boundaries, stopping before visual and reset callbacks. These
are controlled independent flag combinations, not universal death
intervals. In the single-player down control, +6961=0 has a 1200-tick
terminal independently of +6962/+6963; +6961 and +6963 both set
select 1275 or 1575 according to +6962. Original fresh Player
`57C400` clears +6961; accepted lethal vitality
`5B4538@5B83D0` sets it; the `C8887624` branch does not set it.
Native `585294` computes +6962 from the live Player's NPC nearby
ally relation or Death effect controller and +6963 from the live
engagement census `32E6C0`, not total NPC assets. Fixing one case
does not prove those host inputs for every ordinary death.
`93448@935C0→46A98` advances Clock1 with its own pause, scale,
cap and fractional ticks; an isolated expiry check is not proof of
host frame-clock publication. The genuine terminal reset remains
the reason-0 Fail path, not the +3C progression callback.

Before this change, hosting had the P615 player/task owner but
no bound `FF9959E6` equivalent or current receiver admission on
the ordinary death event. `task.rs::Graph::primary_death_manager`
now finds the exact ordinary manager record with a player
continuation and active task status; the manager record's +8 bit 0
gates the **later event**, not binding. `ss.rs::Runtime::player_death_manager`
and `allows_player_death` revalidate the selected task generation,
record and pending separate script Fail (the data pointer names the
authored manager record; the live host identity is that record
plus the task incarnation, not a forged PS3 object address). `adapter.rs::Adapter::enter_task`
publishes to the actual Stage `PrimaryDeathInbox::publish_manager`
on cold Player entry or same-Player task handoff, before the new task
script. `Adapter::step_combat` issues the current ordinary receipt only
at its hosted ordinary non-fall/non-blast death transition, not at
raw Kill input. The Stage accepts one report for the same pair;
owner retirement, a new checkpoint incarnation, or a failed admission
cannot authorize that old ordinary retry. Existing unverified profiles
remain distinct, not positive proof of native delivery.

This is the Stage binding/admission change only. On a currently
admitted life, the old two-second hosted presentation/recovery
policy is still legacy and can follow its ordinary progress/save
path; it is **not** now an implementation of native ordinary cold
retry. The receipt does not itself queue task progress, consume the
independent script Fail request, or initiate a save. P614's cold
script-Fail branch remains separate and has no progress autosave.
Keep failure presentation and original ordinary terminal bridge
unclaimed until the actual hosted Phase/Clock1 and eligible flag
sources are proved. No extrapolation to ragdoll/fall/knockdown,
alternate manager kinds, or fallback checkpoint selection.

`tools/replay_nd_checkpoint_death_binding.py EBOOT.elf tasks.bin`
refuses other original executable/data hashes. It exercises the
actual weak sends, binding handler, vtable Fail entry and terminal
reader in isolated PPU slices, with the external late dispatcher,
visual registration and controlled down predicate explicitly
isolated. Hosted tests
`installed_task_death_manager_binds_the_live_primary_and_once_only_death_receipt`
and
`installed_task_death_manager_keeps_binding_admission_and_script_fail_distinct`
cover the two installed original checkpoints, current/missing Player,
ordinary report once, warm same-name manager replacement, retirement
and new Player, absent continuation capability, independent +8
gate, while a real script Fail is queued and after reset. No game,
levels, rendering, media, Unity/Git writes, or reopening P600.

Optimized module: 276 ordinary, 25 installed (two P616 plus 23 retained),
and the feature-off `script_run` check pass. Test SHA-256
`e5eedd989a8ebcab13ca5180d3d7113ddf16b022b4490a64575eb389bc99d4f9`.
Original result SHA-256
`072ec5fc3bdc0d3b4982ac01a3394e2658b45ac097c8a5416026291c7414369f`.

### P617: Ordinary Fail can request a reason-0 self checkpoint without progression

This audit follows **the original ordinary Death Fail phase**, not a
script injector. After the native gate measured in P616, the terminal
`7EB848→7EB93C` reads its own manager +88, runs `7E17B8`
(actual case: +28→+68 has a bit in 6 and task +24 bit 0 is clear),
then enters `7E53C8→7E5058` with reason 0 and a zero selector.
Both raw installed Museum cart `tasks.bin +67E8` and later train
battle-end `+3C44` were passed through that original terminal block.
They independently returned their own task pointer, then actual
`7E27A8` restored the running record from 2 to 0. That branch does
not enter the `67BA38` progress-bookkeeping call (a reason-1
control on both rows does); it is not
the ordinary-completion/start route. Neither of these original rows
has a +30 state-script or +38 start lambda. Clearing the authored
continue capability made the same terminal block refuse self; the
empty fallback graph is a negative control, not evidence of which
predecessor an unsupported installed task would choose. Reset can
still pass through native teardown; the isolated test bypasses
profiling and unrelated weak-handle disposal. Disk-save completion,
subsequent genuinely scripted saves and alternate task kinds are
not included.

The original clock is not elapsed since damage or animation time.
`92AB8@92BD8→468DC→46800` initializes the independent manager
clock `E60238`; actual `21FAC→93448@935C0→46A98` advances it
with the master cap, independently set clock multiplier/cap and a
single-precision 300 Hz remainder. The isolated original bootstrap
constructor had a 10 Hz limit divisor (the 100 ms maximum
allowed frame delta, not an FPS measurement) and rate 1 (the external effect
registration was not executed). With supplied original-frame
input 16 ms, the actual counter increments 4 then 5; native
`464B0`/ `464C0` hold it at 9 with two or one pause references,
preserve remainder, then the next 16 ms advances by 5. A 0.5
clock multiplier yields two ticks in the same sequence, and
a separate master-plus-clock cap sample yields 15. After these
frames, actual `7EB9D8` binds a new manager from each checkpoint
to the **same** clock, without resetting tick 31 or its remainder.
The continue-Player publication is separately tested in P616;
these rebind controls isolate the clock selection. The original
profile restore `8C84A8` can restore clock block 313 (indexed
56-byte rows, including running count and fractional remainder)
or take a separate clock initialization path. This is not the
same as a manager transition resetting a clock.

No new hosted stopwatch is introduced: `Adapter::play` and
`Stage::advance_play_time` use a single scaled host interval and
the VM clock policy, not the reproduced profile restore plus
Clock1 independent publication, pause sources and phase order.
Also `57C400` / accepted lethal vitality
`5B4538@5B83D0` produce +6961, while native Death entry
`585294` produces +6962/+6963 from `32E6C0` and the actual
Death-effect controller. In `32E6C0`, live hostile faction,
skill arbitration, and a real Player-faction target/fallback
state produce the engagement count; a nearby ally relation is
a separate +9 output. Our ordinary host combat path does not
authoritatively publish all those phase inputs. The legacy
two-second host decision is therefore unchanged and **not**
represented as native 1200/1275/1575 ticks.

The independent verified difference is the **terminal action**.
Previously even a confirmed ordinary death receipt expired into
`Adapter::step_combat → task_change`, which goes through
`Adapter::change_task`, can retain a resident player/world, and
can schedule the generic progress save. Now
`PrimaryDeathInbox::finish_legacy_recovery` and
`Runtime::request_ordinary_death_recovery` route a still-current
ordinary receipt with a supported self-checkpoint to the
reason-0 `TaskRetry` consumed by `restart_requested_task → begin`,
not a progression event. The restart consumer is the existing
cold entry used by a valid reason-0 receipt; the original sources
are distinct before that shared reset. A superseded manager or
Player, duplicate receipt, already-owned scripted Fail, or an
independently queued actual task transition does not become an
extra retry. Other death kinds and unverified predecessor or
persistent types are explicitly outside this policy. The module
test checks the receipt/record and no generated progress save;
no live level load or disk-write comparison is claimed.

Reproduce the original slices with
`tools/replay_nd_ordinary_retry_terminal.py EBOOT.elf tasks.bin`.
The two installed module tests run both real source rows using
the actual Stage decision and reason-0 Runtime consumer.
`installed_ordinary_death_terminal_cold_request_is_not_progress_or_autosave`
checks the owned request, unfinished record and no progress/save
request; `installed_ordinary_death_terminal_rejects_rebind_and_preserves_independent_task_work`
contains rebind, actor retire and preexisting task ownership
controls. No game, rendering, media, Unity/Git writes or P600 entry.

Optimized module: 276 ordinary, 27 installed (two P617 plus 25 retained),
and the feature-off `script_run` check pass. Test SHA-256
`615a1c4c596597ef3a8494fae0c4de531c6a91e1267eed44261447817c8f502a`.
Original result SHA-256
`922c40a7b54d7e924fd876b2b71ad9c724782f44d120a1831bac68faca7e1d5a`.

### P618: Explicit script autosave uses a selected destination

The installed zero-argument SSC call is `tasks.bin` `end-game/end`
on-start lambda `+D6A8`, call setup at `+3059C`. The row has
no Player continue or TaskManager kind. A scan of the installed
DC1 compiled `script-lambda` constants/call instructions found
this direct site (not a proof that indirect calls cannot exist).
The sibling native automatic task-start `7E63B0@7E6870` and
task-end callbacks are not the explicit script operation.

The native `13C84C→7E0CE0` returns the same script result whether
authorized or not. The gate is a nonzero global permission byte
`E1988C` (initialized to 1 in this executable, written by
`7E0D18`) plus the signed, nonnegative current slot in
`SaveController 1024CA0+180`. The call does not consult a Player,
a task-manager weak pair, a task title, or whether a save is
displayed by Continue. It enqueues `8C9EDC` reason 1 with the
currently selected slot onto lane 2, then reason 3 with -1 onto
lane 0. Those are separate queue records, not two asserted files
or disk writes. Independently, `8C9EDC→978C4` rejects that
process's disc mode `E616D4+1DA0=2FA9F156` even with the wrapper
gate true. The disc-mode input is written by the original
`23670` argument handler for `disc`; it is not inferred from
a host free camera, a task name, or an absent save file.

Original PPU controls ran actual admission and both enqueue
records: permission off, signed slot -1, slots 0/4/7, and the
disc-mode veto. Completed saveservice selection inputs go through
original `8CAE78` and `8CAE90→8CBF70` publication; result
status 2 publishes the returned slot, another status publishes
-1; `8CA24C→8CA1B0` revokes selection. With the live slot
changed from 4 to 7, the already queued reason-1 descriptor
still named 4, and only a new request named 7. An unbound
request did not overwrite that older descriptor. The two
completion controls supply completed-job objects; no actual PS3
disk access or platform selection dialog is asserted. The native
owns multiple numeric destinations, not a generation keyed to a
filesystem pathname.

CrySirror previously unconditionally set the generic transition
`save_requested` flag in `ss_misc.rs::misc_native`. The actual
SSC definition still returns 0 but now calls
`World::request_script_autosave`; the Stage uses
`adapter/profile_load.rs::ScriptAutosave` to capture only the
current authorized host selection, rather than a locator, displayed
slot, debug task, or ending task. In the normal retail title host
a confirmed valid Load/Continue selection publishes that binding.
New Game retires the old binding; merely choosing difficulty does
not admit an explicit script save. Since the host has one typed
destination rather than PS3's selector, an already-existing
New Game progress writer may publish the new local binding after
its actual first successful, valid commit. That mapping is a
host service analogue to completion, not a claim of identical
PS3 New Game UI or creation time. A fresh script call after
publication can request it; off, absent or old receipt cannot
be redirected to a newly selected same-name/same-path record.
We discard old queued generations for the host's **single path**;
this is not a claim that PS3 discards all older jobs in its
multiple independent slots. The original disabled disc mode
has no corresponding host runtime flag here; no new switch,
numeric slot or mount format was invented.

`Adapter::play` consumes the still-current explicit request once
beside the preexisting normal progression request; both retain
the current serialization and atomic write function. Native reason
3 is not a second host file write, and native job scheduling,
profile contents, actual disk format, normal transition save
eligibility and re-entry timing are not ported by this change.
P617 ordinary death and P614 script Fail receipts remain separate;
no retry gains a save solely through this change.

`tools/replay_nd_script_autosave_gate.py EBOOT.elf tasks.bin`
uses the installed compile/hash, traces the actual native and
asset call, and suppresses only instrumentation/mutex callbacks
of the isolated native queue. Host tests execute the exact
installed ending lambda, using a synthetic in-memory progress
round trip (existing serializer/schema), no player's true profile
and no mount I/O. They cover absent selection, unchanged ordinary
progress flag, valid selected positive with no manager/Player,
same-path generation change, New Game unbound and a new successful
commit publication. No gameplay, rendering, media, disk saves,
Unity/Git writes or thawing P600.

Optimized module: 276 ordinary, 29 installed (two P618 plus 27 retained),
and the feature-off `script_run` check pass. Test SHA-256
`d5574661e78ff4c266ac8bf27a23001b632a8c523ec715454fbcaeda825fe3ae`.
Original result SHA-256
`d976477ce86a12635d780e0a8981b66feaaf911afb4f36bcaf9728fdfaf016de`.

### P619: Ordinary progression only considers authored eligible checkpoints

This is separate from both `end-game/end` explicit SSC autosave
(P618) and the ordinary/special Fail receiver (P617/P614).
The original entry `7E63B0@7E63F0` marks the task's own +1C
record running (2), and `7E645C` writes that entry's sequence
stamp to record +0x20. Only then does `7E6488..7E66BC`
require a non-null task +28 continuation record, continuation
+68 & 6, task +24 without bit 0, and enabled permission byte
`E1988C`. `7E6848` reads the current nonnegative signed slot
from `1024CA0+180`. `7E6870` sends exactly **reason 1**,
with that slot, not P618's companion reason 3. The reused
queue's original `978C4` disc-mode veto can still refuse it.
No ordinary menu, cinematic display or user-file presence
heuristic substitutes for these fields.

Actual original `7E63B0` gate and store instructions
were executed with installed rows, retaining exact task flags and
continuation data. Unrelated registration, camera/controller
handoff and instrumentation were isolated. A task record seeded
with pending status 1 became running 2 and had the actual +0x20
sequence stamp before the queue call; admitted cases were
verified against the real reason-1 queue as well. The assets have
these ordinary forward examples:

- Museum `museum-courtyard-1-start +679C`, task flags `0x104`,
  continuation `0x52`, does save with an active permitted slot.
  Its direct authored successor `museum-courtyard-1-first-guard-dead
  +6918` has the **same level and same continuation flags**, but
  task flags `0x105`, so it does not save. The parallel
  `museum-courtyard-1-start-ai +6AE0` has no continuation and no
  save. A story/AI task becoming active is not progress storage.
- First train `movie-intro-flashback-flynn +711C` has no
  continuation and does not save. Its direct next
  `train-wreck-first/train-wreck-burning-tree +6D8C` with task
  flags `0x8` and continuation `0x42` does. Later
  `train-wreck/train-wreck-burning-tree +3BAC`, despite the
  identical leaf name and continuation flags, has task flags
  `0x9` and does not save. This is a distinct graph row. The
  first playable train-climb row `+7038`, flags `0xA8/0x4A`,
  remains a positive authored eligibility control, not a new
  grant to write an unselected destination.
- Clearing permission, a signed slot -1, and the native disc
  mode all reject; slot 4 and 7 positive controls are independent.
  The actual ordinary Death terminal `7EB93C→7E5058(reason 0)`
  produced no save request **at reset dispatch**, even with a
  permitted selected slot. This does not prove the later full
  original cold-re-entry procedure can never reach `7E63B0`.

The initial save destination remains a separate unresolved host
prerequisite. Original New Game menu state 10 in `436E28` executes
the native service request at `4372F4/4378C0/437EB4` before
leaving to start; in the actual isolated menu function a supplied
chapter seed -1 and keep-bonus controls send options 1 or 2,
a chapter seed of 7 sends option 3 (it is not a destination
slot; later verified in P620), busy stays in state 10, and
success services the result descriptor at `8C89A8` before continuing. That is not the ordinary checkpoint-save gate.
CrySirror presently chooses difficulty without reproducing this
separate initial profile-service flow. In this patch the existing
legacy first-file policy and timing are unchanged; this patch
does **not** claim any unbound host path as authorized by the
original or use a default native slot. Replacing that policy
requires an actual explicit first-destination selection/creation
workflow and real success/cancel/error publication first. No
user profile was read or written in this audit.

The proved independent host fix is a hard denial.
The old `Adapter::play` marked every non-boot story task without
current UI/video for automatic progression save. After the
existing change path, `Runtime::progression_entry` now requires
a distinct prior task and the exact currently selected
incarnation, and `request_progression_autosave` checks that
short-lived receipt plus `task.rs::Graph::progression_checkpoint_allows_autosave`
before setting the existing request. The raw record and
continuation bits, not task text or environment visibility,
are the source. Same-index restart, a merely planned task,
old/finished generation and P614/P617 reason-0 failure reset do not
become progression through this predicate. No delayed old receipt
is published into another session or used to rebind a profile.
No changes to explicit script/manual operations, disk path,
format, legacy first-file authorization/normal-save timing,
gameplay, Unity or Git.

`tools/replay_nd_progression_autosave_gate.py EBOOT.elf tasks.bin`
pins the original installed revision. The hosted tests
`installed_progression_save_checks_original_continuations_and_shared_names`
and `installed_progression_save_rejects_unentered_replaced_and_failed_tasks`
assert the real installed data, exact same-label counterexample,
actual reason-0 reset and an independently disabled capability.
These validate module receipts and no unexpected save marker,
not whole-game compatibility or real writes.

Optimized module: 276 ordinary, 31 installed (two P619 plus 29 retained),
and the feature-off `script_run` check pass. Test SHA-256
`4782d2583f3249bcf3ea422b81cd62a780a59d17c8ed1c58efa60fc6089b8efb`.
Original result SHA-256
`b033b07ae60b667e4d5328327834f6c51a69fd14456898b44e303f676c248212`.

### P620: Original New Game uses a distinct explicit destination transaction

The original starts with the installed `PAGE_NEWPROFILE` or
`PAGE_PROFILE` New Game button. `435B84@43620C` clears the
prior chapter seed (+1512 = -1) and keep-bonus choice (+1516 = 0).
The prepared bonus condition can open `PAGE_NEWGAME_KEEPBONUS`
(`menu.bin +228` / row `+2F20`), whose real callbacks are
`8E2858B6` Yes and `F34D3C5C` No. They set the keep flag and
both open the same `PAGE_NEWGAME` difficulty page. Without that
prompt the button opens the difficulty page directly. The five
authored difficulty responses write retail values 0–4 into
config +7652 **before** entering state 10. The raw Crushing row
was probed as code; its live visibility still belongs to the menu.

`436E28@4372F4/4378C0/437EB4 → 8C9EDC` submits lane-2 reason 1,
selector 12 and zero flags. Option 1 = fresh without bonuses,
option 2 = fresh keeping bonuses, and both carry seed -1.
Crucial correction to the earlier name in P619: option 3's last
parameter is a **chapter index**, not an existing save slot.
The actual `BUTTON_CHAPTER_START` (`menu.bin +3044`) computes it
through `41AAE8` and writes +1512 at `4361BC`; `8C6B80` uses it
to choose a task from `7E5DA0`. The independent worker slot is
published later. All three options go to the same selector; a
chapter seed of 7 and completed destination 4 are distinct in
the controlled original run.

The original queue stores requested options and seed at lane
+88/+92 before `8CA414` begins the job. The real worker
`8CC660@8CCBC0` labels its platform request `cellSaveDataListSave2`.
Its three callbacks are `8CDD90`, `8CD648`, and `8CE500`. The
original first callback builds a selectable new-file row even on
an empty list, without assigning an active slot. The second
callback interprets the actual selected entry; the titles do
not approve a create/overwrite by selecting the difficulty.
The probe supplies only an explicit worker/OS outcome and slot,
not platform rendering, SaveData side effects or PS3 I/O.
Status 2 alone lets `8CBF70` and the real `8CA92C` publish
that slot into `SaveController+0x180`. Pending or active lane
status stays in menu state 10 regardless of older status-2
results; menu success addresses the descriptor at `8C89A8`
before changing to state 6 (tested at the restore call boundary).

The worker's cancel result is status 3. Worker failure or no
selected result is status 4. Neither publishes a destination.
They produce the real two-button warning via `4387D0`, keyed by
`66BCB9CE` (new game) or `66DAC6C4` (chapter), observed in all
three installed English/Japanese/Traditional Chinese catalogs.
Only the authored Yes callback authorizes state 6 without saving,
resetting the active destination to -1 before configuring the seed.
The No callback does not enter state 6. Native enqueue refusal was
verified separately: `8C9EDC` false takes the state-12 path, not a
worker cancellation and not the unsaved-start acknowledgement.

The hosted `menu/new_game.rs::Selection` models just that contract:
one explicit request, distinct current request identity through
replacement/retirement, busy and too-early answers do not start,
and a successful chosen write publishes a one-shot destination
receipt. A stopped worker cannot later reframe a dialog as success.
Cancel/failure await a separate affirmative unsaved-start action;
the receipt then includes no slot and grants no autosave. The
Rust fixture validates a real installed menu and the original
task keys, with temporary documents in RAM that require explicit
test creation and never touch the user's Save mount. The second
fixture uses the real warning/Yes/No catalog entries and checks
for corrected failure, refusal, replacement, and late callbacks.

This is an **opt-in module, not a visible picker or a change to
the default start**. `Adapter::play` still directly starts legacy
New Game after its difficulty choice. The desktop's one-file
policy lacks an explicit destination selection/overwrite and
atomic commit publisher for this transaction. A product integration
must present and obtain that approval, bind it to the active
session and provider, retire it on exit, and keep unsaved starts
unbound until a later genuine manual save. Do not substitute the
old first checkpoint write, automatically create/replace a profile,
or use the successful branch to claim exact profile restoration,
bonuses, chapter selection UI or game entry; none ran here.
P618 script autosave, P619 ordinary checkpoint gate, existing
manual/Load/Continue and P614/P617 Fail are unchanged.

Reproduce with `tools/replay_nd_new_game_profile.py EBOOT.elf
menu.bin <directory-with-2/11/16.common>` on the hash-matched
BCAS20097 executable and original files. The original test only
returns resolved offsets, status/slot controls and hashes of the
text entries, not original stored game/profile data.

Optimized verification: 276 regular and 33 installed tests passed;
feature-off `script_run` check passed. Rust module test SHA-256
`a0f5ee23794d5aa79a7df45ae9c8e8ca11e1a6e64feb13860cfd891e773d3524`. Original harness result SHA-256
`23d6373252fae909cf680e874ed87ca03a312517510d10ac636fbbec73f3c7d8`.

### P621: Ordinary fixed-pipe ascent uses both authored grip channels

This separates two real installed contexts. The New Game prologue
is `train-wreck-first/train-wreck-climb`, not the later return train.
Its first broken-rail script `ss-train-wreck.bin +31908/+31934`
turns off `F850AB99` and activates `A4BD48BA` on
`rail-bend-dummy-1`. That is the injured `walk-hurt/run-hurt`
path already measured in P144/P152; a rail handoff, wrist position
and visible fingers are different questions. The ordinary tested
pipe is `A398C017` in `museum-sewer-start-ingame10.pak +4D844`,
a separate parent-free fixed-rope tagged as pipe. This second asset
is the exact yellow pipe used by the earlier opposite-lip audit,
but the user's unspecified sudden departure is not uniquely
attributed here.

Original StiffVineSkill `685CB8/685E88…685F9C` obtains the graph's
weighted old/current marker deltas via `2E4318→2EDBA0` and advances
along the same spline by the resulting motion vector's length.
Independently `2D6408→2D60F8→2D5C80` uses inverse live
`apReference` to place the actor relative to that hold.
These operations are present for **both** resolved sets of the
authored `anim-player.bin +A6E8/+A730/+A778` nodes (flags 0x44)
and not specific to injured Drake. The ordinary leaves
`wall-pipe-idle/+7DEBD0`, `wall-pipe-idle^climb/+7DEC90`,
and `wall-pipe-climb/+7DE990` come from the installed
`actor27.psarc/proto.pak`. Their sampled align/reference rotations
are identity for these clips. The prior P152 original harness
now accepts `--healthy`; as before it samples actual original
channel, update, blend and placement routines in RAM with supplied
active node/controller phases. No game or live script timing was
run. The previous injured 31-entry/100-climb probe still passes.
The identical 131 controlled ordinary inputs pass at the same
tolerances, including the 16 ms mixed idle/entry and the upper
distance clamp. Direct examples:

- Healthy idle→climb in its first 16 ms at weight 0.068608:
  grip advances 0.406 mm; inverse reference Y is −1.072182 m.
- At the healthy climb's .400→.416 phase: original grip advances
  20.925 mm; inverse reference Y is −1.541246 m.
  The old host only advanced by the positive align-only
  18.457 mm and used the entry's height instead of the live
  reference, a discrepancy of over 0.4 m on the tested pose's
  Y component. Those are local pose and path coordinates, not
  a recorded frame or a determinant of where the hands detach.
- The installed injured climb still gives 89.585 mm and
  −1.29164 m reference Y for the distinct .450 phase control.
  That comparison is against the original in its own clip, not
  a target number imposed on the ordinary pipe.

Previously `adapter.rs::clip_infos` only exposed the necessary full
AP channels for the hurt family, and `player.rs::injured_pipe_step`
explicitly rejected all ordinary leaves, causing the partial
lateral-plane/fixed-height or positive-align fallback in the
`Adapter::play` pipe controller. The renamed reusable
`player.rs::fixed_pipe_step` now admits these three proved ordinary
clips, connected to the same existing Stage consumer at the same
time and weight. It still rejects unknown/mixed stance families,
slide and exits, and does not alter contact range, held spline
owner, carrier, world input, authored switches or UI/store state.
The mounted test exercises the actual healthy layer from
`Controller::step`, checks the PPU result and old negative,
preserves the injured numbers, and checks exposed original
spline identity, path length and controlled parent-local positions
for both separate assets. It does not verify a moving parent's
runtime pose, wrist/finger IK, the two scripted breaks live or
the reported complete climbing sequence. No graphics, replay,
gameplay, media, save, Unity, Git write, or P600 activation.

Optimized module verification: 276 regular and 39 installed tests pass,
plus the feature-off `script_run` check. Test binary SHA-256
`1830da2269ddbf3c52b1b53a4882ae01ca04030b11f544c616a4fecfd4e810b2`. Original healthy/injured result hashes:
- `1cb3412a0a8480f81b8453cfa54c108935da5b2f38483c3ef2628345bc872265`
- `b7633cb47353aa9337cbff62bb5baa38177eeb2e89ed82e56cddab7b497bd999`

### P622: Disabling new pipe grabs no longer removes the existing hold

This is a source-level ownership bug, not a pose fit. In the
installed prologue `train-wreck-first/train-wreck-climb`, the
first broken rail script calls `spline-activate(false)` on
`F850AB99`, `spline-activate(true)` on `A4BD48BA`, and then
uses the existing located mode-4 action for Drake
(`ss-train-wreck.bin +31908/+31934/+319BC`). The two
authored rails are distinct resident instances with different
parents: the car and its rail-bend dummy. Museum sewer pipe
`A398C017` is a separate parent-free asset. Its inactive
case is a deliberately controlled input to the same mechanism;
no assertion is made that the museum scripts disable this
particular pipe or that it caused the user's reported departure.

`DDF5C8→1661B8` writes only bit 61 of the resident spline.
`32D84` and `397E8(flag=0)` reject a disabled spline when
looking for a fresh candidate; lookup with flag 1 is for
management and still finds it. Existing StiffVine ownership is
different: `67E930→33608` stores the pool slot (+236) and
registered record identity (+240), and `685CB8` compares the
two before using the old path at `685E88`; it does not call
the acquisition check or project to an arbitrary different pipe.
`33DCC→334B0→299E4→1CF10` continues evaluating actual points
in the held path's parent frame. Under a supplied translation,
the point on each original train rail translates with its
binding; activation changes do not clear or move it. The older
P621 AP-reference offset remains a separate actor-local value.

The original offline harness ran the real flag writer, both
candidate lookup modes, binding, active update and point evaluator
on the three installed paths. It checks the actual type-7 command
gate stops this update without rewriting the hold. `67F210`
then independently clears a completed hold, while true residency
removal `39D98` clears the original slot. A controlled re-use of
the same slot and asset name with a different object record is
rejected until an explicit new bind. The P150 harness additionally
confirms the existing old node lives at 288 ms (weight now 0.96)
and retires on the first 16 ms sample beyond the authored 300 ms
(304 ms), not when the rail acquisition flag changes. These are
isolated input/state probes, not a report from playing either
level. The exact original frame that turns a straight user
release into fall, after the physical object itself disappears,
is not claimed.

The old `Adapter::play` called `nearest_pipe(...,0.75)` on an
already attached actor if the held rail was disabled. In the
original train's mounted geometry that selects the separate new
rail, with a different grip point more than 10 cm from the old
one; in the isolated museum toggle no eligible alternate is
nearby at all and the old rule would drop. Both are red controls
of the exact old selector/branch, not a new live playthrough.
`Stage::bind_pipe` now checks acquisition eligibility only when
attaching, and stores the runtime registration instance.
`Stage::held_pipe` and the recorded `PipeEntry` use that
instance across parent movement and script fade; the existing
mode-4 script alone can choose the fresh replacement. A genuine
missing/replaced held path no longer resolves through a same-name
asset; the normal explicit/no-valid-hold exit remains available.
This restores the narrow absence of a synthetic rebind, not a
new retirement timing or simultaneous duplicate-path registry.
No changes to animation channels, input, slide, release velocity,
collision or actual script order.

Reproduce from the local installed game with
`tools/replay_nd_pipe_lease.py EBOOT.elf train-wreck-climb-fg-ingame10.pak
museum-sewer-start-ingame10.pak ss-train-wreck.bin`.
The installed host test `installed_fixed_pipe_lease_is_not_revoked_by_candidate_activation`
compares both contexts using original path registration, old
proximity red controls and actual AP assets from the respective
healthy or hurt bank. Existing script fade, P621 pose, and museum
legal exit regressions are retained. No game run, capture, media,
save operations, Unity, Git write or P600 activation.

Optimized module verification: 276 regular and 40 installed tests pass,
plus the feature-off `script_run` check. Test binary SHA-256
`22c2ee76192b5fea6804d8b4d4ff91b977e4b68b995d021105e0e4a78b1b8e2d`. Original lease and fade result hashes:
- `b2954de154cd321c72feb01cf6327600cea70c28063700081c6617cd695be5d0`
- `6c3802b792de3f7b47a78de14a6514de191b4f131a07d03320ff82b585a29d89`

### P623: The first train rail handoff's two fades and receiver

Scope is the opening `train-wreck-first/train-wreck-climb` in
BCAS20097, not the later return train or the sewer. The installed
`ss-train-wreck.bin` disables further grabs of F850AB99 at +31908,
enables A4BD48BA at +31934, orders
`rail-bend-dummy-1/rail-break-parent` at +31960, then waits for
`bottom-rail-break-1-drake` at +319BC/+31A24. The script's two
.30 s fades do not mean the grip changes at 300 ms. The old rail is
carried by `train-wreck-car-b-1` (SPLN +1E744), the new rail by the
rail bend dummy (+1E714), and AP locator 3EB15A63 (+1CEB0) is a
separate child of the carriage.

The original one-shot has 21 keys at 15 Hz (20 intervals). Isolated
`7C19B0 → 7C0A30 → 7C35F0 → 66F364` retains the scripted owner at
1.024 s and dispatches its mode-4 receiver at 1.040 s on the declared
16 ms phase track. The actual receiver's argument is .30 s. The
two owner changes are separate: the initial climb relinquishes
root/pose under the scripted action, and the scripted action later
relinquishes root/pose under the new pipe skill. For both fades:
at 288 ms the old node still contributes 4%; at 304 ms it is gone.
`2E2A5C → 2E5010` advances and retires the active list,
`2D6408 → 2D60F8 → E5A28` blends each node's own world target.
The measured pose and motion envelope weights coincide. This is not
a claim to have compared per-joint skinning/fingers, full PS3 frame
ordering, or the independent second rail break.

The P623 mixer ran 40 real-ANIM samples across the two fades using
the installed old hurt-climb, located action and new hurt-idle.
Use real placement and vertices, and separately supplied moving
rigid frames: the old lease follows the carriage in the first mix,
the new lease follows the dummy in the second. The independent
moving APs paired with the original mixing code match the P622
host root formulas in these controls. The projector ran native
`2EDB20 → 1CF54 → 2A71E4 → 67E930`, with the exact release-pose
actor and installed receiver's segment. It projected the original
phase-zero hurt-idle marker 7.12 cm to the live spline and wrote
its actual new instance in the controlled registry. The projected
point here is **not** a console-observed handhold distance. The
spatial producer supplied the one eligible candidate (or none after
genuine acquisition disable); the best-so-far vector in cold BSS
had a nonrestrictive supplied bound, not a measured global default.
The true animation decoder, closest projection, range branch and
binding writer were not substituted. An empty candidate lookup
cannot rebind; the separate P622 tests distinguish disabling
acquisition, explicit `67F210` release, and `39D98` registration
retirement/same-name replacement.

Compare current `adapter.rs` `PipeEntry::sample`,
`ScriptAnimation::{entering_pipe_script,releases_traversal,
directed_player_root}` and `Stage::{cinematic_pipe,held_pipe}`.
This verifies their respective stages with controlled inputs but
does not claim the exact authored world frame after the animated
dummy publishes to live collision or a full scene/player check.
No additional runtime fix is justified by these observations.
The regression tests the actual mounted host operations against
the original landmarks, including disable/no candidate, legal
release, and a genuinely replaced registration. Retain the P622
fix; no new input/IK/physics parameters.

Reproduce with:
```sh
python3 tools/replay_nd_first_rail_handoff.py "$ELF" "$PLAYER_BIN" \
  "$CLIMB_PAK" "$HURT_PAK" "$TRAIN_FG_PAK" "$TRAIN_SCRIPT_BIN"
```

Original numeric result SHA-256:
`ca99d0c0c26b4ec8f400e83edcae1c8d236d1154b6a0a199dde89bd918cc8a4b`.
ND module: `installed_first_train_pipe_handoff_matches_native_entry_and_return`.

Optimized module verification: 276 regular and 41 installed tests passed,
plus the feature-off `script_run` check. This patch adds only a regression
test and owner-side probe, not a production runtime change. Test binary
SHA-256 `80306fee2030ba7e9e9ab26098dc9e06cd5b8f63897227ad65337615ac3c0e04`.

### P624: ordinary weapon HUD number (BCAS20097)

* Historical lower-right bare “8” was an old host placeholder, already removed. The current weapon art is not horizontally mirrored. The original `8B6D88 → 8A2CE8 → 8B3390 → 8B2B78` uses `(u, 1-v)`; `hud::retail_quad_uv` reverses rows only. The original Defender `00C1D355` grip/slide samples and the currently installed icon test remain. On the Defender and Beretta, the raw authored gun destination rectangles are [150,64,102,54] and [154,66,100,50]; negative screen offsets are not negative U widths.
* A separate omission was real: baseline `NaughtyDogVm::hud_layers` built only three kinds of image quad (background, gun, magazine ticks); it never submitted the native number. `51A4D0` reads signed held-weapon loaded `+1204` and reserve `+1206`; `8A27B4` puts their sum in the weapon's slot independently of clip count/slots. `8B6D88@8B7990 → 8A2CA8 → 73EE28 → 73DD3C → 73CB88` formats that total as `%3d`, omitting the command for zero slots; an actual zero total with valid slots is a red ‘0’. The ordinary bit at `51A4D0` compares total with positive weapon-def `+F0` or the effective capacity when that field is nonpositive. `8B83F8 → 8B82AC@8B83AC` initializes the low tint [1,0,0,1]; a cold zero-filled probe would incorrectly report transparent. Standard tint bytes [221,211,181,255] came from `hud-ammo+28` (truncation), not the icon tint. Explicit HUD color/format probes, not a change to inventory, pickups, or combat.
* Face 1 in actual boot `25590 → 7326C8` is **main.fnt**; the earlier `20CE8` initializer's game3 choice isn't the final retail face. Installed `misc1/debugrenderingf.pak` supplies `main_00.tga` through descriptor `314227D8`. Glyph origin (102,74), scale .75 at 1280×720, `+2` raw advance from `7326C8`, digit '1' xadvance ×.95 and atlas V down from `73CB88`. `  8`: x120, y77.75, 15.75×23.25; ` 24`: x111 and x127.5; ` 14`: x114 and x126.6375. The probe extracts actual pre-viewport vertices and signed U/V values. Renderer surfaces are not captured.
* Local implementation in `hud::AmmoPanel::number_style / AmmoNumberStyle::state`, `menu_font::MenuFont::ammo_number`, `adapter::NaughtyDogVm::hud_layers` and a read-only weapon-definition threshold in `CombatData::parse`. A separate retained layer falls between the background and gun, is included in invalidation even when only reserve changes, and clears on loss of verified acquisition. It is restricted to the matching held-magazine owner, known finite single-player class-0 counts, tested ordinary ≤50-slot branch, English font route, and original panel/atlas available; no number for the host unknown/infinite sentinel, an unproven locale face or numeric fallback. Hosted capacity is used only as the already-published display capacity; no claim that the retail adaptive difficulty producer or special secondary/normalized-capacity branches are fully replicated.
* Offline original `tools/replay_nd_ammo_number.py`: uses the user's hash-checked ELF, actual Defender `FA98D21C` / Beretta `F7DBF4C5` definitions and SP settings (`872D94→8723B8` native capacities 8/15 with inactive DDA), authored HUD records and `main.fnt`. Resource resolvers, graphics submissions and ASCII locale decoding are controlled; initializer, publication, format, raw glyph placement and U/V run as original functions. Result SHA-256 `581e4c9a7be736cdcfee0b04a69da19919fb73ba982e3e7f71c11c125ac02594`. Hosted `installed_hud_ammo_total_matches_retail_font_commands` exercises the two native profiles, actual atlas coverage and exact command positions/UV/RGB, 0 vs no slots, sentinel and invalid count; earlier `installed_hud_ammo_resolves_weapon_art_and_magazine_layout` remains independent. No game, scene replay, GPU, media, saves, Unity, or Git publication.
* Verification: 276 ordinary + 44 focused installed offline tests; feature-off Release check passed; private test binary SHA-256 `2bceca4ea5fc1a10004e21cc33a666db01efba25306036101c9e004f5203cdc2`. Runtime source integrated locally only.

### P625: strand opacity comes from the material, not the raw fragment template

* Original installed train outfit `hero-dirty-beatup`, recovery `hero-parka`, `chloe-winter` and `elena-winter-beatup-wet` bind a skinned hair color/coverage pair. The translucent variant T0.g supplies the foreground strand opacity; the independent normalized depth pass T0.g supplies the opaque core. Alpha comes from saturating division, not from color-image alpha, a guessed light gain, or a generic diffuse-mask filename.
* The normalized-depth FP73/60/50/21 in those four packages executes `TEX0.g; DIV_SAT` with the immediate at `+0x20`, compares its result to .99, then kills the uncovered fragment. The bare immediate has x=.5. Its slot-0 relocation and material class `0x0102` bind **g_fAlphaTransValue_fAmbientScale_fNoiseRepeat_fHairShift1.x = 1.0**. The same actual mask and divisor feed the translucent FPs 72/59/49/20 at their separately bound immediate `0x10A0/0xC20/0xBC0/0xC30`; their high-alpha rejection uses .990234375. Mask IDs F86D3077/F86D3077/A2639972/D79DD5B1. The old `mesh::material` took only the template .5, and `scene::document_lit` amplified each green alpha byte by two. An actual G=64 texel gives native thin coverage ~.251, versus ~.502 before; G=128 is not part of the native opaque core, but the host saturated it to 1. In an isolated decode of the original masks, the old host .99 shadow criterion would falsely admit 14,254 source texels for either Drake version and 32,644 for either companion mask. This is a level-0 source-texel comparison, not pixel or mip coverage from a rendered frame.
* `rsx::hair_bound_alpha_divisor` now authenticates the depth and translucent DIV input and their actual same positive binding, using the fragment's relocation list, not a shader name alone. `mesh::material` supplies that verified scalar to the existing `document_lit` green-alpha composition and retained shadow input. No change to material colors, exposure, texture channel swizzle, RSX blending plumbing, the shared PBR shaders, or opaque face/eye depth. Zero-divisor/ambiguous variants stay on the previous path; e.g. Chloe’s separately authored no-alpha branch has zero divisor and some zero-green mask texels, so it is not a proof that all similar materials can be made solid. Native independent filtering/minification and two-pass color/depth ordering are not covered by this narrow fix.
* Original script `tools/replay_nd_hair_coverage.py` checks four user-installed PAK hashes, both FP relocation streams, two mask cases, and sampled BC1 green/half-precision predicates. Result SHA-256 `f2ae232e21974908acc40e6f3d143ca3eb667ca33d45b8a20a1723ad4eb64bf8`. `installed_hair_uses_patched_translucent_and_depth_divisor` exercises actual skinned materials and all level-0 prepared alphas for all four assets, including thin edges, frontmost core, no mask and opaque eye/scalp controls. No level was played or rendered.
* Separate eye finding, **not fixed by P625**: train FP29 and parka FP16 use a real 256² iris/height albedo and the 4F5E08E5 cube, with actual opaque depth variants. Their final FP `0x390/0x3D0,0x410/0x6E0–0x700,0x7A0–0x910,0x9D0` darkens the combined eye RGB with the world-space head Up/Forward pair and authored (.8,1.9,1.2,−.1), not generic ambient or stronger white reflection. Hosted `AuthoredEyeReflection` does not receive those head-relative inputs. Real producer and joint-to-world mapping remain to be proved before changing it; no claim that the user's actual frame or all face/hair lighting now matches.
* Verification: 276 ordinary + 50 focused installed offline tests and feature-off Release check passed. Private test binary SHA-256 `2c7e9cc5f582d33250123b274e1fecf60d454c2f1c598d68ea8a2665f299fe63`; no source changes outside Naughty Dog, its evidence script, and this audit.

### P626: retail eye head packet proved; runtime candidate withheld

* Hurt Drake FP29 and snow Drake FP16 have identical installed fragment code (`52927bf0638e2fb6`) and actual head-vector relocations; Chloe and Elena's eye shaders/iris and reflection are nonmatching controls. The view-length denominator at +230/+2C0 includes all three tangent-space components. A normal-only denominator is wrong at grazing incidence and was not introduced.
* Original descriptor slots `E17B40/E17B5C` are bank1 +1C0/+1D0 (not +1B0 or same-offset bank0). `91240@91338` copies raw foreground header byte59 to +187. Both actual Drake drawable headers arrive with gate bit0 **clear**; flipping it proves the alternate producer only. `8B5E8/8B7C8` publish the current animation deformation palette and corresponding root; `755AE0→8F420` reads actual `headb` (not either eyeball), applies the current affine/root, and queues forward Z and up Y for `ForegroundLightEnv` SPU +958–+9A4. Real registered owner with missing bone yields −Y twice; no registration yields +Y twice. Original QEMU PPU and instruction-slice SPU controls cover six decoded installed poses and disabled/valid/invalid owner cases. No later live setter or real-frame dynamic registration was established on those two draws.
* Two exact installed FP variants show positive-domain head-relative modulation before RGBM (+9D0). The scope is **not safe to release**: their real authored eye normal stream includes 102/450 vertices per draw with a nonpositive LOG input even at the +Y fallback; this does not estimate live visible pixel count. The proof does not establish RSX fragment 0x1D's negative, zero or subnormal cases. Reject changing just the positive branch, as that can leave a discontinuity. Isolated candidate and proof are retained under the P626 validation folder; no runtime source applied, no game, renderer, media or Git publication. The host's pre-existing `log2(abs(x))` emulation is not retail proof.
* Independent next comparison: both FP29/16 read actual FullScreenDiffuseLightSampler **alpha** at +490 with separate `g_vLodLerp` attenuation at +4C0/+4F0. Directional sun +4D0/+530, extractedLightDir/Color +330/+5A0/+770/+920, and T2 AmbientColorSampler × ambientColorScale are separate sources. Hosted eye effect uses global sun visibility and SH/GI approximations for the color lobe. The T13 frame/alpha ownership can be audited without depending on unknown LOG arithmetic or claiming missing eye geometry.

### P627: eye T13 needs the original screen shadow resolve, not a generic sun mask

* Both installed eye FPs bind texture descriptor E17FF4 (type 7/index 13) to local T13. Native 6C9CC→77DBB4@77DCE8/F0 publishes current render-target 3 color0 to FB27A0+104/+108; 7586C8→78A250→789EFC/789A00→78A2E8 is the bind/submit path. Original PPU controls cover changed resident handle, retired/null, and retained nonzero pointer despite inactivity. A null required T13 emits no new descriptor in the tested binder, not a proven neutral sample. Original 78BA80→78B0E0 produces normalized, single-level, clamp-to-edge, linear min/mag.
* 6C360@6C8C0 chooses 7A89B0 or 7ABE18. The former uses RT84/85/86 intermediates: installed post-56 category109/FP17 transfers RT85 alpha to RT3, while category110/FP18 uses stencil-selected high-resolution 12-contribution alpha. The marker FullScreenLightingSpu at 6D514 alone does not identify the writer; its depth-prepare call is separate.
* FP29/16 +350/+3B0 compute normalized screen UV; +490 reads alpha, not RGB; +440/+460 produce radial LOD; +4C0/+4F0 mix alpha with one; +530 applies the original directional color independently of extracted light and ambient. Both installed FPs passed 24 CPU instruction-prefix controls (alpha .25 gives .25/.625/1 near/intermediate/far controlled LOD), plus four authentic FP17 transfers, four original PPU owner controls and the sampler descriptor words. Live animated-eye LOD inputs and exact active scene branch were not sampled. The head LOG was not executed.
* CrySirror pbr.rs::ensure_targets and pbr.wgsl::fs_screen_light provide same-frame generic depth/normal solar shadows, not the original intermediate and stencil resolve. sun_shadow_mask.wgsl instead puts generic visibility in RGB and leaves alpha at one. No verified equivalent producer was found, so no sharing, substitution or runtime patch. Evidence under P627; P626 stays withheld, with no game, rendering, media, Unity or Git publication.

### P628: CPU oracle for the original RT3 alpha stencil split

* Installed post-56 and PPU 7A89B0: categories105/106/107 generate RT84, RT85, RT86 then return blur to RT85. 108 builds a stencil classification on RT3. The actual QEMU-written commands at 7A900C–9084 / 7A91B0–91F0 / 7A9358–939C confirm bit32 REPLACE for covered edge seeds, EQUAL+KEEP for FP18 high versus NOTEQUAL+ZERO/write-mask32 for FP17 low. The stencil-only clear is accompanied by write-mask31; these command words do not assert live coverage or the physical results of the clear.
* FP17 transfers RT85 alpha into the complementary path. FP18 uses packed depth A/R/G, T4.g, active cascade comparison and separate original dynamic coefficients; +0330..0860 uses 12 comparison inputs and puts their 1/12 average in alpha. Five real code packed-depth controls, five real high-tail controls and six covered stencil cases passed: .25 low versus 7/12 high → .5834961. Missing selected source or coverage does not yield a fabricated sample. The original whole cascade/edge generation and real per-frame texture values remain unproved.
* Host depth, normal and cascade objects are not the original RT84–86 intermediates/stencil and packed-depth publisher. No source-faithful T13 publisher to connect, so no approximation or runtime patch. Evidence under P628; P626 remains unintegrated. Eye audit is closed pending the real producer. No game, rendering, media, Unity or Git publication.

### P629: title ceiling particle is additive; stock reduced depth/resolve are distinct

* Original local `menu-temple-ingame10.pak` PartSpawners `fx-menu-godray-2` (+3360, authored alpha .10) and `-1` (+31E0, .60) both read `menu-godray-barndoor` 738567FB in `part-menu.bin` +520. Four children share D9A5E9E2; skinny group AC3B0BD5 (+780, two children) shares the material and **also** uses authored Distance bucket 3. Dust is a different bucket/material. Neither the 7A9E90 shadow-driven sun volume nor a post-screen fog pass produces the referenced card.
* Original material state writer 757BB0 run from two actual records (techniques 0/1; dust negative) gives LEQUAL, no depth write, ADD ONE,ONE; FP30 unconditionally zeros alpha. T0 is green `fog-trans`, T1 RGB `lightshaft-color`, T11 committed depth. Eight CPU controls across both bindings preserve the underlying RGBA except for positive RGB addition; partial depth gap (.125 vs .50) gives 1/4 contribution and blocked/zero source gives zero. The original forward per-material attenuation is separate and tested with the installed title bank. Not a rendered frame or proof of which pixel Eric saw.
* Native 763108/760D48 and outer 6B444 normally select half-width/half-height RT47; the true `fma` startup option (`23670→76DA98`) disables it in the original, and known capture/debug/disabled controls separately choose full RT5. World pass `6B2B8→764A64` publishes the *selected* depth view before groups 2→1→0. The reduced branch uses nearest-occluder depth and category37/FP146, with the actual title `render-settings.bin` C26C65C1 edge amount .10 (+828); nine offline resolve controls confirm edge/tie behavior. The frame-specific retail settings and child population have not been captured.
* Host `particle.rs::authored_particle_stage` and `adapter.rs::place_effect` retain Distance, alpha and the additive mask; the verified discrepancy is ordinary `adapter.rs` environment publication leaving `reduced_particle_edge` off unless the **diagnostic** `ND_DIAG_NATIVE_PARTICLE_COMPOSITE` is present. `vfx_render.rs` thus has no reduced depth to bind, and `pbr.rs` uses its direct full-size arm. The diagnostic also turns on a different post-fog path; do not enable it as a blanket title fix. Remaining producer is a scoped authoritative particle-target/depth/resolve publication independent of generic fog and non-ND clients. Audit only; no runtime edit, replay, render or overall parity claim.

### P630: exact RT47 title-shaft route described offline, not enabled

* `tools/audit_nd_title_particle_target.py EBOOT.elf DATA_DIR --post POST_56_PAK` publishes a non-executable JSON contract from hash-checked installed assets plus original isolated PPU target/material calls. Three source placements positively match the exact material; the installed dust placement does not. Raw depth-test/write/blend, FP30's actual zero alpha, current-depth T11, native RT5/RT47/RT65 and groups 2→1→0 are checked. The narrow output describes only the original neutral/default RT47 branch. 1280×720 and 1281×721 requests produce the correct 640×360 and 641×361 extents; a foreign asset and invalid dimensions are rejected.
* Real title C26C65C1 edge .10 and actual category37/FP146 differentiate coplanar bilinear from a min-depth boundary point tap, using the corresponding FP57/category176 nearest-occluder route as a prerequisite. The existing WGSL already implements the comparison's half-precision rounding and 2×2 minimum; the f32 result in P629 was the negative oracle, not a report that current shared code compares unrounded floats.
* Current `pbr.rs` opt-in does reuse its pre-depth and reduction within a command encoder, but the same branch unconditionally prefills low colour with its fog and submits **all** world buckets. It is not a proof or an implementation of the isolated ND route's packed-depth and composed-colour ownership. Required once, in a single camera/surface/generation/frame transaction: publish selected native half-depth from that full-depth, reuse it for raster and T11, and publish completed original premultiplied low colour and its point alias for the FP146 resolve. An isolated clear/coverage image or a main fog switch is not equivalent. The contract cannot grant a renderer receipt; existing fallback and all shared rendering code are unchanged. No game, frames or render ran.

### P631: same-encoder attach seam audited, no new draw

* Real `pbr.rs` prepass and optional program-depth pass both populate current-view `t.pre_depth` before the existing half-depth helper can consume it. No prior frame is needed. The current `vfx_render.rs::Batch` retains generic `reduced` and optional debug trace name only, and binds that generic depth at preparation. A true isolated route needs a verified ND emitter/material marker and selective binding, not a name or global switch. Existing off path still binds the full depth and draws its original sprites unchanged.
* The isolated half-colour path could not be granted a native completion receipt: original `6B2B8` puts category77/78/79/80 (actual FP141–144 fog/noise/light-shaft variants) in the same low colour before groups 2/1/0 and resolves that completed input. A transparent shaft-only scratch texture is not that source; calling the existing generic prefill would affect other effects. The one production deliverable not available is an encoder-local ND receipt of selected/derived depth and completed native low-colour/aliases, with genuine matching camera, view and destination. The proof for what to graft, and where, is in the private P631 audit. Preserve full fallback.
* Private CPU seam only, no render integration: four tests passed using 4+4+2 real shaft child rows and one actual dust negative. Default-off, wrong engine/RT, stale camera/frame/generation, invalid extent/alias, generic prefill, and empty/clear-only are negative controls. The completed-shape positive uses synthetic metadata, not a GPU/resource or real-game claim. Existing shared/ND runtime files were untouched and no renderer/device was opened.

### P632: Museum water absent from native refraction admission, not an opacity scalar

* BCAS20097 real `WATER_DATA` start #11/#12 FP0 (64af3b13172633d3), #13 FP5; exit #301 FP56 (ab8554d83b8c25e5) and #302–304 FP61 (0698fe2f2658c029). All four programs read real background colour T13 and metric depth T14 twice, with separate T11 interactive bump. Reflective variants additionally need T12 and its matrix/view. #301 has no T12 and needs only 3 authored file textures, not the regular river six. No WATER_DATA in the title's menu-temple base and ingame10 PAKs. Do not treat that as total level/world proof.
* Native 757BB0 replayed four genuine material state packets: LEQUAL, no depth write, RGB-only, ADD SRC_ALPHA/ONE_MINUS_SRC_ALPHA. `77CC60@77D71C/77D760` publishes real distinct reflection, primary colour and depth; `6C360→84F770@6CC9C` publishes CharBump separately. Original stores and 789EFC then bind actual registry indices 0,2,16,17 onto T12,T11,T13,T14, including distinct owner selectors/null controls. Finite isolated FP0/FP56 instruction controls kept A=1 yet changing only the supplied background produced large different RGB; changing depth moved both programs' second refraction lookup. This rejects an alpha-only fix without assuming live pixels or an empty interactive field.
* Exact host discrepancy: `water_program.rs::State::load` rejects all four genuine FP hashes before generating/uploading refracting geometry. Some units subsequently use `water::reflection_receivers→scene::document_lit` PlanarWater, whose PBR branch only samples reflection (no T13/T14); #301/#13 lack even that reflective fallback. Existing generic Program colour/depth support does not itself establish T11, T12 or the correctly sized file layout. Need prove the real same-frame T11 or owner-specific empty contract first for the simpler non-reflective FP56/#301. No fake neutral, alpha change, runtime edit, or render/replay.

### P633: #301 geometry and texture evidence; real interaction buffer cannot be guessed empty

* Actual Museum sewer exit #301 type-4/profile-6 source has 18 vertices and 16 original indexed triangles. The original WaterDisp SPU was evaluated for all vertices at 0/1/6 s; existing flat source decode matches to 1.18e-7. Offline VP45 d8483c0cbea28af4 varying comparison was within 1.65e-6 for the control projection. Its complete actual file textures are two 128² linear BC3 normal maps (B04B72BA, 4F26EA3A, 8 levels each) and 512² sRGB BC1 diffuse (1A6566A2, 10 levels), with no T12 source.
* The original T11 owner is live by default (E19C01=1). `84F770` selects a ping-pong bank, not an unused texture. Native `84D970` sets both default mode-0 banks to 7F7F7F00, whose real AA93 remap yields (127/255,127/255,127/255,0), not (0.5,0.5,0.5,0). `84DFD0` native tests prove copied disturbance survives both buffer swaps; no new stamping does not prove blank. `850740` tested original enabled and disabled origin/extent; original actor-derived origin publishing path is 51E430→8627C0. FP56 +01B0 genuinely alters the 2nd refraction UV inside coverage for actual reset versus fake .5 and copied disturbance, but not outside coverage. Synthetic controlled samples are explicitly not a live ripple capture.
* Original known T13/T14 publication uses 77CC60 and a separate current primary depth. The current host generic `bind_scene` feeds default post-TAA `hdr_out` and current prepass depth as separate inputs; sharing dimensions is not same-native-phase provenance. Water #301 still lacks a real paired pre-water colour/depth and current native T11 content/origin owner (or proven same-owner first reset). No opening a new draw, no changes to production Rust/shared renderer/Unity/Git. All checks were asset/CPU, not gameplay or rendering.

### P634: water #301 remains blocked by three distinct real frame sources

* Original `51E430@51E95C→F39E0→29B6C→8627C0` publishes the resolved Actor root to **global** FEE830+1808, not an Actor-owned texture or camera coordinate. `852018@852674` decides whether there is actual admitted work before `84FCB8→84E0E0`; separate `84F770→6CC9C` and `850740` publish the selected bank and space constant. The host's `Player.position`, wet masks and rain/snow data do not publish this native bank. Two installed #301 vertex positions in a scoped original-PPC control confirm cold 128² two-bank `7F7F7F00`, same-mode retention, true mode-change reset, no-admitted/no-eligible cases, and that a repeated original call with the same requested position can advance another .1171875 m along Z. Actual ownership teardown zeros pointers/active even when descriptor selector can still return an address; stubbing the allocator confines the test to teardown bookkeeping. The original WaterBump SPU result and actual game event/Actor state were not executed. A zero disturbance texture and duplicate unversioned owner are not equivalents.
* Native T13 remains pre-water primary color RT2 via `798B80→77CC60`, not host post-history `hdr_out`; T14 is the separately published current metric-depth resource (FAE9D0 from `75F630→77CC60`), not certified by generic reversed projected depth. `t.resolved` and `t.pre_depth` are candidate host inputs, not equivalent ready receipts. Without same camera/frame published **T11/T13/T14**, do not enable drawing or add only the FP56 hash. P634 controls and bounded cut summary in the local validation folder; no new runtime source or GPU/media/game/Unity changes.
* Independent next candidate, not fixed here: original installed hurt Drake FP71/72/73 and Elena FP19/20/21 run their exact state bytes through `757BB0`: LEQUAL masked/core depth write, EQUAL unblended core color, and separate LEQUAL RGB-only thin blend/no depth write. `scene::document_lit` emits one retained HairStrands blend queue (3000/no write); ordinary camera prepass in `pbr.rs` skips it, independent of the existing shadow caster. This does not undo P625’s opacity-divisor fix. Any implementation needs an opt-in paired camera-depth/core-color and thin path on real assets, not a global opaque override.

### P635: private installed-asset hair triplet contract, production drawing withheld

* Retail hurt Drake FP73/71/72 and winter Elena FP21/19/20 are `depthonly/hairpass1/hairpass2` (native IDs 16/23/24). Six original `757BB0` cases emit LEQUAL/write + normalized opaque-core attachment, EQUAL/RGBA replace/no-write, and LEQUAL/RGB-only alpha blend/no-write. The genuine VPs project identical position through `g_mOVP` DPH operands and same T0 UV despite distinct depth vs lit programs. T0 original raw BC1 mip chains and flags match for depth/thin on each asset. Same-code no-alpha Drake's different mask and Elena's non-hair eye techniques are rejected.
* With original relocated divisor 1.0, depth KIL uses `<.99`, thin KIL uses `>.990234375`; .990234375 is deliberately not made disjoint in the offline contract. Real neighboring mask bytes can interpolate to that controlled sample. Both profiles show changing core/thin order changes that sample's colour. PPU calls separate world DepthOnly (`68EAC`, pass0) from later main Hair (`6CE24→799924`, pass1/group4); exact sorted overlapping sub-draw order inside that bucket was not reproduced.
* Six private optimized CPU tests exercise both installed inputs, depth/exact-equal/occluder/colour/alpha controls, failed provenance and unchanged off/other-engine decisions. The proto accepts only a full ordered three-command packet. Existing host `scene.rs::document_lit` emits one blend/no-write, and `pbr.rs` has distinct camera-prepass `pre_depth` and forward `msaa_depth`, not a proven shared EQUAL source. No shared hunk or partial draw; overlapping targets already have unrelated working changes. Exact evidence and narrow candidate are local. No graphics, game, media, Unity, formal P600, or Git publication.

### P636: actual DpMesh Hair dispatch bound; within-bucket order not proved

* Installed FOREGROUND_SECTION/PM_COLLECTION_2 links both exact skinned assets to genuine hair material: Drake collection EC0B0/group E6AD0 first fragment 5F260 (425 vertices/409 triangles; 9 matching fragments), Elena 175308/group 172980 first fragment D5C90 (475/379; 21 matching fragments across four groups). Local rows 0/core, 1/thin, 2/depth are authored technique indices, not sorted runtime slots.
* Original Hair 799924→7985F0@798628→72E778 is the DpMesh branch; 798644→7AE378 is a different prepared world queue. Original PPC 72F7B0..72F7E8 executed offline confirms actual request header phase1/group4 (with and without independent bit39), versus Sky phase1/group3 and phase0/group0. Native job descriptors DD1B48–DD1B78 match the installed ELF bytes for Bucketing/Gather/Shading/Spawner/Patching; Bucketing BF9580+2DC0 partitions generated 32-byte rows using shader identity, not the PAK material-row index. Those controls did not populate the original per-instance sort/draw list.
* Decisive missing witness: populated DpMesh per-fragment work and relocated shader/command destinations for the matched poses, or equivalent static proof of that producer's complete ordering key. Neither individual state commands nor a caller-chosen core/thin ordering proves their native FIFO offsets. Two identical offline manifests; the nine checked runtime paths remained byte-for-byte unchanged. No partial integration: all three commands stay off pending that evidence and an exact same-frame depth source; no game, rendering, media, Unity or Git publication.

### P637: preserve the unarmed guard's original ambient→aware pose transition

* The P277 empty-overlay fix is intact: current stock installed test passes; repeat of real PPU 2E0C14/93245C and 2E1044 is byte-identical to the earlier original result. That was the proven reason the old upper guards reverted to the bind pose. Do not redo it or extrapolate to other NPCs.
* Upper Museum #4/#5 are actual SecurityGuard records +71760/+720E0 (security-guard-fists, ambient/holstered, no flashlight). Installed ss-museum +1B33C/+1B34C request awareness 1. D68878 slot zero distinguishes requested (+54 hex) and effective (+14 hex): 1A3EE4 only requests; 21C3C0@21CDA4→21C154 queues BA0E8F3D, then 2E3A50 selects anim-npc +1CDF8. Native 2E6C58 installs A05B6C4E at phase zero, curve 2, .50s. 21D798 consumes the animation receipt before any visual fade tick; no repeat while pending or already equal. Scoped original PPU, both actual asset orientations, no game scheduler replay.
* This is a separate presentation difference. CrySirror had forced .25s and passed the changed state as the previous one, cutting immediately to the restarted clip. The original set maps both primaries to the same grd-idle-c-nw with independent old and new phases. Retain the two authored outgoing null-add layers within the four-layer cap. anim_state.rs admits the exact authored edge; adapter.rs::guard_awareness requires a live, explicit unarmed guard on its already-owned ordinary pose; player.rs::Animator::present retains the old sample and applies the exact curve. No general graph, skill/contact/knowledge publication, motion, or scene/renderer changes.
* Two genuine actor module controls match six original weight samples (16ms tick1 .003006465, tick16 .517996669, tick32 1) and preserve both clocks. Legacy count/weight, no request, no old pose, missing asset, armed state, wrong drawable/generation, duplicate request and retired actor are tested. 276 ordinary and 7 installed regressions pass, including P277, guard stop and contact lifetime. Only three Naughty Dog runtime source files updated locally, not staged/published. No game, rendering, media, Unity or P600 changes.

### P638: stable unarmed Guard awareness becomes effective only on the base graph receipt

* BCAS20097 original Museum #4/#5 spawn records (+71760/+720E0), authored `ss-museum +1B33C/+1B34C` and graph state records raw `+320/+C68/+3F8`. `227118→1A3EE4→219B04` updates requested controller +54 (hex). `21C3C0@21CDA4→21C154→2CF4C0` queues the original awareness edge; stock `2E6C58` changes the actual Animator head. Both actors still read requested/effective 1/0 after that change. Stock `21D798→2CEFA8→2E5C18/2CEC48@21D8E0` publishes 1/1, clears the ticket, and the new node's visual weight is still zero.
* Actual original `2675BC` keeps its controlled client in substate 3 before that receipt, then selects state 1, retains former 3 and stores the supplied native clock. `1EDA40` instead reads requested and keeps that meaning in the host's `npc_state`. No current CrySirror equivalent of that general client scheduler was claimed or changed. Native negatives include no live job, actual ambient-walk without an aware edge, another queued graph request, and replacement of the head before consumption. A new **same-live** request for 2 can publish current requested=2 on the already accepted aware head; not equivalent to actor recycling, and deliberately not generalized here.
* Prior host directly forced a requested state when the original event could not enter the graph. `npc.rs::Agent` now separates the first stable ambient→aware request in the verified unarmed/nonparented profile from effective stance by life and request revision. `adapter.rs::guard_awareness` holds the ambient ordinary base until the installed edge has a real bound prior and successor; following successful pose evaluation, `GuardDemeanorReceipt::from_pose` and `Stage::accept_guard_demeanor` publish once on the current actor and primary drawable. No visual-weight threshold, duplicated request, script override or stale actor can give that receipt. Original P637 clock/curve and actual previous-node samples are unchanged. No general perception, movement, weapon use, damage, or other posture-transition edits.
* Two reproducible original PPC runs, manifest SHA-256 `9426bae0f34843bc4ff1fc44dd5d7e0bffb8f5ab2132f44dfee2ff41bad907be`. Offline host tests use both genuine actor records, rig/graph and an actual VM script call; verify old immediate-force negative, weight-zero acceptance, no request/graph, busy script, wrong drawable/actor life, duplicate and kill→same-name birth. 276 ordinary and seven installed tests plus Release feature-off check passed. Private unit-test binary SHA-256 `845c92a051dac4197eef880c5042633bf9c813b8fa4fd73add6eaa1bb25152c3`. Exact two ND sources applied locally; no game execution, rendering, media, Unity, P600, or Git publication.

### P639: real Borneo Light Soldiers start their own graph on birth

* The on-disc graph distinguishes two story landmarks. Chapter 1's Flynn flashback leads to burning-tree → cattle-car → flaming-boxcar, not a Museum gameplay exit. Wreck +1FE30/+1FFA0 are the preplaced original ragdolls; +20110 is the living Soldier with the explicit `ss-train-wreck +12738` spawn. Its appearance, distinct birth and initial patrol have prior P216/218/221 evidence. Chapter 2's actual ending `movie-mus-drake-busted` leads to Chapter 3 Borneo; `dig-01-pre-approach-ingame10.pak` has no Soldier record. First original ordinary enemy script here is the early `dig-01-approach` cohort, not Museum guards or SLA.
* `tasks.bin`'s parallel `dig-approach-start-ai` runs `ss-dig` 5C03F93C at +7A8. It waits for the level, the player, and Sully (+12980), then starts 6B853F87 (+12990). The latter has the approach pair (+13230/+13240) and separate first-shipwreck cohort (+131D0/+131E0/+131F0; #4 has an independent gate). These call `script-user-funcs.bin +564→c-spawn-npc` 223708, once eligible; `+13280/+132A0` separately request the pair's patrol. Raw branch order is not an elapsed scene trace. The approach pair are the installed +32F30/+33180 Soldier spawners with distinct authored body/head recipes, not character stand-ins.
* Two byte-identical isolated original binaries/asset runs: selected live profile from `ai.bin` through 1E33E8; 200A88→2020C0 proves each real stack; 1CFC0C/1CFC6C→1B5EF0→1ED170 selects 1804C26F. Actual 2CFA38 resolves installed anim-npc +7E8/to +520C, while removing the active native profile selects FD496248/+320. Mode 0 and mode 1 installed base samples are D2C1D39E/C2B0F06C respectively; both have real additive tracks. Within each verified profile those physical idle leaves also exist under the generic idle ID, so this is an initialization/clock ownership difference, **not** evidence these actors lacked every animation, or that a rendered symptom is fixed. Manifest SHA-256 `48737a173d1b5c8f472695f1355a1e1a24b21daea422e3f97beef058d0ad7dab`.
* CrySirror `adapter.rs::soldier_birth_demeanor` previously admitted the Museum ambient-on-birth uniform only. The known real unparented Light profile/variant tuples now go through that same original-evidenced cold Actor path, not the generic already-ticking art Animator. No chapter/checkpoint or per-actor name participates in admission. Script intro/override, missing active profile, wrong rig/parent/pose and other variants keep their old boundary. The installed regression uses the real runtime spawn native, requires actual body/head sections and real base clips, checks no birth at preload, phase zero on each live life, the first animated pose, no clock restart, and same-name rebirth. Old module test fails on the first real birth; fixed test passes five installed placements across both Light profiles, including the mode-1 third authored coat/accessory section from character-variants +1A4. 276 ordinary, eight installed and Release feature-off checks passed. Private unit-test binary SHA-256 `b16f36f1d495096e1524379a101da051d06e5406f722a981c2b18ea2575ada9f`. One local ND source and this ledger; no chapter execution, rendering, media, Unity, P600, or Git publication.

### P640: Borneo ordinary scripted walking: verify one complete same-mesh route, reject the unproved crossing

- Original `ss-dig` process 71C852E5 resolves 7A640D3B/77272BE2 from defaults +9324/+9330. +13AD0/+13AE0 issue the fixed `ap-ref-sol-look-at-wreckage-1` animations 6CB29F04/26B9D567, from phase .35 with .50 fade-out. The stock 76/66 frame clips use 10 fps and 7.5/6.5 second periods. After the wait, +13AF0 posts 3A163C04 to 6B853F87, with compiled +13280/+132A0 calls to `npc-set-patrol-route` for BE69B44C/528BD112, index −1. Isolated original 2EB898+2D60F8, fed the actual layer inputs, places the late samples on resident mesh 944B00F2. This is an absolute motion proposal, not a console collision or scheduling trace. The unanimated birth mesh is a deliberate negative control.
- Isolated original 22DBC8→1CDFC0 alters the named actor's route order, not its transform, and preserves an identical key/index. With the post-animation root proposal supplied and the ordinary owner isolated, 296610→23D318 chooses A knots 1…5/B knots 1…8, Move/Continue at intermediate targets and Move/Stop at the final one. The tests supply subsequent real knot-arrival positions; they do not replay stock traversal. 23B068 accepts .9 m and rejects 1.1 m while moving. 23D9F0→23BEA4 posts only A's CE3C855F to 6B853F87; B has no authored event. After state8, 296524 clears config+BC while the lower locomotion request remains active. A's fourth column 1CDDFC91 is a separate 23BBE4 event producer, all zero in that stock table. Local witness files: `p640/endpoint.json`, `post-anim-a.json`, `post-anim-b.json`, all keyed to installed P639 manifest and the P640 original-only probes.
- Host `ss_npc.rs` legacy fallback directly overwrites the position along the spline (>4 m even from these late animation proposals; >13 m in the negative birth-state probe), shuttles, and never publishes the knot event. This is not equivalent to stock. `nav.rs::PatrolKnot::read` recognizes the known all-zero alternate column; any active or unknown column remains unsupported. `adapter.rs::Stage::set_named_patrol` only admits the unparented, originally ambient Light Soldier ordinary index −1 branch when the start projection is zero and the authored short no-wait legs all resolve on the same unparented resident mesh without portal links. `npc/patrol.rs::EntryPatrol::ordinary_one_way_order` / `npc.rs::Agent::step_entry_patrol` retire the slot-31 assignment without deleting the already-owned final Stop. Museum admission and action logic remain unchanged. No artificial link, scripted teleport, timing override, or animation substitution.
- B is the actual accepted same-mesh Stage path; test drives its compiled request from the decoded stock root through all eight real goals and stop. A is explicitly **rejected from this new path**: knot2→3 gains 1.054 m and changes mesh 944B00F2→AFC39FD3, without an authored mesh linkage in the two audited PAKs. Its actual final two knots and real CE3C855F compiled receiver are an independent controlled continuation, not a claim A crossed. A's prior runtime fallback remains unverified/non-equivalent and requires original cross-mesh/controller evidence. Wrong owner/start index, no valid start mesh, live unknown alternate event, duplicate order, no artificial B callback, and actor destruction/rebirth are tested separately. Same optimized isolated source: 276 regular and 8 original-data comparisons passed, including Museum patrol/awareness. Feature-off tests compile. No game/runtime frame, graphics, media, Unity, P600 or Git writes.

### P641: Borneo Soldier A's cross-mesh leg uses an authored traversal action; live acceptance withheld

- Installed BE69B44C knot2→3 advances from 944B00F2:59 to AFC39FD3:2 (1.0544 m uphill), confirmed by original `2BE310` with the installed lookup grids. The real `23D318→1A628C→1A5E84` emits an ordinary kind-2 movement request with +96=2 (Continue) and the unchanged knot3 target. No explicit NPC jump, world warp or direct NAV portal is in this request. The checked approach/pre-approach/dropdown PAKs include their cached mesh assets; base/world/sky PAKs add no such NAV portals.
- Original `19D2E8` initializes real action endpoints and `2B7318` publishes them to the owning polygons. In the isolated loaded NAV with the identified nearby crossing objects configured from actual installed records, the ordinary query (the original `2AD9A4` default mask; positional mode-5 lower path does not clear it as modes1/2 do) visits the real edges. `2AEF88→2AE668` returns AP5164/655FE5ED (approach 944B00F2:38, exit AFC39FD3:2) from the exact knot2 or the same route's .9 m pre-arrival root control, with two points ending at the AP approach, not knot3. Remove 5164 and it returns the distinct 5166/6CDDDE83 (face59→0); exclude class4 and the remaining valid fixture instead chooses class6 AP5149; disable all fixture crossings and the query fails. A same-mesh walk succeeds without a TAP. This is a native isolated plan with selected installed registrations, not a claim about live occupancy or the winning path in every retail frame. The two original `192968` leases accept the supplied first actor generation, reject a simultaneous second owner, accept the second after the old actor generation changes, and refuse disabled packs. Outputs are repeatable in `p641/plan-final.json`; SHA-256 24043a0c2eeca42429575b5c6077e59ea615e8a8687ce612b38e8f62442b0d78.
- Asset `ai.bin +132EC` gives both winners class4, zero extra cost, F54EF362. The actual Soldier bank, not Flynn's, supplies `anim-soldier.pak +4194D0` (hierarchy 6077142A, 10 frames at 10 fps; 0.9 s). Independent original `2EB898→2D60F8` absolute root proposals at the installed anchors start **35.14 cm** from the query approach and end **2.61 cm** from the nominal exit on these two controls. Neither is evidence that the actor may snap there. Original `2C6BC4` publishes the AP as a weak request (+600); `2CA760/2CAD00` consume actual local Body readiness and approach, and `2C9A40→192968` claims the same live actor and selects its real animation bank before handoff. The still-unproved link is the actual actor-bound lower-body approach/alignment and subsequent graph/physical landing + route-resume acknowledgement on this Soldier; neither planner success nor the clip's last raw key is that acknowledgement.
- Exact host discrepancy remains: `Stage::set_named_patrol` deliberately permits only P640's complete same-mesh resident route; `Stage::scripted_nav_crossing` gates this class4 family to the audited Flynn context, and `Stage::step_scripted_crossings` services other `Order::Traverse` requests, not this patrol/controller lifetime. Keep P640 and its explicit refusal. No hardcoded link, generic Flynn dispatch, fake landing, production code, game run, render, media, Unity, P600 or Git writes in P641.

### P642: Borneo ordinary Soldier art is bound; the installed packed-normal channel was wrong

- Two actual `dig-01-approach` placements: 7A640D3B (+32F30, head-light-ver3) and 77272BE2 (+33180, head-light-ver1). Installed `ss-dig` +13230/+13240 and registered `sol-light-pistol-01` (`spawn-character.bin` +1A0, `character-variants.bin` +16C; original costume resolver 10B858→10B460) attach `sol-body-med-01` plus `sol-head-03/05` to rig 6077142A. The raw spawner's `npc-normal-base` is a rig/base registration, not the model choice for either stock configuration. Body section +17810→PM +17930 has five fragments; head sections +77A80/+77B40→PM +77E60/+77F78 have five face fragments and one shared opaque scalp fragment apiece. Additional body LOD row +17958 also has the same material.
- Exact original shader bindings, not sampler-table ordering or names: color FP0/8 reads T1 at table slot 2 (material row +12), and normal FP3 reads T0 at slot 0. Body 730F6A2D/2F15EEF3; head03 E0C81069/AA689F12; head05 984005C8/EB6C837B; shared scalp 5BF60E26/BFE0F81C. The color list's other slots can contain 633B9869, an unused missing-texture asset. Original `757BB0` run on actual installed pass records yields EQUAL/no-write/no-blend for color 0/8, LEQUAL/write/no-blend for 3, and masked-off color for the depth-only 1/2. This scalp isn't the hair-transparency path of P635/636. Real bare fallback `npc-normal-base` PM +A3E30 uses another shader, flat 4×4 T1 7A15A795, and no normal.
- Exact remaining mismatch in these materials: identical relocated FP3 content (body code +157E0, heads +6BA80, no constant relocs, 0x170 bytes, FNV1a 0940FE3D43F7D16B) writes H0.xy from T0, decodes XY, and reconstructs positive Z before the tangent transform. Host `scene.rs::document_lit` used XYZ from RGB for non-DXT5. `rsx.rs::actor_bc1_rg_normal` authenticates the exact category-3 program and real texture binding; `mesh.rs::material` carries it only on the matching actor-light material family; `scene.rs::document_lit` selects the original T0 and existing RG normal decoder only on a skinned single-face BC1 texture. The color/art and existing shared WGSL, Unity and general RGB/AG paths are unchanged.
- Installed offline regression drives both spawners through the normal recipe→package→section→rig→document path; each bound image equals its original VRAM texels. Suppressing just the new exact binding reproduces the old RGB decode with identical color data. Wrong program bytes and the actual bare rig material are rejected. Measured max error in the **untransformed tangent Z component** vs the old RGB decoding: 1.0397 body, .5603 head03, .7213 head05, .2580 scalp, over decoded source mip-0 texels; this is not a framebuffer delta. Same optimized isolated source: 276 regular + 9 installed tests passed (includes P639/640, Museum, Shambhala body/head, ragdoll, original hair transparency); a feature-off test check compiled. Original replay and verification artifacts: `p642/material-state.log`, `build.log`, `focus.log`, `feature-off.log`.
- Local ND-only correction; full native TBN precision/upload, screen diffuse/ambient/AO producer parity and the user's original snowy scene remain unverified. This does not establish the cause of its appearance, and no gameplay/rendering/media/Unity/commit/push or P600/P641 changes were made.

### P643: retail Soldier screen AO comes from a different producer; no substitute opt-in

- Bound scope: the two actual P642 Borneo actors, shared `w-beard-1a` and real `head-d/head-f` material records. In the installed color FP0/FP8, the material-local T0 is `AmbientOcclusionSampler` (global index 28 → FB2880/FB2884), **not** the T0 normal of category 3 or the eye's T13. FP0 +0040/+0070 computes screen UV; +01C0 writes only the red sample, +0200 then gates the extracted directional term; +0260/+0280 gates ambient and combines the extracted term; +0290 adds the separately shadowed sun. T1 albedo follows at +02A0/+02B0. From 144 isolated retail-byte instruction-prefix controls, AO red 0/.25/1 changes those two contributions, G/B/A variation is inert, and the sun term is invariant. In the FP0 combined control the pre-albedo RGB is (.0625,.125,.25), (.25,.21875,.296875), (.8125,.5,.4375). FP8 has an additional light contribution relative to FP0 under the controlled T13 RGB input; do not call the two complete lighting programs equivalent. No posed or rendered pixel was sampled.
- Original PPU schedule in `6C360`: initial downsample 6C5BC→75D434; 6C644→75D218 copies or prepares depth/normal inputs (shader path binds RT127; the copy branch also targets the corresponding physical source). With E9B642 on, 6D4A4→7229D8→722208 places the physical output of RT128 in job params +16, and 72291C/721B4C→739DD4 submit its tiles before 6C9D4; job builders read RT127 physical storage. The original AmbientOcclusion SPU blob is present byte-for-byte in this ELF at file +BD1D00, size 5420 hex, SHA-256 22bc6237f61d9592ebb2c4a4913fcB19ea67507d298c8bf3a822e19c34b2b2b1 (case immaterial). Static order is command submission, not a captured hardware-completion fence.
- `75FA58` follows the separate `77DBB4` screen-light publication; it publishes RT128 color0 when enabled or separately white-cleared RT129 color0 when disabled, under the same AO registry index. Isolated original `75FA58→78BA80` early-null path and `789EFC→789A00` bind reproduced on/off, resident replacement, and either selected descriptor absent while the other stays resident. The absent source does not borrow the other buffer. Intercepted clear commands pass [129] enabled, [128,129] disabled, with final color FFFFFFFF/mask F0; no actual rendering. This does not establish whether a particular retail Borneo frame enabled the setting.
- Host contrast: ND `adapter.rs` scene environment does not submit this depth-copy/SPU AO owner. Shared `pbr.rs::ensure_targets` (RGBA8 full-size) and the SSAO/blur pass feed host frame binding 7 from `t.ao` or optional ray-traced `rt_ao`. `ssao.wgsl` instead operates on host `pre_depth` and `normal` with a 16-point hemisphere and 4×4 depth-aware blur; `pbr.wgsl` reads by integer pixel and routes the result into its own ambient/IBL terms, not the installed Soldier's separated extracted-light term. Host values are not an authenticated RT128 or native neutral RT129 publication. No constant remap, multiplication-only workaround, or source/runtime edit: missing boundaries are an equivalent same-view depth source, the actual AO output/fallback owner and submission/completion, and a scoped Soldier receiver. Independent of eye LOG, title fog and P642 decode. Original layouts/kernel not promoted to general SSAO parity. Artifacts `p643/order.log`, `native_ao.json`, `fp_ao.json`; no game, media, GPU, Unity, P600/P641, Git staging/commit/push.

### P644: original title DOF already present; sampled left statue is in focus

- Actual title assets, not a video inference. Main menu PPU `98478` loads the real TOC string menu-temple (AF7A98); `98634` resolves fixed CameraControlFixed (AF7AC0), then `343860→34374C` binds a furnished transform with no parent/target process. The installed menu-camera-1 record at `menu-temple-ingame10.pak +3150` is named ProcessMenuCamera (738BF818), unparented, with FOV 75° horizontal / 46.6921° vertical. Its eye is within all six installed planes of regionshape-4004 +BC70 (closest boundary 16.61m inside); original entry +BF50 is type 4, setting C26C65C1, the title record in `render-settings.bin +58AC0`. The boot table is not this fixed camera. The gold sculpture's selected parts are the static world mesh 0 / instance 0, not a SimpleActor animation track.
- Re-executed exact ordinary/manual DOF configuration: retail constructor `C93C4/C93C8` defaults +97/+98 both on, and the separate +120 SPU-post eligibility defaults on. Stock `783538..78382C` reads the actual title record and writes slopes −.47668764/.05 with offsets 1.95337522/−.5, caps 1/.55, and the nine authored weights 1/9…1. Normal and manual disable gates individually zero the caps without erasing slopes; radius 0 is not the gate. Thus [4.09781,10]m is the stock zero-defocus interval, near 2.0→4.09781m fades from 1→0, far 10→21m ramps to .55. Repeated private PPU fixture is byte-identical. The `69AB0` SPU-eligible and RSX fallback paths are still distinct; no forced claim for a particular live frame.
- Geometry-only raycast from the raw fixed spawner and real triangles, no picture: eight on the left `tmp-face-gold/02` surface are 5.07169–5.33084m; the identified swirls at 8.68236m are in focus too. All nine evaluate to zero under the original coefficients. Eave at 11.68478m yields .08424; the farther bronze surface at 17.51216m yields .37561. Original SPU PostProcessing bytes (registered C19500, not the misleading extracted filename) use `782380`'s 384-byte bank plus RT137 full-size and RT138 half-size input tiles. Local SPU kernel +1380 from those exact bytes, on controlled flat impulses supplied at the measured strengths, keeps a single texel at zero/.08424 and spreads to 7×7 at .37561. This proves a nontrivial authored focus profile, not cross-depth silhouette coverage or the actual RSX framebuffer.
- Host `render_settings.rs::read` and `adapter.rs::level_environment` already publish the same title settings into `depth_of_field`; the installed `installed_temple_uses_placed_lighting_in_render_primitives` module test revalidated the settings and complete fixed camera path. Shared `pbr.rs` applies its two HDR depth-of-field passes on `pre_depth` before tonemap/HUD. The native tiled depth/foreground ownership and resolve are not fully reproduced by this check. Existing bloom and title particle/lighting defects are independent.
- Separate motion check: original category169 FP154 (RT11 BA reprojection) with equal current/prior controlled views yields zero velocity across the exercised depth/stencil controls; moving only the prior view creates a nonzero B. General engine motion stages being present does not add motion to the same fixed camera and static mesh in a settled title frame. Boot/cut history, animated birds/cloth and the actual referenced output filter/AA/resample remain unknown; those are not evidence to add global blur. No code change, actual playback, rendering, media, Unity/Git, P600 or frozen-path changes. Artifacts `p644/{camera.json,native_dof.json,actual-title-depth.json,far-depth-controls.log,motion-controls.json,host-title.log}`.

### P645: original title authors a real bloom; internal HDR is not HDR display output

- Scope is the installed menu-temple fixed view and its actual C26C65C1 region bank at render-settings.bin+58AC0 (asset and containing planes in P644), not a global option name or video brightness. Shared native area storage EB00F0 is read by both the per-frame world path and the original exposure/post job. Native 7BAF44→7BB020 writes exposure-manager+344 from the area's +4BC (manual .052340 EV → 1.03694546), independent of two meter inputs. Native 78326C→783314 emits title bank +168..200 = (0,.374,0,.25,0,1.4,1,0,1.2). The authored threshold +5A0 is 0; pre-glow +500=1.70 is multiplied by the actual constructor +132=.22, and post-glow +504=1.0 is independent. Gaussian radius 8 / falloff .2. Holding exposure and focus inputs fixed, zeroing +500 or +504 at the respective stage removes the spatial excess. Changing +5A0 alone to .1 gates gray .03/.08 without altering admitted (10,3,1) in these controls. These are isolated CPU calls, not edits to shipped values or proof of a live frame.
- Branch qualification: original 700E8→69AB0; isolated original 6FDEC→6FE14 writes its view veto from genuine context fields +92/+120. Constructor post enabled and neutral ordinary-world context reaches 69ED4 (after independent distortion); turning off only the SPU post byte, enabling context+28, forcing mode9, setting E1C6F1, or producing either view veto goes to 77E370 instead. Original selector ran with marker/RSX boundaries intercepted. This establishes the viable ordinary title-settings route, not all live frame flags, their exact completion, nor that the fallback omits bloom.
- Flow/types: 69ED4→93C300 byte copies RT5→RT137 with 2×width four-byte units; 791C24→78F218 declares RT137 format 0xB, four floating-point half channels, and 781788 consumes its 8-byte texels. Native BrightPass C23C00 reads RGB and fourth lane separately: at fixed (10,3,1), A 1→0 leaves bright RGB (.9090004,.1713505,.0342002) unchanged while its A drops .0342002→1.631e−8; the separate half-size scene retains each uniform RGBA input. The packed eighth-size glow floor is 0x068D, not zero. One real BrightPass peak texel in Bloom C25380 changes 241 low-resolution pixels in a 17×17 footprint against the native floor, before tone or DOF. Center red .00631332, adjacent .00590515, distant .000099957. Zero pre-glow or global intensity removes the source excess; zero post-glow leaves the source peak intact but gives zero changed texels after the original Bloom. The spatial halo is distinct from focus blur, motion blur, shafts or turning exposure up.
- Receiver: separated low glow goes through 4:1 Upsample into half RGB, not an opacity against the full frame; later post consumes half reconstruction weight A and separately **full A for depth**. Native PostProcessing C0 uses the actual title filmic bank and 8192-entry default display LUT and returns packed 8-bit RGB (controlled (10,3,1)→00F5CC78); the PPU post bank +16 addresses manager+4FDC / RT141 (791F00 declares 0x8 A8R8G8B8). Exact descriptor factory 941130 returned 0x14B for half input and 0x148 for the packed target. Thus the checked output is filmic 8-bit, not evidence of HDR monitor output. No live framebuffer or console display-negotiation capture.
- Host contrast: ND render_settings.rs::read / adapter.rs::level_environment installs manual exposure, filmic curve and separate DOF but does not publish the native bright-bank fields or an ND glow producer. pbr.rs uses a real RGBA16F scene, generic 13-tap reductions / tent upsample, RGB-only Karis first mip (bloom.wgsl), and default .04 mix (view.rs::bloom and tonemap.wgsl). Host bloom is present, not equivalent. The original-stage shaders are used in isolated tests, not joined by the title renderer. Remaining boundary is a completed same-view full RGBA/depth plus authored low glow and reconstructed half-A merge; the generic resolved RGBA/alpha is not interchangeable. Installed CPU menu regression passed; no runtime/source threshold/exposure/render changes. Artifacts p645/{native-title-glow.json,author-brightpass.json,spatial-title.json,tonemap.log,host-title.log}. No game or rendering, media, Unity, Git write, P600/P641 or reopened frozen paths.

### P646: Chloe's authored Warzone handoff must wait for the actual script-owner receipt

- Found the original sequence inside ss-warzone state-script 4C4BC538, not simply “follow the player.” A real BEGIN group (+124FC, track +1CB3C) requests bind +41AB0; its next operation at +41AF8 requests the bound cover frame CA121E39 (installed scripted-action-pack-cover-2, war-4-highrise-ingame10 +4F430). Later the BEGIN at +1CB90 uses the separate cover animation, +41CB0 NotBusy, then +41CD4 still waits for 5928354F. An independent track sends that signal (+41E0C). Only the next state begins +41E90 unbind → +41EBC zone mode 2 → +41EE8 radius 11. Do not interpret NotBusy/animation end as signal or an immediate request to follow.
- The two installed concrete Chloe instances used are highrise #1 F57F1AFD (+55FE0) and stairwell #2 227A870B (+6E30), not both assigned the same active role in one scene. Both use the Chloe 3C5648DD constructor profile and ai.bin +5FA0 mask 6C80005006. Original 1E2968→1DDD08 resolves role 3F334972 by concrete registered class and live weak generation (first of two valid chosen, stale first chooses second, both stale chooses none in isolation). Class D664D8 has the same 1B0E20 gate. With real 2275E8 and an original-ABI SSC argument frame, 299FAC retires the old +164 receipt and 153618 writes suspended status 1; the fresh +212 is not delivered at admission. Original 1CE474→1CAB78 considers granted slot 1 (264768 with actual player victim-state flag) before slot 2 (298F04), and actual 299C88 publishes the same owner's new receipt on selection. Disabled/occupied body and stale group are non-receipts; already selected can acknowledge immediately. Fixture stubs only unneeded diagnostics/pose boundaries, not the scheduler, actual tracker, or message emission.
- Concrete hosted discrepancy: adapter.rs::Stage::audited_bind_controller previously omitted Chloe, so World::request_npc_script_bind used the legacy immediate owner and already ran the following original cover request on the admission visit. Local change admits only the authenticated unparented Chloe class/archetype/mask with one live resolved role under existing controller-ownership checks; it reuses the existing tick/receipt path. Additional live Chloe ordering remains unsupported by this lane; no named-task/coordinate override, no forced movement, no tweak of zone or speed, and no P600/P641 change.
- Offline red/green on the same real bind + cover BEGIN tail for both actor alternatives: before, both reached the next native too soon ([true,true] vs [false,false]); after, neither goes early, a zero NPC tick or role rebind does not release it, and its own dispatcher releases exactly once without writing actor position. Cover storage deliberately absent in this test so invocation is directly observable as the real native's missing-frame negative, not a fabricated path or claim that cover arrival has been restored. 276 regular + 7 chosen installed CPU tests passed, feature-off test compilation passed. Artifacts p646/{script.txt,warzone-assets.json,native-chloe.json,final-red.log,green-cpu.log,regular.log,feature-off.log,source.diff}.
- This closes script-bind ordering, not the animation before NotBusy, cover traversal/physical completion, exact post-signal zone/AI state, or the user's live symptom. No game, level replay, renderer, media, Unity, Git staging/commit/push, or unrelated state edits.

### P647: Chloe's Warzone release signal was skipped because an SSC argument was read as a frame pointer

- Corrected the P646 signal boundary without adding/forging a signal. In BCAS20097 ss-warzone state-script 4C4BC538, the event named 48127A5C in state 5CC8C5EC is **entry** to 6333DA76, not a bypass to release: +12514 waits for script var 9E793B2D=1 before +41C68 go. The previous completed BEGIN writes the var at +41BA8. BEGIN +12520 has three tracks. The receiver at +1CB90 requests a scripted cover animation, waits for its separate +41CB0 NotBusy receipt, then waits at +41CD4 for 5928354F. The only emitting occurrence in ss-warzone is +41E0C, in its sibling +1CBC0 after the authored +41D84 wait-frames(26) and the synchronous +41DDC native call. It is not a timer-generated signal, a physical/actor completion, or a broadcast. The successor at +41CF8 enters state 48127A5C (the same StringId used for an earlier event, a distinct namespace) where +41E90 unbind, +41EBC zone mode 2, +41EE8 radius 11, and +41F10 go to B4E4034E are actually scripted.
- Original receipts run in the same track-group process lifetime: 7D6914 produces a separate timer queue item (native zero-origin probe, first due sample 261 at 300Hz); timer only unblocks its own track. Actual 7D6D38 → 7D4078 → 7D94F8 locally queues 5928354F; 7D9E88 → 7DB738 wakes only the matching live group; 7D617C → 7DA8C0 permits a late receiver in the same invocation. Reusing the same group memory after reinitialization or dispatching from a different group doesn't wake it. No dependence on which of NotBusy and the authored signal arrives first. The offline PPU probe supplies the local clock and diagnostic/timer string namespace stub, not any producer or gate.
- Scope of the fix: ss_npc.rs::Ctx::npc_native2, original 223960. Original arguments are source BoundFrame, destination BoundFrame and optional symbol. The stock highrise setup resolves real positions at war-4-highrise-ingame10 +45A70/+45A00 and passes literal 28FADE7A as the third argument. Old host incorrectly calls vec3(a[1]) and vec3(a[2]); the symbol at a[2] is not a script address. Real VM error “script address 0x28fade7a is not mapped” aborts the remainder of that track, so the other track hangs on the real signal even after NotBusy. The minimal local fix consumes a[0]/a[1], permits the native's two/doubly non-null frame contract, doesn't dereference the optional symbol, and returns 0 non-suspending like the original. The optional profile remains unsupported by the existing world action service; the downstream action/effects/AI/physics and all timing/signal code are untouched.
- Original-function positive authored 3-arg and generic 2-arg controls reached the world-service call boundary once with the same original frame parameters; absent/null source or destination reached it zero times; all returned 0 without suspension. The isolated probe never executes the world action. Hosted same installed bytecode red/green reproduces the exact old VM error, then verifies one command admission with both proper frames, that only the real sibling can release the receiver and both arrival orders work, that old/global/other-group events don't bypass, new same-state initiation still waits, and release writes mode 2/radius 11 without writing actor position. 276 regular + 6 relevant installed CPU tests and feature-off compilation passed. Artifacts p647/{script.json,warzone-assets.json,native-frame-abi.log,native-signal.log,host-same-test-red.log,host-green.log,runtime.diff,test.diff}.
- This verifies the original script's release gate and one exact blocker, not physical cover completion, actual cover pose, the subsequent live follow controller, a scene or user visual symptom. No game/level execution, renderer, media, Unity, Git staging/commit/push, P600, P641, or HDR work.

### P648: Chloe's cover animation request is not a separate world effect

- Scope and authorship: the single installed SSC call found in dc1 state-script bodies is ss-warzone +41C8C (state 6333DA76, BEGIN +12520, track +1CB90, exact one arg 3F334972, Chloe). It is **not** preceding +41AF8/22B278 cover navigation, nor sibling +41DDC/223960 whose return allows +41E0C to signal. Two installed Chloe spawners (highrise +55FE0/F57F1AFD and stairwell +6E30/227A870B) give alternate actual class/role samples, not two independent authored call sites.
- Native 22B118 uses 1E2968 NPC weak lifetime resolution, Chloe vtable D664D8 +150 → 1A5858. Body +448 must be exactly 2, and 193320 must resolve Body +440 via the occupied cover-registry slot and exact handle generation at object +8. Insufficient mode or invalid/retired cover does not fall back to a nearby cover or another actor. Only then does 208A08 receive that relocated cover object's +32 BoundFrame and the same actor's Base animator; 2E4B5C replaces the reference slots with the 80-byte frame, 2CF4C0 submits 3752CAF3, and 2E5280 tests current graph event capability. The wrapper returns zero without yielding for both admitted and rejected cases. It does not resolve the Player or invoke the world effect service.
- Installed anim-npc.bin transitions +FA7C/+FD10/+FFC8/+10300 give distinct stand/low left/right receiver states for 3752CAF3 (each 0.4s, flag 0x80 and its own predicates). Measured the unchanged original 22B118, 1A5858, 193320, Base binding, queue and event-capability read in isolated PPC: first valid owner with the real stand-left group and stale first/fresh second with the real low-right group receive their own 80-byte frame/reference and event, not the other receiver. Mode 1, wrong/retired cover generation and both old actor registrations reject. An otherwise valid reference with no matching graph event still queues a request but the original capability predicate is false. These fixtures explicitly supply current cover handles and two stock reference transforms; they don't establish which actual cover object the level AI will select or prove a pose started.
- Host ss_npc.rs::Ctx::npc_native2 grouped this animation-only call with unrelated world-effect dispatch, so simply having Player and Chloe locators queues a spurious effect even without any valid cover. Same installed +41C8C against Stage reproduced 1 wrong effect where the original issues none; after splitting that matched native, both real Chloe identities dispatch zero with and without a Player locator and absent owner rejects. A real actor lacking the unported cover-to-Base producer is logged by the VM as an unsupported command, not a successful pose. Existing Order::Cover only follows points and clears the order, not publishing any proved same-incarnation Body+448/+440/cover frame/Animator owner. No lookup or synthetic workaround replaces it. P647's independently authored event still runs. No NPC pose, world-effect consumer, cover travel or following logic was changed.
- Verification: 276 regular plus 7 focused installed CPU tests, including P646/P647 and the actual Warzone NotBusy/request gates, passed. No-runtime compiles. Raw/isolated evidence: p648/{installed-calls.log,source.json,graph.json,native-cover-action.py,native.log,host-red.log,host-green.log,runtime.diff,test.diff}. No gameplay, rendering, media, Unity, Git writes, P600/P641, or HDR scope.

### P649: the Warzone cover movement wait is not a cover-occupancy receipt

- Installed BCAS20097 ss-warzone +41AF8, state 5CC8C5EC, resolves Chloe and a required BoundFrame at the highrise locator CA121E39 (scripted-action-pack-cover-2, war-4-highrise-ingame10.pak +4F430); the optional target is absent. The locator is not itself a cover handle. Native 22B278 resolves the live actor's ScriptSkill, 29A538 → 299B24 copies the 80-byte frame to +48, displaces any prior +164 receipt and binds this wait to the same actor's command/track. 29D030 case 4 → 29B538 selects from registered mesh-local objects via 2C0334 → 2BD048, or the native registry search 194AF8 when no mesh resolves. Candidates are tested by 193104 and ranked with 192614; it is not an authored hash → fixed corner map. 29B0E0 → 7BF860 can retire the request on failure; a resumed waiter does not prove occupancy.
- Body submission is separate: 29B538 → 1A6128 → 1A5E18 → 2CCBF0 carries the selected registry key into pending Body +88 (+84 type 4, +96 mode 2, +268 pending). It is not yet the current +440/+448. Native 2CC708 → 2CC628 → 2CBAB0 forms a clearance-dependent navigation goal. The active approach copies a live key to +440 and 2C9A40 writes +448=1 only on successful 192968 reservation (cover +112/+116 weak actor and exact generation). For ordinary Body case 4, 2C89E0 reads the projected remaining gap from its actual pose/goal and in the +580≤1 branch rechecks 193104. The near/eligible branch invokes 2C4528 (+448=2); a foreign active reservation diverts to 2C7FE0. There are also explicitly separate clock/mode and alternate controller branches, so these checks are not a universal distance rule. 2C7FE0 releases through the cover virtual and clears the mode; callers 2C93B8/2C9258/2C9DCC clear the handle. Deactivation 193A08 invalidates lookup even before body cleanup. P648's later 1A5858 requires both mode 2 and a currently resolvable +440; the two ScriptSkill and Body lifetimes are not interchangeable.
- Offline evidence: two actual highrise FEATURE_DB_2 rows #241/+8F4F0 and #240/+8F4BC produce original kinds 3 and 2 via 197F10. Both were constructed through 1968E8 and allocated natively. Conditional explicit 193A90 activation distinguishes allocated-but-unpublished from live; exact 192968/191BAC rejects another current actor, permits reacquisition after claimant generation changes, and retirement invalidates the old read with Body still mode 2. An independent direct call of the unchanged 2C89E0 branch for each installed row, with body basis/root/clock explicitly supplied as controls, reaches abandon 2C7FE0 for the same near point with a different live owner, stays mode 1 for the current owner at 4m along the control basis, and reaches native 2C4528 for the current owner at zero gap. The latter writer then sets mode 2 and 1A5858 resolves the exact instance. Probe supplies activation and the arrival inputs; it does not show which candidate the actual highrise controller selects, its real approach trajectory, or an accepted graph/pose. Nearby geometry does not answer those questions. Raw evidence p649/{corners.py,corners.json,native-lease.py,native-lease.log,native-arrival-control.py,native-arrival-control.log}.
- Concrete host gap: adapter.rs:7389 publishes geometry-only Cover values (nav.rs:738), adapter.rs::Stage::scripted_npc_cover (:5018) collapses selection to a world point, ss_npc.rs::Ctx::npc_native2 (:718) writes Order::Cover with a point path (including a straight-point fallback) and Wait::Npc(who); ss.rs:1665 only checks whether that actor currently has an order. npc.rs::Agent::step's Order::Cover arm (:1008) clears the order after following the points. There is no same-generation registered cover instance/selected lease, projected arrival/abort owner, or cover BoundFrame for P648's animation to consume. This step changes no runtime code and leaves P648's unrelated fake effect removed. ND source is byte-identical to the P648 verified snapshot. No whole scene/game, render, media, Unity, Git writes, P600/P641 or HDR work.

### P650: Warzone cover selection has a provable authored query but no proven resident winner

- SSC ss-warzone +41AE4 calls get-spawner-locator(CA121E39, 0000FFFF), then +41AF8 uses that frame as arg1 (no threat). In the installed highrise package the unique matching class-zero spawner is +4F430, with no parent reference +0x40. Original 7FA3C → 29CCC → 29B6C on the relocated installed record returns (−97.653, 1.228, −100.380), not Chloe's live root or a cover-instance identity. Same asset's 15 serialized NAV meshes, loaded alone into an offline resident table, produce E5A047F0 (NAV_MESH_1 +941B0), face 14, at y=1.389842 via the unchanged 2BB7C0 path; 29B538 → 2C0334 actually supplies that mesh to 2BD048. The face projection does not move the search anchor upward: its first 2BD048 call still uses y=1.228. This is a static resident-cohort test, not all live Warzone residents. The alternative stairwell marker D438C214 does not supply this opcode argument and has a parent reference; the cohorts are not interchangeable.
- Verified the first 2BD048 call uses radius 2, vertical parameter 2, limit 100, mask 1 for ordinary cover. The exact PPU loop uses radii 2/4/6/8/10 when no eligible result (increment 2, stop at ≥11); stop at the first scan with an accepted object. 2BD048 → 2BC838 returns a cohort of nearby polygons, 2B76BC walks those live poly+60→cover+124 lists, filters cover+136 disabled bit and type, and uses 192B94 for preliminary range. 29B538 then calls 193104 for class/ownership eligibility, uses 192614(0) for each surviving object's rank position, and only replaces the incumbent on strictly shorter distance. It forwards the specific surviving registered object to 1A6128. A negative controlled empty **resident mesh table** (not empty cover on a resident mesh) instead reaches 194AF8 and requests ordinary registry type AC710200. Neither a geometric hit for the anchor nor an empty per-poly object list permits replacing the real registry query with global nearest geometry.
- Highrise raw mask geometry has 618 rows; #241/+8F4F0 and #240/+8F4BC alone are within 2m of the **raw point metric**, at ~0.102 and 0.619m. The alternate highrise-low has 446 raw rows and no NAV; its nearest raw corner is ~3.322m, but co-residency is not shown. These raw ranks deliberately do not substitute for 192B94/192614, active supporting-face registration or the runtime lease, and P649's two controlled objects were not re-tested as winners.
- Concrete missing source: each actual candidate's successful native registration 1926A0 (B603C plus three support/navigation checks) → 192000 → 2B7318 (same selected mesh/poly's ordered live list) / 193A90 (active exact-generation registry), followed by +112/+116 and +136 at actual +41AF8. The pure PAK has no serialized live poly+60 list for face 14; the bounded full-list offline call was not verified beyond the first query/polygon selector boundary and is not reported as an original failure or an empty stock registry. Host adapter.rs:2392/:5018 and :7389 rank raw Cover geometry without these producer facts, then ss_npc.rs:718 and npc.rs:1008 consume only points. Propagating an inferred raw-row ID would not identify the actual selected instance and has no verified consumer. No runtime change, default alteration, resumed game, render/media, Unity, Git write, P600/P641, or HDR. Evidence p650/{inventory.py,inventory.json,native-query.py,native-query.log}; ND sources byte-identical to the verified P648 snapshot.

### P651: the steady injured prologue hang already submits and skins the authored finger channels

- Scope: one BCAS20097 prologue configuration, braced steady ledge-grab, original walk-hurt movement index 14 and stance input 0. This is not the earlier pipe-entry overlap or Chapter 25 standing idle. The actual anim-player.bin +9890 state (2113723F) carries selector +20DF4. Original 2E265C stopped at 2E86D0 resolves BA145DE1 for 14, versus 5B377B87 for movement 0 with the same stance. The former is ledge-grab-idle-hurt (anim-proto-hurt.pak ANIM +96858, CD +C340, 82 keys at 10Hz, hierarchy EF94465D of proto.pak); the latter is the separate ordinary ledge-grab-base leaf, not a stand-in for an injured animation.
- New isolated verification of the original second controller: 57C400 constructs Player+19A4; 51E430→6215FC, with 527EB8 reading this active main state's +40 record (+20CC8), requests ledge-grab-hands (9D4F674B), operation 4, phase 0, 0.1s pose/motion fades for an empty/different hand state, and does not resend for the same accepted state. 2D36D8 sorts 2EAA36BC before 7339D08C for these already-active controls. 2D47D8 emits the real group0 decode/ordinary blend; original 93245C gives both clips all 32 finger indices, only the main clip the wrists. Replayed that emitted order on isolated original IceAnimation 7540 with per-source markers: with both controls fully weighted, the main hurt clip owns 32/32 finger joints and 2/2 wrists, the hand layer owns zero of those fingers. This verifies ownership, not all original angle values. The reviewed grip branches read wrist poses (678EE8→66E9F0→50C4A8); none of these results demonstrates a procedural finger override.
- CPU-only host comparison: production player_rig plus original authored hierarchy and Controller::begin_after_script/step submit a single full-weight ledge-grab-idle-hurt leaf (natural module clock 0.528s in the fixture). A separate exact matched frame-16 sample (1.6s) runs through scene::animation_library → by-name retarget onto separately imported hero-dirty-beatup model → local pose → skin palettes. All 32 finger rotation channels retain the authored identity and decoded key; the selected native-reference l_indexa quaternion matches, and the pre-existing installed reference test still confirms that key and six arm/wrist keys. At frame 16, 30 of 32 fingers differ from their bind rotations by >1°, maximum 73.24°. Keeping the rest of the animated body identical but replacing only the finger rotations with bind values changes weighted vertex positions by up to 61.97mm on the left and 58.80mm on the right. This is a controlled bind-versus-animated CPU comparison, not onscreen error, console palette parity, or a full traversal. The new scratch module and existing native key regression passed.
- Host really lacks generic authored 2EAA36BC dispatch (anim_state.rs state-extra, player.rs main layer submission), as proven by the earlier system audit; it cannot explain a bind hand in this single fully weighted injured sample, so no runtime patch and no blanket overlay. The ordinary movement-0 selector is a distinct, real positive candidate for a subsequent separately authorized shared fix: prior original mask arbitration assigns its fingers to the hand controller. The user-observed hand moment still needs identification within the original transition/pose and, if applicable, published later owners; it cannot be attributed to this steady clip based on appearance. Artifacts p651/{native-hang-selector.py,native-hang-selector.log,native-hand.py,native-hand.log,native-spu-ownership.py,native-spu-ownership.log,host-wave.rs,host.log,known-native-key-regression.log}. Canonical ND source byte-identical to the P648 snapshot; no game, rendering, media, Unity, Git writes, P600/P641/P650 or HDR.

### P652: restore the ordinary braced ledge's authored hand slot, not an injured grip override

- Retail scope and scheduling: BCAS20097 51E430@51E6F8 → player+19A4 vtable+10 = 6215FC. At this boundary 527EB8 reads the active 7339D08C main graph state +40, or original default entry 3534AA56; record type 5F32C12E +0C is a state ID, not a clip/actor name. Actual +9890 ledge-grab uses +20CC8 → 9D4F674B. The same hierarchy EF94465D/bank 27E57F43 in proto.pak contains the one-key ledge-grab-hands ANIM +7E56D0 and 101-key/10 Hz idle-hands +7E5550, used by the distinct default and idle states. The ordinary movement0/braced main output 5B377B87 leaves all 36 palm/finger/prop-joint rows 27–62 to the lower slot; both wrists 25/26 remain main. The unrelated movement14 injured BA145DE1 owns those lower joints itself.
- Isolated original executable: 62135C acquires priority0 below priority3, controller ramp .20s. The real cold 6215FC wrapper queues two identical starting states; before 2E7FC8 no hand decode, after first update both states evaluate the same keys, so a single sampled pose is equivalent. The first controller seeds the lower joints even when its outer ramp is .08. With distinct current states, 2E7FC8→2E6C58 accepts the .10s linear fade; 2D47D8's actual operation-7 weights with 16ms steps are .16/.32/.48/.64/.80/.96 then the old node is gone on update 7. This was measured under idle→ordinary hang, independent default→ordinary hang, released to idle and cold already at each state. Repeat doesn't resend, a distinct same-named model/controller cannot touch this queue, and old/new shifts are separate from the outer .20s. Main pose at the hand-component boundary is controlled with its installed state and selection, not a complete PS3 player update replay.
- Verified host difference and fix: the main player set_animation had no lower submitter, so all 32 finger rotations were the actual model's bind pose in the ordinary base clip. Reusing shared blend_layers would be inaccurate: matching real decoded-key inputs and original PPU operations through retail IceAnimation 7540 use spherical quaternion interpolation (up to ~3.30° difference from the host generic normalized-linear blend). anim_state.rs::StateTable::player_hand_target parses the actual +40/default and verifies the allowed authored direct leaves; adapter/player_hands.rs::{Rig::from_clips,Playback::advance,Rig::present} validates the installed channel masks, advances the owning player's accepted states and computes their local slerp. adapter.rs publishes those 36 node values only on the real controlled primary entity with exact weak generations and full-weight, nonadditive ordinary movement0 braced ledge-grab-base. It uses the existing instance AnimationState::nodes skin consumer, not a shared renderer/asset change or a gameplay layer/root. A partial/other/wounded main, script/directed ownership, retired components and unaudited overlapping tails do not receive it; an unmodeled old head is not invented. The measured lane and the older pipe-support contracts stay independent.
- Verification: CPU installed_p652_ordinary_braced_hand_slot uses the real installed graph, continue-player-climb-1 spawner, paired authored clip keys and Drake mesh. The applied local pose preserves the main wrists and all non-hand transforms, changes 30/32 finger rotations by >1° relative to bind, and moves matching installed skin vertices by up to 62.01mm left / 58.86mm right with everything else held fixed. Same installed sampled inputs through the original 7540 interpolation agree over nine frames (max normalized quaternion chord 1.39e−6, local translation 1.57e−8m); both phase clocks and the per-joint mask are independently established, not a claim of native key decoder bit identity. The regression checks old bind, actual intermediate native key output, settle, hurt/body leaves hang and no hands before initial acceptance, temporary script loss without false reacquisition, separate owner and real old generation. 276 regular tests and nine installed CPU tests passed (including existing pipe and player-binding regressions); feature-off test compilation passed.
- This closes one source-proven ordinary pose problem only. The reported injured/prologue hand moment remains unlocalized; body crossfades not matching this scope, other hand states, procedural IK and full visual parity are not claimed. Native pure module data/output in p652/{native-lifetime-final.py,native-lifetime-final.log,native-cold-default.log,native-cold-ledge.log,ppu-spu-scope.log,host-verified.log,real-spu-compare.log,installed.log,regular.log,feature-off.log}. No game, level, replay, rendering, media/audio, Unity, Git writes, HDR or P600/P641/P650.

### P653: Car B stationary rider draw sampled the previous rigid frame

- Named scope: Chapter 1 train-wreck-first, ss-train-wreck.bin +14368 (track +220B4), animate owner 6A05E564/train-wreck-car-b-1, actual idle-03-car-b SID 33449524 from actor27 anim-train-wreck-climb.pak +1BEA78, CD +1BC470, hierarchy 0E769314, 151 keys at 15Hz, period 10s. Historical P176 diagnostics preserve host carriage and rider body frames; no gameplay, capture, renderer or additional input was run here.
- Separate previous failure: old T18459 center query was on entity 1292 group 0 at -16.499771m, 4.067m beneath the stationary rider. The actual nearest registration sphere belonged to Car B group 1, PAT 0x10, fraction .117164. Reconstructed 540DD0's three smaller original requests with the exported same-body geometry and re-injected their respective eligible contacts; 545C38 retains +256 and 4FE530 clears velocity. This is the P177 standing/contact repair already in the implementation, not new progress and not proof of the user's observed fall. 5420E4's separate parenting probe does not license standing, and its PAT or miss cases do not justify retaining a falling character.
- Newly proven distinct difference: the original skinned draw assembly 48ADDC consumes the model's bone commands and at 48ADFC/48AE08 resolves the owning entity's +144 through 29B6C → 2971C → 39D338 (weak slot + exact generation) → 1CF54, then submits that root to 43E868. F4B30→29AF4 stores the control result in the live carrier's local frame separately. The invalid parent branch keeps the last cached transform, never the new same-name owner's pose. CrySirror adapter::play previously emitted its already solved player world root before script_animations published the following keyframed body transform and the carrier's own set_transform for the same draw batch. This is a stale drawing transform even when the support collision at the solve moment was correct.
- Measured only the translation clause with two genuine stationary samples in that one Car B episode, T18439→18440 and T18455→18456, owner 1292/group 1 near the PAT 0x10 lip; the earlier standing-loss sample is separate. Giving the original F4B30 and 29B6C these exact installed/previously logged solve and later carrier frames, the reused old draw root is 2.214mm and 2.144mm behind, respectively; an invalidated weak generation does not sample the replacement. This is a conditional original draw transformation over real supplied frames, not a live console capture, not a finding about the camera, and much too small to claim it caused the large fall/intersection report.
- ND-only adapter/carrier_draw.rs::CarrierDraw::{capture,submit}: for the ordinary settled idle on an already held eligible keyframed rigid, capture the existing player draw root in the same incarnation's local frame. When its verified later rigid set_transform is present in the batch, recompose into the currently published body frame and replace only that draw command's translation. Identity checks reject another primary or carrier generation, no same-batch body draw, override layer, retired body, later player write, changed owned root, script takeover or actual departure. No character collision, hit/stance resolver, simulation root, skin pose, world velocity, NPC, camera or input changes. The physics step still consumes its own earlier frame on the next update, never the draw-only correction.
- Offline installed_player coverage: installed_p653_train_carrier_visual_root reconstructs the two shapes from the owner's PAK and measured transforms, validates ordinary standing and the real installed player/Car B declarations; paired hosted packet outputs match isolated original draw translation within 5µm. Old packets mismatch by >2mm. Both installed cases reject fall, stale generation, collision override, new scripted draw and missing carrier output. 276 regular tests, 14 installed CPU tests (including existing train, carrier, climb, hand-layer and support cases) and feature-off compilation passed. Artifacts p653/{original-draw-root.py,original-draw-root.json,prior-standing-18459.json,host-verified.log,installed.log,regular.log,feature-off.log}. No gameplay, rendering, media, Unity or Git writes. P621–623, P652 and frozen branches untouched; no claim that the reported large clipping, fall or pipe detach is resolved.

### P654: Opening train first-slip camera switches automatically; overlap is not a single owner

- Exact scope: train-wreck-first's first carriage slip, not the title or the pre-rendered movie. In installed ss-train-wreck.bin, event owner 8EB4F23F/class 21A1763E state B5EFBDC1 track +E410 begins self-directed 9CBEA779 at +13BC8/+1F6B4, **3 s, priority 20**. +13C68 is hero E9FBD2C3 (actor27 anim-train-wreck-climb.pak +1BED78, 186 keys/30Hz, last key 6.1667s). Its waited Car B action +13C78 is 204FD80C (+1BEE38, 68 keys/10Hz, 6.7s); both embed 306C3455/EB87513F camera channels. Next +13C88 targets the camera-director instance 4CB7839B with event BC7E8219 before +13C98 releases the departing owner with **4 s**. State B2BEF232 of 5AEA301B receives that event at +16738, enters BC7E8219, then +16768/+2B830 requests 3224C57A semi-fixed, **3 s, priority 12**. Actual replacement spawner cam-backside-bottom-no-return-1 in pak22/train-wreck-climb-fg-ingame10.pak, name-map row +1610C, no parent, origin [8.944116,-17.22691,-1.226647]. Control restore preset 5 follows the release (+13CA8), not a manual camera stick action.
- Original PPU: 14C908@14C9A4 reads the fourth script word; 356770→353C48@353C70 stores priority at record +32 and time at +28, then 35695C–3569AC inserts into the director's ordered owner list. Tested original 356770/353C48 with installed request descriptors and supplied eligible owners/current mode 1: priority 12 registers behind active 20 without calling the selection routine. 13B210→3564E0@3565A4 marks the named record retiring. If retiring the current 20 after 12 was registered, 353E90 receives [1200 ticks, noninstant, 0], with 12 the next nonretiring owner. A missing name does not dispatch, and a mismatched weak receipt cannot preserve priority 20. If release instead occurs before the next request is registered, the same 1200-tick request reaches 353E90 with no eligible scripted successor at that boundary, and subsequent registration triggers a second selection without the release override. This executes original descriptor/sort/retirement instructions; it is not a running director, a final transition/pixel measurement or assertion that the stock scenario must take either isolation order. Stock 83DA8→83430→48C78→81FFC→709D10 forwards the actual target event; the exact virtual receiver and script-entry phase relative to this same issuing track's +13C98 would still be needed to choose a final overlap behavior.
- Host: ss.rs::camera-enable drops arg[3] and adapter.rs::Stage::{animated_camera,semi_fixed_camera} replaces the one active owner. Stage::{camera_fade_owner,begin_camera_transition} holds one transition. Private installed_p654_first_slip_camera_baseline confirms that when the real release is evaluated before the receiver's entry, its 4 s transition is immediately replaced with a 3 s transition (at t+3, host weights 0.9564851 alone vs 1.0 with same-tick next entry). When the original entry lambda is evaluated first as a supplied control, the host replaces directed_camera at once and later cannot retire that departed owner; native priority control instead retains it. Neither control infers a final pose or the original effective timeline from constants. Earlier untouched P176/P190 log already proves the host starts the actual authored slip at 171.440s and automatically installs BC7E8219 at 178.144s: this segment does not substantiate "no automatic switching". It does not exclude a failure or incorrect view elsewhere.
- No runtime change: do not force 4s on the next camera, apply all script priorities globally, or move the lens on this evidence. Before a narrow safe change, need the real receiver/entry interleaving and the active-control slot consumed by 353E90/33DFDC for the above installed boundary, including whether the 1200-tick transition has an intermediate controller already installed. Keep outgoing release and incoming delay distinct meanwhile. Audit artifacts p654/{first-slip-cameras.py,first-slip-ppu.json,host-baseline-injected.rs,host-baseline.log,prior-host-events.txt,356770.s,353e90.s,3564e0.s,event-deliver.s,709d10.s}; no game/level, rendering, media, new replay, Unity or Git writes. No assertion of full camera parity.

### P655: First-slip handoff receiver, phase and transition destination

- Exact receiver is installed, not inferred from a lens name. pak22/train-wreck-climb-fg-ingame10.pak +17710 declares ss-train-wreck-cliff-cam-1 (4CB7839B), standalone native process C013A7CD, property 45C51F9F = train-wreck-cliff-cam (5AEA301B). The sender +17530 is ss-shift-01 (8EB4F23F, same native class), property shift-01 (21A1763E). 7C72CC constructs this process with vtable D846D8, +1C is 7C8D58 and +2C is 7C8B68 (ordinary update). The resolver at 7C733C uses process+88, not actor attach field +308. Actual target message routes 83DA8→83430→48C78→81FFC→709D10 and the real vtable method calls 7C8B74 with recipient+88. 7C8B74 resolves current and common states separately; state B2BEF232 event block +54FC matches BC7E8219 and has no condition. The installed +16738 executes go BC7E8219. The resulting begin group +8EF4 contains +16758/68/78, with no waits; its nested policy notification 0AB8766D enters an empty begin (class E1001D7D state +34F8), not another camera release.
- Order established at original code boundaries. Actual stock event row and begin group supplied to native 7DDFE0 / 7DDEF0 select 7C81D0(r5=1) for both, with the actual director as context. 7D4884→7C8DA8 changes the owner state and starts that Begin before it returns. Child event/begin process type B80F53F8 resolves its live parent 7DB9AC→708CB0→71124C: it is a standalone C013 owner, not an attached actor lacking a script component. 7DDC24→7DDB14 initializes the actual raw parent-pointer slot to 0, and 7DD5F8 then drives it inline via 7D8A40→7DCC80, before initializer return. Executed these gates with the original vtable, actual event code/track registration layouts and supplied eligible handles; wrong event does not start a track, and an independently supplied attached actor with no script takes the noninline path. Together with +13C88 immediately preceding +13C98 on the same outgoing track, native code orders eligible replacement registration before retiring the old shot. This does not assume all NPC or other owner events are inline.
- Active-controller delivery, not just a duration word: with the verified priority 20 owner still active and priority 12 already registered, retired record is marked by 3564E0. Original 353E90 scans to the eligible second request, 352E28 resolves CameraControlSemiFixed with its installed parameter block and 363B84 receiver, and invokes 33DFDC for that exact new controller, priority argument 1, ticks 1200, no instant cut. D344C092's two payload fields are the destination controller and options; 354504's predecessor writes the replacement weak slot and generation. Reproduced both director mode 1 and 17, with controlled allocations and init acknowledgment. 35BD40 consumes that envelope and 362C14 stores its destination's weak slot/generation and duration. It was not necessary to run or render 362D10's live interpolation. Physical values supplied at factory/observer boundaries are not a full PS3 scene capture.
- Identified hosted dependency: ss.rs::Ctx::dispatch_event queues the event; run_track executes the following +13C98 before the real receiver's event+begin. A private Rust test using the two real spawners, original addressed lambdas, receiver and actual VM tick (no scene, game or render) confirms that in either host process-list order, the new camera uses only its 3 s timer. If the receiver has ticked earlier, one sample has no active scripted lens between commands; if it has not, the 3 s start replaces release in the same tick. The independent P654 priority mismatch is still present. Exact camera lease boundary lacks source, received director/packet ID, owner priority/generation and information identifying the pending companion transition: neither camera_fade_owner nor semi_fixed_camera can tell an unrelated later request from this pair. Blindly retaining a fade for the next same-frame camera or globally making SSA synchronous would be unsafe. No engine patch and no hardcoded level special case. A later fix must carry a causal live receipt from the original typed camera director request through that exact retirement and reject other/interrupted task owners; not merely preserve a number.
- Artifacts p655/{owner-controller.py,owner-controller.json,owner-controller-mode17.json,host-event-baseline.rs,host-event-baseline.log,7dd5f8.s,7c81d0.s,7c8b74.s,352e28.s,35bd40.s}. Only the first-slip switch is covered; the originally reported “doesn't change automatically” moment remains unlocalized. No gameplay or new replay, graphics, media, Unity, Git writes or runtime source changes.

### P656: The first Car B slip retires into its authorized successor without an automatic-camera frame

- Scope and original: same BCAS20097 installed two standalone directors as P654/P655, +13BC8 animated priority 20, coupled send +13C88 and self-retire +13C98, installed successor Begin +16768 semi-fixed priority 12. The real lower request enters before 3564E0; 353E90→352E28→33DFDC then gives its selected controller the *outgoing* 1200-tick envelope (not its 900-tick entry). The nearby actual +166B8/+166C8 explicitly clears then installs 94522344 and ABCB4E5D; +16718 retires both before this overlap. Original 356770/3564E0 controlled third-record test retains 20→18→12, and the 18 row, not this causally addressed 12, is next if it remains pending. Nested +16758 is not a spawner: train-wreck-ingame10 RegionGroup 37C0B355, class E1001D7D, stable prior state A9B2FD36. Its exact current/common handler goes to 0AB8766D with no old End or new Begin camera work. The independent RegionGroup notification, director bookkeeping and regular update scheduling are not moved forward or elided.
- Implemented only a certified two-request camera effect, not a general native camera stack. `ss_camera.rs::Handoff::{plan,apply}` requires the same running track's actual directed empty delivery followed by its literal self fade, the correct standalone process and current task/spawner generations, one exact unconditional handler, a waitless verified Begin containing the same semi-fixed request, prior relevant camera state retired, and the matching strictly lower priority. `script.rs::literal_native` certifies only the compiler's straight-line literal call; it never runs it, changes the VM evaluator, or matches chapter/hash/name/timeout constants. The actual next fade call is what hands the Stage the original duration. `Stage::{scripted_camera_sample,publish_script_camera_view,replace_scripted_animated_camera}` validates the last real presented animated source, including the exact acquisition ID threaded through the real Animate caller, and installs the new controller without an intermediate auto controller. Scheduled receiver event and Begin then run normally, with a one-use receipt preventing that exact camera effect from restarting or overriding a separately chosen new camera. Uncertified/equal/multirequest paths stay legacy; held names are exclusion only, never selected. No changes to fixed, rail or component camera math.
- Validation: `adapter/camera_handoff_tests.rs::installed_p656_causally_owned_camera_handoff` uses the actual three owner descriptors, stock script relocations and Car B ANIM 204FD80C with the real SSC waiting native. Both orderings first receive the actual ANIM completion at fixture time 6.700, then have the semi-fixed lens selected on that same VM tick, not 6.716, and preserve the ordinary receiver and RegionGroup phases. Host weight at +3s is .9564851 and at +4s is 1.0 (host envelope clock, not a measured PS3 interpolation sample); old P655 tests finished at +3s and could leave a frame with no scripted owner. Covered old task/source, same-name live impersonation, refreshed but unpublished camera, invalid/foreign view, equal priority, an earlier unrelated pending camera, separately posted later replacement, missing receiver, no paired send/fade, late unrelated fixed camera and intervening same-name replacement. The original two predecessor releases reopen the positive path. 276 regular tests plus this installed matrix and four installed camera/rail regressions passed; feature-off type check passed. Evidence in p656/{verified-local.diff,original-third-camera.json,verification.log,regular.log,installed-regression.log,feature-off-final.log}. No gameplay, rendering, audio/video, Unity or Git writes. Does not show that this was the exact camera the user reported, that the entire prologue is fixed, or that native 362D10 interpolation was captured.

### P657: Car B underside and grating, original raster differences but no proven flicker root

- Located actual original assets: BCAS20097 actor27 train-wreck-car-b PM0 #81/336 triangles (+206E70 group, material +233E60) is one opaque corrugated-metal-to-snow receiver, not a translucent snow sheet. #88/197 (+206EA0, material +235650) is the perforated underside grate. The separate animated wrk-car-b-undercarriage has the real wheel material and six fragments. Nearby cliff snow (pak22/train-wreck-b PM1 #2) and the already-excluded Car B shadow proxy (PM0 raw #2) are not the grate. Source positions/indices match the CPU export. All selected Car B primitives use one original bone. Ten same-local-asset tests find no exact duplicate triangles or positive-area almost-parallel overlap at ≤1 mm and |normal dot|≥.9999; #81 vs #88 Y bounds are separated >0.713 m. Other geometry and separate moving bodies were not ruled out.
- Original 757BB0 FIFO from the installed states: regular and dynamic-light color are EQUAL/no-write, the actual depth-only variant LEQUAL/write, with original backed culling and no material offset command. Original frame reset 795A20 emitted CCW/back cull and offset disabled (1830=405,1834=901,A68=0). The traced 68D60@68EAC→79A900(0) then 6C360@6CE24→79A900(1) establishes depth-before-color, not per-fragment SPU sort or the live reported frame. Current pbr.rs prepass does Less/write to pre_depth, while color clears separate msaa_depth and does LessEqual/write. No evidence supports bias, global cull changes or altering near clipping.
- Isolated a separate actual coverage-rule mismatch. Stock grating depth-only FP29 kills where half-precision T0.g of C32E23B8 is <.5, whereas shadow FP27/28 use GREATER/ref127. Host mesh.rs::material and scene.rs::document_lit derive the shadow cutoff, pack green into alpha, and share cutoff .4980392456 in prepass/forward/shadow. The first source triangle covers an actual LOD0 linear sample between mask texels (3,0) and (4,0), 8/243 in both decoded inputs: for G=.499 original camera excludes, hosted cutoff includes. All 4,096 centers agree in the scalar check; 583 horizontal pairs span both boundaries. This is original coverage evidence, not a measurement of what the user saw. A previous bounded 23-pair diagnostic had zero large same-owner shade swings in its recorded interval; differing depth owners do not diagnose z-fighting by themselves.
- No runtime patch: separate camera/shadow coverage and truly shared forward depth are needed rather than replacing a constant or compare on a cleared target. P653/P656 unchanged. Private evidence p657/{audit.md,passes.py,original-pass-fifo.json,original-raster-defaults.json,coverage-geometry.json,host-final.log}. No game, render, media, Unity or Git writes.

### P658: Grating camera/shadow coverage cannot be decoupled through an existing input

- On the same installed Car B PM0 #88, retained P657's native camera FP29 T0.g half comparison (.5), shadow/local-shadow FP27/28 alpha reference 127/GREATER, and P657's original-UV .499 mismatch as controls. No repeat run. The first data collapse is ND mesh.rs::material (645–660): the shadow pass establishes depth_cutout, not a separate camera predicate. scene.rs::document_lit (471–518, 689–696) composes one green-to-alpha image and one cutoff. Through the actual GLB/upload, pbr.rs::GpuMaterial / model_material and the frame's get deliver the same single material bind to camera prepass, raster shadow and forward. Merely changing the cutoff also changes other paths.
- Existing alternatives do not preserve the real draw: effect 25's camera-only opacity-green branch is tied to unrelated normal/local-light/forward and common opacity changes; the custom surface hook is called identically in all three passes with no pass input; the Program depth path reuses its color fragment and does not service this ND GLB draw. Consequently no safe existing producer/consumer pair, no runtime change or unused field. Minimal prerequisite is a real camera-only coverage input consumed solely by the same model material's prepass, while preserving shadow/forward/RT and default input. Even that would not establish visible fix or flicker cause; same-attachment forward coverage remains a different issue. Parked. Full source audit in p658/audit.md. No gameplay, rendering, media, Unity or Git writes.

### P659: Ordinary Fail clocks its own phase and freezes the player's actual state

- New native owner evidence with the installed Museum cart +67E8 and train battle-end +3C44: birth 57C6FC clears the accepted-vitality byte and real 5B6F00→5B8414 sets it only on its accepted branch; ordinary Kill input is not that writer. 585334 consumes published NPC census +9 (nearby) or the original Player-specific DeathEffect D74268+64→580AC0 +191. The prior census captured at 5BE358→Player+6964 can set the latter via 580F18; a subsequent false observation does not clear it. The independent 585368 flag instead reads positive census +4 (eligible active target/fallback), not NPC count or proximity. Nonempty census and vitality-query/decision inputs in the probes were controlled, not taken from a running scene. The original empty census, birth/flag producers, effect construction/read, and clock/phase consumer actually ran.
- Original 7EBF9C evaluates current Player weak/vitality at D84988 Fail entry and stores +220. Native +9C→7E775C does not recompute it when those source flags or Player generation later change. In both loaded task owners, actual 7EB808→70A0E4 rejects the prior tick and accepts 1200, 1275, or 1575 from 7097CC's manager-slot stamp; a stale/not-down primary at entry fell back to 2.0 dwell even with all flags set. No accepted-vitality flag plus a near effect yields 3.0 dwell and still 1200 ticks. Keep authored script failure distinct at admission; this does not say it has a different downstream Fail phase.
- Host Adapter::step_combat still advances its two-second HostedDeath capture, not an actual TaskManager phase or E60238. The live registration/target census, prior Player DeathEffect latch, exact vitality query and committed clock+phase ownership are missing; changing three constants, checking generic health or substituting hostile_contact is not equivalent. No source change or policy extrapolation, and P614–619 existing reason-0 checkpoint, independent scripted Fail and saves stay intact. Probe and full audit p659/{probe-death-producer.py,native-owner.json,audit.md}. No game/playback/render/media, Unity/Git or P658 changes.

### P660: The early tanker plume consumes its native signed detail normal

- Exact genuine owner: ss-train-wreck +17868/+2FFA8 invokes spawn-entity 150674 for fx-igc-tankerexplosion-3 SID 02606BF4, installed train-wreck-a-fg-ingame10 +1F370 → particle group 93AE12DC → part-trainwreck +8270 emitter 6D11AC9D, bin 3. particle.pak BC41B27F selects the same original FP59 all five rows; native 757BB0 gives LEQUAL/no-write and premultiplied ONE/ONE_MINUS_SRC_ALPHA. The existing host binds its seven real inputs, not the white sprite, with a separate T11 depth source. Neither the user-reported frame nor environmental lights were measured or changed.
- One positive sign error, not a tint adjustment: native +03C0/+03D0 reads T4 linear AG of real BC3 534AD0CD and +0440 subtracts its signed detail from the sphere normal; host vfx_render.wgsl adds it. With two actual normal inputs T3(254,383) and T4(75,61), native raw local-light dot .12561 vs .34375 in the opposite-sign control. The native VP independently established this is Norm2 UV. The ND-only tanker_smoke module lazily uploads a private T4 view for the exact owner/emitter/material after matching the original shader and texture source. Its AG complements encode negation before the existing linear sampler; source/other texture inputs, coverage, blend/depth, shader, source ID sequence and neighboring/shared materials are unchanged. Missing detail, different owner or same material on genuine tanker-fire-b, and FP151 stay on their current paths.
- Installed offline positive/negative over original PAK/DC plus all 65,536 transformed texels; 276 regular and three existing volume, lighting registration, and PartSpawner tests passed; feature-off type check passed. Detailed local proof p660/{audit.md,source-oracle.log,verified-local.diff}. Landed local only; no game, rendering, media, Unity/Git writes; no claim that the white plume or surrounding illumination has been fixed.

### P661: tanker ground illumination is a separate real light, not the white smoke

- Same authored call pair: +2FF84→fx-igc-tankerexplosion-2 / true type-8 light emitter 4F46533A; +2FFA8→fx-igc-tankerexplosion-3 / visual flame and P660 smoke, no lights. Existing host emits the former separately and the two automatic lights were independently authored. Boxcar FP20 and snow FP114 had receiver logic already; smoke, fire emission and surrounding light are distinct.
- New offline original evidence: 75F8B0→743A6C actually builds FACB80, a 256×8 one-level RGBA16F radial table. QEMU original producer/half conversion and native T5 FIFO binding match all 2,048 texels and its edge-clamp/linear descriptor; absent descriptor emits no new T5. Native FP97 samples X = saturate(distance × falloff numerator) and a separate Y for the curve. At half radius, four native row responses differ (1, .14337, .10370, .05270); host generic exponent-2 light returns .5625. The selected particle's original active row, actual per-light consumer/ownership and any frame/pixel equivalence remain unverified. Audit only, no additional light or runtime/renderer change, no game/audio/video/GPU/Git/Unity. p661/{audit.md,ownership.log,lut-oracle.log}.

### P662: Real title bright-pass, spatial halo and incremental HDR composite (opt-in)

- BCAS20097 fixed menu-camera-1 ProcessMenuCamera is inside the actual C26C65C1 title region; the installed boot camera, displaced/alternate camera, chapter and script override are not the evidence. Native 7BAF44→7BB020 uses manual EV .0523400009 (gain 1.03694546), independently of the meter. 78326C..7832DC supplies the native nine-lane bank and 782B58 computes the normalized nine mirrored taps from radius 8 / width .2. The original C23C00 2×2 HDR bright-pass, 8×8 full-to-low compaction and C25380 separable bloom agree with two real scalar-mixed packed witnesses, the dark floor, threshold control, and the original spatial center/adjacent samples. No shader base, broad exposure adjustment or tuned highlight coefficient was substituted.
- Native C29000 +B00 adds the reconstructed halo to the same half-resolution HDR before round-down; C19500 +6B40/+6F0 merges the result with the same full RGB using independent half transmittance. Isolating the incremental halo contribution means subtracting **after** both +B00 half packings, with the same half scene and original floor baseline, then applying the original half-to-full filter to that RGB difference. Nine packed original outputs then 46,080 native before/after pixel pairs over uniform and localized samples, three half alphas/two full values: RGB maximum difference versus this construction zero, depth and focus radii unchanged. These are native jobs on controlled data with actual authored bank, not a captured original title.
- Local code is now wired: ND title settings publish the actual bank only via `ND_DIAG_NATIVE_TITLE_GLOW=1` with the original title level, live authored fixed camera, no player/script override, and manual exposure. `ND_DIAG_NO_SCENE_BLOOM` still wins. Renderer restricts this branch to the established 1280×720 non-photo HDR case with no concurrent generic Glow or automatic exposure. `nd_title_glow.rs/.wgsl` encode same-frame composed HDR → 1/8 seed → horizontal/vertical spatial halo → packed half-difference → full RGB add before existing camera optics/tonemap, leaving existing alpha, exposure, tone curve, HUD and feedback/history alone. Generic bloom's contribution is suppressed only for this enabled branch; other titles/levels/windows and defaults unchanged. Default serialization omits the internal opt-in field, leaving the default API sample unchanged. This is one compatible RGB halo path, not native particle resolve, complete title post parity or HDR display output.
- Verification: Release Cargo check for final runtime plus wgpu test code, no-runtime check for initial equivalent gate, both composed modules independently validated by CPU Naga, 276 regular + two genuine installed ND module tests (including true title camera and missing/wrong owner), and original job differential witnesses above. Canonical code SHA matches private checked code; initial shared/ND bytes verified before the local patch, existing WGSL and Git index unchanged. Local-only source; no executable published, game/GPU/visual or audio/video checks, no Unity, staging or push. Evidence `p662/{host-regular-final.log,host-producer-final.log,private-check-producer-final.log,wgsl.log,wgsl-spatial.log,delta-oracle.py,delta-oracle.log,p662-title-halo.patch}`.

### P663: Title uses the fixed native working image and an independent motion-weighted half image

- Original 8FC9A4..8FC9F4 publishes full internal 1280×720 and half 640×360 separately from physical dimensions +0x20/+0x24, and 781420..781434 stores a fixed 160×90 in the real Bloom header. Four CPU original suffix tests with previously supplied physical 1280×720, 1920×1080, 720×480, 720×576 retained those same three internal extents. These were controlled input records, not tested device modes or all retail branches. No evidence for making 1080p/Retina physically larger Bloom computation or varying the pass's texture coordinate scale.
- CrySirror's installed ND detector `detect/naughty_dog.rs` selects 1280×720 logical. Desktop sends that separately from the physical surface in `app.rs`; `Renderer::render → pbr_raster_canvas(canvas) → PbrRenderer::encode` preserves it even under the existing low-memory fit. The final presentation viewport is applied after HDR’s fixed internal passes. The actual host pure helpers, extracted unchanged for a CPU test, keep internal 1280×720 at outbound 720p, 1080p, Retina 2560×1440 and 480p/576p with Fit; letterbox offsets remain physical. P662 thus allows physical window resizing without changing native internal halo taps; custom changed logical canvas remains outside the P662 scope. This does not assert identical original/host display scaling kernels.
- Precise same-frame producer: 69F34 is RT5→full RT137, while 69F98 is the independent half RGBA16F velocity RT11→RT12. Original 67E88→75A538 publishes category 97 (clear) or 169 (camera reprojection BA); optional mesh list 6 and 731BEC radial draws supply other lanes. Constructor C9230 enables both motion +95 and mesh submission +676; fixed camera does not null moving-actor lanes. BrightPass 781788 produces the separate downscaled scene intermediate. MotionBlur 781D18 combines that and its velocity input and writes RT140 (bank+20 / +4F4C); 780E80 in Upsample reads **RT140**, not the BrightPass downsample and not RT12 directly; 781E84 writes RT138. 782380 carries RT137 and RT138 independently into the final SPU preparation; the full A goes to focus depth, half A is the reconstruction weight for full RGB, not generic alpha or a fog/smoke opacity.
- Same title bank and installed instructions: in separate controlled flat samples MotionBlur RT140 gives RGB floor 0x068D and A=1 on all-zero velocity (two different scene RGBs), but (.7524414,.1881104,.0940552,.05880737) with only one supplied nonzero velocity lane. Feeding each *real native output* into the true Upsample yields neutral red increment .02329826 vs .02343750 with the host averaged-half proxy (title native glow-center control). The increment algebra from P662 is valid with the same half base; packed truncation is base-dependent. Neither the neutral bound nor the motion-positive case proves the title's full active velocity image. The host has only current HDR/post depth and unrelated heat or TAA resources at that seam, not an owned RT140-equivalent completion with original per-pixel velocity and half layout; do not borrow the RGBA16F alpha, assume a zero motion frame or open full merge. **No P663 renderer behavior change.**
- Source bookkeeping: preserved original runtime gate on the existing installed temple test after P662 added a neighboring regression; private final no-runtime `cargo check --tests` passed. P662 still opt-in, and prior runtime + original tests remain valid. Original bounded QEMU/SPU and CPU results: `p663/{retail-layout.py,retail-layout.log,retail-motion-input.py,retail-motion-input.log,host-layout.py,host-layout.log}`. No game, GPU/visual, media, Unity or Git writes.

### P664: Fixed title camera does not turn the original split velocity attachment into TAA

- Original 67E88 selection executes 75A538 first; category 169 is installed post-56 FP154 and samples RT47’s reconstructed native depth. It writes reprojection specifically in BA, with RG=0. Applied its shipped shader instructions to the true C26C65C1 camera basis and four actual left-statue ray/depth samples; current=previous gives all zeros, previous camera displaced .125 m horizontally gives only B=.01543–.01575 (sub-millionth vertical quantization noise). The depth encoding / previous-camera displacement are controlled, not captured original values; this is a fixed scene-source contract, not a PS3 framebuffer or proof of camera motion in the menu.
- Actual original 67E88 with C9230 settings emits a separate mesh list 6 on the same RT11, after camera mode, then binds RT11 again for 731BEC effects. Isolated measured dispatch and original 93D4F0 FIFO: 0x40324=0x00010100 (RG enabled; BA unchanged), 0x40370=0x6660; toggling only +676 omits that mesh list and FIFO but retains camera + radial, +95 off removes mesh and radial, +172 veto omits the scope. Marker and draw calls were intercepted; this does not certify actual admitted fragments or original per-actor conditional visibility. Native explicit radial injection (731700/category165 FP148) is a third producer, not equivalent to ordinary half-transparent effects. Title godrays/dust’s separate FP30/FP35 color/draw/RT47 contracts are unchanged and may not be folded into the motion surface by virtue of being transparent.
- Real separate authored model movement under this **same** stationary camera: menu-temple-ingame10 +50B0 pigeon-1 uses original ss-play-anim-on-spawn (menu-page, anim-menu +7CB18, rig FE7679E4); frames 314→315 at 30Hz move r_wing_d .46133 m, modeled viewport UV (.25848,.13980)→(.26744,.08596). Genuine placed simple-actor-7184 banner / 5C770DDE / idle +1A2E0 frames 114→115 at 10Hz move maincloth_68 .06351 m, UV (.35576,.34626)→(.35332,.34821). These are original asset samples evaluated offline by the host clip decoder, not proof the particular fragment is emitted in native mesh list 6. The two actual material banks’ unnamed auxiliary passes differ (banner two constant color values; pigeon FP2/3 use real sampler 0). Their effective authored motion variant and same-frame winner are not proven; no global mesh inclusion rule.
- Existing reusable host inputs are current/previous **non-jittered** view projection, object maps and skinned palettes (pbr.rs around 3814/4010/4569/4649). Existing `t.velocity` (pbr.rs 3426, 6192 and prepass.wgsl) combines current-minus-previous object and camera in full-resolution RG16F UV. It is not a jitter delta; the selected prepass raster samples still come from the prepass camera/coverage. This attachment cannot recover separate RG/BA owners or retain native depth/exclusion on its own: it covers ordinary accepted prepass draws, precedes the program depth-only pass and foreground/transparent/particle composition, and falls back to current transforms when history is missing. CPU snapshots and the actual emitter colour layers are not receipts for the corresponding original visible fragment.
- Minimum missing renderer publication: a dedicated, same-title-view, same-frame 640×360 native-format RT11-equivalent with independent camera/depth and actually admitted motion-list mesh lanes, including native draw/coverage/filter ordering and a prior-frame camera/pose validity receipt, plus explicit radial absence or actual contribution. Only that can become the byte-matched RT12 input to original MotionBlur/RT140. No existing production source meets it. Do not reconstruct it by splitting the hosted RGB/UV by magnitude, assume stationary-title all clear, or force alpha to one. **P664 audit-only; freeze full-momentum/RT140 branch. P662 RGB remains opt-in.** Local offline files `p664/{retail-rt11-dispatch.py,retail-rt11-dispatch.log,camera-shader-controls.py,camera-shader-controls.log,title_pose_probe.rs,pose-probe.log}`. No game, renderer/GPU, media, Unity or Git writes.

### P665: original retail title's final SDR lookup, not an RGB colour grade

- Installed scope is the exact unparented ProcessMenuCamera menu-camera-1 over menu-temple C26C65C1 (+58AC0). The task's filmic curve and exposure remain independent. Original 784120..784134 reads c9230's saved display controls at +656/+660/+664 (stock 50/100/0) and calls 7808B0; the latter refreshes the native cache and writes 8192 individual bytes. PPU 7826E0..7826F4 sends those 8192 bytes from +72 to PostProcessing with RT141's output contract. This is an input to the original job, not a global guess about HDR or the later screen output format.
- Native C19500 +C0 computes its curve first. +348/+4F0 and adjoining CFLTU 13 convert each linear filmic channel independently, clip the unsigned index to [0,8191], and fetch one byte (no interpolation/cross-channel sampling); +5F4 emits packed RGB. The table is i/8192, exact stock exponent1, toe 12.92 or high PPU f32 gamma/FMA, then truncate (SDR times 256) and saturate to byte. The deployed CPU function matched all 8192 regenerated (not copied) bytes, SHA-256 3093722a3616f466395db061895a68cdbec9598e1f6d9f39316414fe176c7f5e. The bounded native SPU instruction oracle captured actual pre-transfer floats under the installed title and tanker tone banks (3,840 components each) and independently injected 26,880 components through the true conversion and lookup with all indexes, lower bins, endpoint and over-range; all 34,560 produced bytes agree with the live-source CPU table, original A byte zero at that boundary. The mixed RGB tiles' inputs and boundary insertions are offline controls, not live console pixels. Continuous round-once sRGB differs by a single byte in 2,111 of the 8192 discrete grid entries; this is real adjacent-bin rounding, not a plausible cause of the large scene colour or halo difference.
- Local host: adapter.rs::title_sdr_camera publishes only on the actual opt-in title/first authored area, no player, no override, genuine camera pose from the same production spawner_camera; env metadata disappears on world replacement and is rejected when the submitted camera differs. A standalone ND_DIAG_NATIVE_TITLE_SDR_TRANSFER=1 is opt-in and independent of P662. nd_title_transfer.rs::eligible additionally rejects another internal canvas, non-8-bit-sRGB target, non-Filmic, custom RGB cube, auto-exposure, SMAA and photo-alpha. PbrRenderer::encode lazily binds the rebuilt immutable R8 table at the existing display slot only on this qualified branch. tonemap.wgsl reads it with exact texel indexes after the existing scene's Filmic output, inverse-transfers the encoded byte so the destination sRGB view writes it once, and leaves the current opacity calculation unchanged. Default/other engine instances neither bind/allocate the table nor change their transfer or existing grading. This validates the transfer for an identical input; it is not exact hosted filmic/exposure/DOF/RT140/RT141 upstream data, native alpha publication, the later composite/noise, HDR display output or a pixel-presentation claim.
- Regional grading: original C26C65C1 +520/+530/+540/+550/+560/+580/+58C are explicit RGB level vectors, identity affine gain [1,1,1]/offset [0,0,0], +598=0; tanker contrasting author gain [1.1,1,1.3] and desaturation .20 reach original job. Host render_settings.rs::PostTint::affine and adapter::level_environment already read/publish these known levels and retain the distinct authored filmic curve. No regional 3D colour LUT selection in this audited RT141 path; general Environment::color_lut is a separate optional display cube, not supplied by ND here. Later original title composition has a distinct authored noise path (6B2B8 category78 for this original scene/options in P645); do not call presence of noise or vignette a colour cube or a completed audit of unrelated passes.
- Validation: original PPU/SPU and production LUT controls p665/{ppu-lut.log,oracle.log,post-dma.ppu}; Naga validates the old and candidate shader with identical six bound resources; three real host CPU tests exercise gate/defaults, an actual WorldCommand→PbrScene camera/environment replacement, and all 256 byte inverse/reattachment transfer controls. Release runtime-on WGPU+ND and no-runtime ND test code compile; 276 normal ND and 2 installed title tests passed. All six canonical files match the tested candidate and the index is unchanged. No game, GPU, UI/presentation, media, Unity, staging/commit/push. Existing P662 remains opt-in and P664 remains frozen.

### P666: left statue's actual colour sources, and one bounded minification difference

- Installed menu-temple.pak mesh0/instance0, left face fragment 18 and edge fragment 19 (material levels/temple/outsourced/tmp-face-gold/02, descriptor +B3900, category0 +B47F0, FP34 code +85880; VP0 +85E60). Independent swirls fragment 4 is a second placement/material control, pipeline FP34 identical, but distinct samplers/texel contents. Same genuine menu-camera-1 as P644; intersections are rays against installed static triangles, not rendered output, and do not test actual dynamic foreground/capture alignment.
- FP34 +290/+360/+3C0/+3D0 mixes original T3 96B7E759 (light base) with T2 0449CCC7 (dark) using T0.g = 3ACE4450 and the independent VP v4.x^0.9 coverage; both T4/T5 intentionally alias the same specular green 0CE456A6. This is an authored layered colour, not a missing generic moss texture. Category3 FP35 T1 = 7C258CD0 normal, distinct from the later T1 AmbientOcclusionSampler red read at FP34 +190. VP instructions18/19/21 keep true placed attribute 0x4C / v8: RGB times constant c467 and W unchanged. The source streams for the same installed /02 body have already decoded separate coverage/sun values. Unscaled vertex RGB travels in the host GLB _AUX as irradiance ×π; current PBR's ×6.99962/π restores the retail multiplier. Spot-check the exact /02 & swirls primitive aux, texture indexes, colour spaces and original level-0 BC1 decoded bytes through current ND document_lit→GLB→PbrModel; the exposed asset and skin/vertex data are not missing or white fallbacks. E.g. from the actual ray at (72.5,340.5) the baked-diffuse colour already has green .387 vs red .357 in the controlled calculation, no invented green channel. Title authored area RGB affine remains neutral (P665); don't conflate it with the different placed material, fog, AO or sunlight.
- Original 789EFC static bind with the installed 16-byte sampler rows authenticates regular repeat setup and RGB gamma flags: CTL address/gamma becomes 0x710101 for original T2/T3 and 0x10101 (raw) for T0/T4/T5, which agrees with host slot intent. Real C9230@C9498 supplies global bias −.600000024, and those installed rows have local bias 0; original binder 789FF8..78A05C emits signed filter lane 8039→−153/256, distinct from host material sampler's zero bias. A bounded independent +.75/debug-gamma-bypass input produces +192 or raw instead. Binding used controlled resident pointers, preserved the upper min/mag bits and checked stock options; neither the true late texture object min/mag, aniso nor actual RSX raster LOD was claimed from those preseeded upper words. Same original sample restricts corrective work to this asset source, not a shared TAA/DOF/glow substitute.
- Definite separate mismatch: 512×512 T2/T3/normal/spec maps carry 10 authored BC1 levels, 256² T0 has nine. The current production host VramDesc::decode exports only level 0 by scene.rs::document_lit→encoded PNG, PBR asset decode builds a new box-filtered mip_chain, and the final renderer's upload already can accept an array but has no complete ND authored image-chain transport. CPU controls at same perspective-interpolated barycentrics and standard repeat/bilinear/trilinear derivative (not RSX sampling capture): seven /02 face interior samples are all mip0 and exactly agree on the texture-times-baked term, e.g. (100.5,303.5) (.22139,.16912,.19794). At the face edge (85.5,470.5) same sampled LOD original mips (.05991,.03321,.00507) vs host (.05542,.03406,.00537); controlled stock-bias original (.05250,.03261,.00495). Separate swirls test gives (.22086,.16583,.07052) vs host (.21448,.16242,.07210); stock-bias control (.20770,.15455,.06241). In these tests restoring original mip/bias is local and mixed-direction before any light/fog/post; it does not explain a generally underlit or bluer/greener statue.
- No runtime edit. HostServices only transfers GLB and PNG/JPEG model images; GLB Document and PBR decoder currently have no caller-supplied mip-chain resource/validation at this seam. Do not force a mip, use mip0 as proof of full colour, or apply a partial LOD correction atop regenerated mips. Engineering dependency if warranted: validated optional authored mip binding for installed textures, preserve default for other sources, pair exact native sampler context. Neither the actual native AO producer nor visual broad parity is established here. P665, bloom, RT11 and eye/shadow branches unchanged. Original/host offline artifacts p666/{bindings.json,bind-fixture.json,bind-fixture.log,asset-biased.log,asset-probe.json,statue_probe.rs}; CPU module passed for the named installed samples. No game, GPU, frame/media, Unity or Git writes.

### P667: left title statue consumes the stock solar-resolve alpha, not a global gain

- Scope is the actual left statue body, menu-temple.pak mesh 0 / placed instance 0 fragment 18, original `tmp-face-gold/02` +B3900, FP34 +85880. Sun key is the authored `C26C65C1` material directional source, not the final display lookup; the actual package has LIGHT_TABLE_1 and that host path has an area-key publisher. The relocated FP34 +0F0 samples **only alpha** from T13 (FullScreenDiffuseLightSampler), +130/+150 blends it with the distinct baked sunlight by the last five radial metres, and +190 samples **only red** from T1 (AmbientOcclusionSampler). AO gates the baked diffuse and a separate ambient-specular contribution, not the sun-alpha input. P643's separately published RT128/129 AO must not be conflated with T13.
- The isolated actual FP34 RGB prefix through +520 uses original albedo/coverage/specular texels and placed irradiance from three actual /02 rays, real regional light settings, and **controlled** normals, baked-sun values, distance, and sampler pixels; no rendered value is fed back as an input. For point (100.5,303.5) under the same controlled near sample, T13.a 0→.5 changes original linear RGB from (.69922,.65283,.67090) to (3.44922,2.30664,1.96777). Baked .4 and T13.a .5 at 17.5m gives .45 visibility; at 22m the baked .7 survives T13.a zero. The same-signal `pbr.wgsl` dual-Blinn equation controls span -3.18% to +6.56% relative to the native prefix across 30 controls, including high-pow and half-register effects; they neither establish bitwise math parity nor a consistent host dimming. True console normal/AO/alpha samples and downstream target packing are not part of this measurement.
- **Actual retail stock route, distinct from P627/P628's optional edge/stencil route:** the original C9230 constructor overwrites poisoned +B4 with zero; the actual 6C8C0 selector then calls 7ABE18 (flipping only +B4 calls 7A89B0). With ordinary stock +58/+1D9 zero, original frame writer 6FCD0/6FD8C leaves E1EAC0 zero; 7AC3E0 selects installed post-56 category112 / FP6. QEMU controls verify disabled, incomplete option, two options, and capability-provided alternatives; the last two select 119/FP19 and 118/FP20, not 112. These are actual isolated PPU instructions and default predicates, not confirmation of every live title-frame flag or RSX submission completion.
- Native descriptor replay at 7ACA1C/7AC688→789A00 reaches the pre-draw boundary and proves distinct stock versus preblur inputs. Stock FP6 actually reads encoded depth T0 = RT5 depth descriptor and selected sun-cascade context T1; T4 = RT76 color0 at 7AC804. FP6 +290/+320/+330/+370/+3B0/+3F0 writes **alpha = mean of four T1 red comparison taps × RT76.r** (twenty CPU RSX byte-tail controls: all lit/shadow, partial/fractional, varying non-red channels, and red zero). Category 112 does not consume the otherwise bound RT14/AO handles in this fragment. Before resolve, original 7ABF38→7B0388 publishes either the gated cloud-shadow result (categories62/63 plus 76↔77 Gaussian filters) or category97 clear into RT76; the exact live original title cloud membership/value is not measured. Later 77DBB4 binds RT3 color0 as global texture 13, not RT76 directly.
- Hosted `adapter.rs::level_environment`/ `pbr.wgsl::fs_screen_light` computes alpha via shared sun_shadow→cascade_shadow (ordinary 3×3 comparisons, normal-based bias, its own seam blend and reconstructed linear depth; other configured host modes also differ). It is not the native RT3 producer. Equal input texture/albedo is not evidence of equal shadow buffers. RT76's multiplier alone cannot explain a brighter native pixel for the same compare taps; to test the brightness sign requires the actual same-frame depth/cascade coordinates, RT76 result or confirmed native neutral clear, and the complete RT3.a production. Do not substitute SSAO, sky visibility, generic alpha, FP17/18, exposure, or a tint. No renderer change. Evidence `p667/{stock-sun.json,stock-alpha-dispatch.json,stock-alpha-binds.json,stock-alpha-fp6.json,stock-shadow-techniques.log,rt76-producer-techniques.log,stock-alpha-ppu.asm,stock-alpha-fp.asm,fp.json,gold-fp.py}`. No game, GPU/render, media, Unity, or Git operation. P662/P665 unchanged; RT11 and authored mip work not reopened.

### P668: the ordinary T5 row is a caller-supplied field, not derived from tanker particle age

- BCAS20097 original ordinary point-light producer `133568`: reads an explicit byte at entry stack +175 (`133658`, after 560-byte prologue). `133E6C→133EA4` builds T5 Y = (2n+1)×.125 from the ELF constant, separately from X's reciprocal radius. `133FA8` writes the four-lane falloff vector into the 368-byte light record +64; Z/+72 is the normalized row. The full original `746CAC/B0` copies that vector from the selected light into the three-quadword PpPointLights bank, before T5 bind and category154/FP97, not into a new inferred row. Installed FP97's two actual `g_pointLights[0].m_falloffParameter` relocations (+200/+250) use that vector; FP98 has a separate appended light and two falloff entries, not one universal value. `134F58` is an ordinary external-light caller that takes a dedicated byte from its separate record; its existence does not identify a particle.
- Eight isolated original PPU fill-and-copy cases (four controlled ordinals × two actual control radii) yielded (1/r,0,Y,parameter-W) with Y .125/.375/.625/.875. Radii changed only X; real T5 pairs of rows are identical in the original 256×8 generated descriptor. Testing 56 normalized-radius samples on the exact half-float bytes with one-level clamp/bilinear, half-radius R = 1/.14337158/.10369873/.05270386; the host exponent-2 light instead returns .5625. These are ordinary-light material controls, not matched samples of the explosion.
- Actual authored `ss-train-wreck +2FF84` spawns PartSpawner 06A17643 with group 2E16E7F6, child 4F46533A. The installed type-8 map is exactly XYZ attributes 0/1/2, RGB 9/10/11, A literal 1, extent at attr12. Original ParticleCull +14588→+9BA8/+A6A8..+A734 writes position/half-extent and its vectors within three 16-byte lanes, not the ordinary 368-byte record row. Original placement handler `7616E8` uses authored scalar alpha/sprite-scale and colour/effect-scale vectors, not the ordinary point row argument. The actual #2/#3 and both nearby auto-fire PartSpawners expose property identities in the offline controls; #3 selects a different non-light map, and the two auto effects resolve their own light. Distinct context/expiry are not row evidence. Original registry ParticleLight job is at DD1AD8→BB6300 and is distinct from Cull; its name does not prove the required conversion or ordinary point-light admission.
- Host `adapter.rs::update_effects` publishes the genuine effect's existing Point/Exponent(2) using `particle.rs::light_sample`, preserving its 1.8s child lifetime, visibility and owner. The original same-generation type-8 output→ordinary visible-light queue admission/row writer (or a different actual consumer) is still not authenticated, so no T5 swap, no guessed row, no new light, and no source/runtime change. Four installed CPU regressions passed on current baseline, including authored #2/#3, the independent prefire, type8/no-smoke, and actual boxcar material receive. No game/GPU/render/recording, Unity/Git or title modifications. Artifacts `p668/{point-row-pack.py,point-row-pack.json,point-lut-sample.json,real-spawner-lanes.log,light-factor-copy.ppc,cull-type8.asm,point-row-direct-callers.log,installed-owner-control.log,installed-independent-controls.log}`.

### P670: Title RGB halo and terminal SDR default after actual Metal validation

- The user authorized title-only GPU validation and asked not to require switches. P669 (separate movie-start audit) was paused. Ordinary desktop `play` with the installed original `main-menu/menu` task isolates the real title Manager without playing pre-game logos or entering a chapter. Unmodified 20:25 Release SHA256 `9fe1c99cd8c0fdefec09802101be757a62c0c5462083dde34b11e727d83f54de` contained both optional paths. After the Unity GPU job ended, ran old default / only P662 / only P665 / both / both without DOF in exclusive intervals 11:40:07–10 and 11:40:25–31 UTC on Apple M4 Max Metal. Every run stopped at frame 301, 4.800 s host clock / 4.784 s same PBR input time, real original menu-temple, active main page, original unparented camera/region and manual EV .0523400009. No window, audio output, story input, user-profile writes, saved screenshot, recording or publication. The host readback streamed into a local numeric byte sink, not an external image/sample.
- No hardware pipeline validation errors, empty frames, changed filmic/manual exposure, or alpha divergence. All 921,600 final alpha bytes remained 255 in each case. The 35 layer records, including real title logo and glyph runs, are byte-identical as command data across variants; output pixels behind translucent art naturally change with world RGB. Exactly 2,524 final pixels with any saturated RGB component and 1,640 full-white pixels in each run, with identical position masks; 16,819,200 readable half-float texels across the HDR diagnostic attachments reported zero nonfinite components. The small post-halo HDR target is render/sample-only (no COPY_SRC) in the shipped renderer, so this last count is of the readable upstream/control attachments, not a claim we sampled that hidden target. Halo-only changed 788,466 of 921,600 composited pixels vs legacy (RMS 5.34 raw 8-bit codes, signed channel excursion −10…+101). Known statue points (129,358) and (179,354) changed respectively [54,42,26]→[63,46,26] and [64,55,29]→[79,62,30] with both. The original DOF stayed present both on and off the two effects; the explicitly disabled, otherwise identical DOF control changed 258,776 output pixels. These are real scene frame and pipeline checks, not a PS3 matching screenshot or full optics reconstruction.
- Independently excluded double sRGB using the Metal attachment's **raw stored BGRA bytes**, not sampler output or the final composite snapshot. P662-only compared with P662+P665: all 2,764,800 RGB lanes before layer overlays differ only 0/±1; all 1,492,231 midrange lanes reject guessed double encoding by ≥33 byte codes. Same finding without halo, with 1,521,525 midrange lanes and byte-identical scene HDR input SHA `5d052662b25ce2...`. E.g. actual (74,0) B=95→95; an extra encoder would yield 164. Original R8 table entries 930–950 all store 95 (exact input index is ambiguous at that byte). The raw Bgra8Unorm allocation is **not** the render attachment format: `transition.rs::frame_tex` returns the Bgra8UnormSrgb render view from `begin`. P665 shader looks up the R8 byte and explicitly decodes once before the sRGB attachment writes it. There is no active wipe here (transition serial 0, no crossfade, in all cases). `finish(None)` binds that same sRGB render view so `present.wgsl::fs_copy` loads decoded linear RGB and outputs linear RGB to the sRGB target; it cannot encode an encoded byte again. Actual window setup also selects an sRGB surface; evidence is on the same offscreen Metal final path, not a visual review of a window.
- Canonical change is strictly ND `adapter.rs::native_title_camera/level_environment`: automatically publish the existing halo and terminal SDR preparations for the real camera/first region, and remove the two old `ND_DIAG_NATIVE_TITLE_*` switches. The guard still requires authored menu-temple, menu CameraControlFixed spawner in C26C65C1, no attached parent/player or competing render override; glow needs valid stock bank/manual exposure. 720p raster/HDR and SDR output-type/camera/tonemap/other-scene guards remain intact. The prior negative `ND_DIAG_NO_SCENE_BLOOM` is not required for ordinary launch and was not changed. No shared renderer, Unity, tone/exposure, HUD, color grading, or asset change. P665 is one terminal SDR LUT, not native HDR display output, full RT140/velocity, or complete PS3 title parity. Exact new canonical source matched the compiled private adapter and 2/2 installed original camera/region/bank tests passed including wrong task, player, script override, missing/displaced/wrong camera; 276 regular CPU tests also passed. Runtime delivery and the independent cold no-switch private executable retest are distinguished from this worktree source change. No Git writes/push.
- A separate arm64 desktop preview completed linking (existing exact ND/desktop libraries, LLVM23 Mach-O link) and has no references to either previously required environment variable. `target/nd-title-preview/crysirror` is a hard link to the pinned P670 preview, SHA256 `c7228c18a0878494f780cdc6c88040175d44076b2a0b73a7eb0a7e2d17ff0415`. The ordinary installed-game command from this short path with only `--detect-only` added resolved the real Uncharted 2 adapter, 1280×720 canvas, and ordinary empty config without a GPU. It can be used via `./target/nd-title-preview/crysirror play /Users/xmoe/Downloads/game-Uncharted2` from the repo root. The shared `target/release/crysirror` is not this build and was not replaced. The later single final Metal trial on this exact preview used no old environment variables, occupied 12:07:26–39 UTC with the GPU free, and exited 0. Same authentic frame 301 and virtual menu, authored environment/camera, halo, SDR transfer and DOF, layer/alpha identity, and the entire post-UI composed output were byte-identical to the pinned prior both-enabled case (SHA `50ef19e7781c713d503aac486600aedc6658613b8ed422b20f25ad070005cdf1`). All six comparable raw attachments were also byte-identical, including the pre-UI stored BGRA target (SHA starts `3b56e94a689b4f8d`); 2,995,200 readable HDR texels, no nonfinite component. The preview SHA and shared Release SHA were unchanged across this check. Evidence `p670/final-auto-window.log` and `p670/final-auto-comparison.json`.
- Reproduce with `p670/{run-title.py,analyze.py,srgb-attachment.py,srgb-attachment.json,metrics.json,gate-test.log,p670-candidate.patch,pre-source.sha256}` and the five test receipts. Readback stays local; compact labels are evidence of HUD ownership, not a claim of complete menu/UI parity.
