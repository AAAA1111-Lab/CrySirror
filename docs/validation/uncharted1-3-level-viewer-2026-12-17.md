# Uncharted 1 and 3: package census and level viewer, 2026-12-17

Installed discs: Uncharted (`game-Uncharted`, `pak19`) and Uncharted 3
(`game-Uncharted3 2`, `pak23`), each with an owner-decrypted `EBOOT.elf`
that the runtime does not read. Mac (M4 Max, Metal), release build from the
working tree. Related: [engine page](../wiki/engines/naughty-dog.md).

## Implementation

- `crysirror_naughty_dog::title` holds each disc's layout (level manifest,
  package, actor, module and text archives). Detection selects it from the
  `pakNN.psarc`/`pakNN.txt` pair and passes `config.title`. A title whose
  script system is not ported opens the level viewer and logs that.
- PSARC 1.2 (Uncharted) is read with the 1.3 layout.
- Level manifests: UC3 adds `particle-module` and `symbol` directives,
  `*name*` symbols, repeated spaces and one empty `cache` line.
- MATERIAL_TABLE_1 shader records are 24 bytes in UC1 (`{0, 0, 0, 0, vp,
  fp}`) and 16 bytes in UC2/UC3 (`rsx::shader_record`).
- VRAM_DESC +0x18: the face count is its low byte; UC3 sets control bits
  above it (0x7701).
- Index streams: UC3 stores bit width 0 when there are no explicit
  references.
- Three UC1 background fragments describe 10 attributes over 9 streams;
  some UC1 skinned background prototypes have a zero joint count and keep
  the bind pose.
- DC modules: UC3 trails a byte count and an MSB-first bitmap of pointer
  words (bit i = word at 4i) and inlines its `script-file` root at 0x10 with
  `{name, type, value}` entries. Checked on 51 UC3 modules: all 9,366
  flagged words point inside their module. The string-id hash is unchanged.

## Package census (`examples/title_census`)

| Disc | Level packages | Textures | Prototype meshes | Triangles | Errors |
| --- | --- | --- | --- | --- | --- |
| UC1 | 203 | 11,351 | 6,631 | 6,268,198 | 0 |
| UC2 | 655 (5 named in the manifest are absent) | 38,568 | 19,805 | 21,526,704 | 0 |
| UC3 | 1,321 (2 absent) | 59,758 | 22,247 | 37,212,175 | 1 instance matrix (`grave-01-back-wide`), 20 textures in GCM format 0x0b |

Actor packages: UC1 494 (4,607 textures), UC2 1,123 (11,058), UC3 1,670
(12,435; 7 format 0x0b). The census does not decode actor meshes.

## Level viewer (`crysirror play --headless`)

- UC1, default first level `cargo-ship`, 600 frames: textured geometry,
  start camera, sky and shadows. UC1 pass records `{0, index, count,
  0x12345, list}` reach their pass data through a list; the data keeps its
  bindings inline at +0x40 (count at +0x10), and class 0x0202 rows point
  to 0x48-byte sampler records whose first word points at the texture ID
  in MATERIAL_TABLE_1's ID array (census: 11,489 of 11,496 groups bind a
  texture of their own package). UC1 materials use the generic path; the
  UC2 program recognisers do not apply.
- UC3, `--level cha-entrance` and `--level airport-1`, 900 frames each:
  textured geometry. Some surfaces are white (unbound materials). The
  airport start view is a distant overview.
- UC2 boot to the autosave message is unchanged after these changes.
  `crysirror-naughty-dog` library tests: 273 passed.

## UC3 scripts (`examples/script_run`)

- `startup.bin` is a list of 101 module records `{name, 0, flag, ...}`;
  records flagged `sid("debug")` are skipped. 97 modules load and their
  `top-level` lambdas run.
- Opcodes 0x42 (`IASH`) and 0x43 (`Move`, 320k uses) were added; the rest
  of the opcode use matches UC2.
- `map` values are `{count, keys, values}`. Task nodes have no state-script
  module field; `ss-NODE` holds their scripts and level `symbol` modules
  (`ss-dead-body`) are loaded with the level. Subnodes are 0x80 bytes; the
  `continue` record names the player spawner by StringId. 563 subnodes
  read, from `introduction` through the London and Colombia chapters.
- State scripts are copied into the UC2 layout at load
  (`Dc::uc3_state_script`): two extra script words, 32-byte blocks with
  inline track groups, `u16 index | u16 count` track words and reversed
  `(lambda, label)` entries.
- `pub-upstairs`, 600 frames: 41 processes start from 659 spawners;
  scripts animate actors at locators and print; 5 unbound symbols, no
  unimplemented native.

## UC3 game mode (`crysirror play --start-task pub-upstairs`), 2026-12-18

Reproduction: `ND_LOG=1 crysirror play GAME --start-task pub-upstairs
--headless --no-audio --frames 1300 --input-track walk.json` (W held from
frame 600 to 900). The `nd … player pos … state … clock` trace lines and
the captured frame are the evidence.

Implementation (each inferred from the data, not from the EBOOT):

- Collision version 6: shape record at item +0x40, leaves of 6-bit
  indices (21 per 16-byte block), u16 vertices over the leaf box. The
  player stands on the floor (y 4.0) and stops at walls.
- `anim-actor`: count/states/initial at +0x44/+0x48/+0x4c, 0x3c-byte
  states and 0x30-byte transitions copied into the UC2 layout. Tree
  references address the node type word. Leaves are `{clip, phase
  lambda, clip lambda}` (UC2 +0x0c/+0x14). Tree lambdas take holders
  (`*(holder + 8)` is a native object); it is not reconstructed, so a
  faulting lambda keeps the node's stored weight, clip or a linear phase
  (`Graph::uc3_faults`).
- UC3 locomotion states have no `auto` rows. `default-player-transition-set`
  names role slots (+0x20 `run`, +0x24 `run-idle`, +0x2c `idle`); a
  finished start clip continues into the run role and the stop into idle.
- The states play mode-specific clips (`idle-run-f` → `relaxed-idle^run-r`,
  `run` → `relaxed-run`) from the `anim-proto-<mode>.pak` banks; all banks
  are read and filtered by the tree clips (326 player clips).
- Raw channels are `{count, names, data}`; a channel is `{u16 frames,
  u16 flags, halves}` with frame 0 `{rotation, t, s}` followed by the
  varying components (flag bit 0: one Y angle, heading π/2 − angle; bits
  3/2/4 clear: rotation, x/z, y vary). `relaxed-run` advances 48.7 m in
  12.2 s (4.0 m/s); `relaxed-idle^run-90-l` turns 90° left.
- Light tables: probes at +0x4c (positions) and +0x50 (`f32` scale and
  27 `s8` coefficients); `ldn-pub-office` 547 probes. The reflection
  environment uses the convolved irradiance (radiance clamps per channel).
  The table's local lights (18 words: colour, position, direction, type,
  intensity, cone) are identified but not yet emitted.
- `library/utilities/lib-shadowblocker` proxies (position and normal only)
  are shadow-only, as UC2's `general/shadowblocker`.
- Top-level UC3 values have no type word; `Memory::type_of` answers from
  the script-file entry, so typed lookups (`anim-set`, …) work unchanged.
- NPC animation: UC3 sets are per stance and base
  (`*sullivan-ambient-anim-set*`, `*sullivan-base-anim-set*`; the stance
  choice is not recovered, ambient is used). `anim-npc` states drop the
  stance (`s_idle`, `s_walk`); the UC2 names resolve to them
  (`StateTable::canonical`). The level manifest's `anim-*` actors are the
  NPC banks (`spawn-character` is a development list naming
  `anim-sullivan` for Cutter). Sullivan 4 and Cutter 3 locomotion clips.
- Hair fragments carry only the second UV set (0x12), used as the first;
  `…-shift` maps (hair anisotropy) are not colour maps.

Result, 1300 frames: `idle` → (W) `idle-run-f` (1.2 s) → `run` (moving
along the clip's root motion, stopping at the wall) → (release)
`run-idle` (1.8 s) → `idle`. The follow camera tracks the player. The
captured frame shows the textured office with probe-lit props and the
textured player (face, hair, shirt, trousers; close-ups with
`ND_FACE_CAMERA`; the eyes render too white); foreground props read darker than the baked background
(probe brightness not calibrated). UC2 `sham-vista-intro` with the same
input: 676 player clips, no animation errors, same state sequence.

## UC3 boot to gameplay (`crysirror play`, no start task), 2026-12-18

Implementation (formats inferred from the retail data unless noted):

- Task subnodes (0x80 bytes): start and end lambdas at +0x64/+0x68, the
  manager record at +0x6c (type word at +4, as in UC2). A movie manager's
  parameters (+0xc) are `{name, title key, title StringId, flags (+0xc),
  0, length in seconds (+0x14)}`; a message dialog holds only its message
  `StringId` (+0x10). UC3 subnodes have no runtime status record (+0x1c
  is zero on disc); one is allocated per subnode at boot.
- `modules.bin` records `{path, StringId, size, requires, exports}`; a
  module's installed requirements load first (`tasks` needs
  `nd-script-funcs`, which defines `task-play!`).
- DC modules are packed in 1 MiB steps below the package range; with
  UC3's 113+ modules the former 16 MiB windows reached 0x81000000 and
  aliased level packages (`ss-london` read as garbage).
- Menu pages are 0x4c bytes (a string pair inserted at +0x10); buttons
  keep the UC2 layout. `*messages*` (`messages.bin`) records are 0x40
  bytes with a word inserted at +0x18. Fonts come from
  `misc1/debugrenderingc.pak`; the pages are stored top-down.
- The main menu loads no world: UC3's `menu.pak` holds only 2D boards
  (the ND board and the edge shadow), and the page draws over black. The
  logo is the loose `vtex1/logo/Uncharted3-[xx-]logo-small-color.dds`
  named in the EBOOT (stored bottom-up), placed by the UC2 logo rule.
  `loading-menu-cloth` is the multiplayer loadout banner
  (`loadout-enter/idle/exit` clips), not the title backdrop. Not done: the
  `PAGE_ROOTPROFILE` chooser (`FRONT_END` widget, kind 44, with the
  `vtex1/frontend/{sp,mp,coop}-{color,bw}.dds` panels); START goes to the
  campaign page as in UC2.
- Streams are XVAG codec 8, MPEG-1 Layer III (`mpin` chunk: frame size
  +0x1c, encoder delay +0x20), in `speech/english-sp.psarc`,
  `music.psarc`, `sfx.psarc`. The stream count comes from the payload size
  (a six-channel film carries one stereo stream); music subsongs
  interleave in blocks of frame × `fmat` factor and only the first is
  played. `cpan` roles 0x40000/0x80000 are taken as surround left/right
  from their order.
- Nav meshes: `NavM` version 3, links inline after the 0xd0 header,
  80-byte polygons as in UC2. All 1704 meshes of the 764
  `*-ingame12.pak` levels parse.
- Natives: a UC3 table (`UC3_NATIVES`, handlers in `ss_uc3.rs`) extends
  the UC2 one: `is-mp-beta?` (false), `begin-/end-foreach-in-group` (the
  EBOOT takes a group lock and returns 0), `alloc-vector(3)` (the UC2
  `DcMakeVector(3)`), `alloc-point`, `alloc-quat`,
  `get-locator-position/rotation`, `set-locator-position`,
  `vector-magnitude`, `get-locator-distance-xz`. UC3 entity groups (type
  0x0372cf7e, name not recovered) list member names without UC2's paired
  word. The EBOOT registers 1536 natives; 815 are not in the UC2
  table (12 alias UC2 implementations by C name); chapter 1's modules
  call 196 unbound ones (mostly melee).

Result (input track: Enter, Down, Space): SCE/ND logos with audio (17 s;
the decode matches ffmpeg after the 1201-sample delay) → kiosk trailer
skipped by its start lambda → autosave notice → title (“Press the START
button” and legal text in the retail font) → New Game → difficulty →
`game-start/movie-intro` (`fma-placeholder`, absent and of length 0,
completed with a log line) → `ldn-montage-opening` film (skippable from
the pause page) → `pub-upstairs` with the player walking and 42
state-script processes; the task then completes and
`pub-upstairs-single-thug-fight` starts (46 s). Remaining script errors
there: the unbound NPC melee/AI natives (`npc-add-combat-contact`,
`npc-set-meleeable-state`, `npc-set-ai-mode-off`,
`npc-set-can-initiate-melee`) and `sync-vox-igc-meta-data`.

Still failing or absent, logged: camera settings (`camera.bin` records are
larger; retail defaults used), combat (`weapons` module) and the melee
natives, HUD buttons (frames named by `StringId`) and ammo, looks, vox,
explosions, character variants, `anim-sla`, the SP/MP/co-op chooser
page, the native object of tree lambdas, streamed (`animstream4`) clips
and local lights. The film audio differs from ffmpeg's decode by 975
samples (20 ms); not resolved.

## Not established

UC1 scripts (no `Dc*` natives); UC3 melee/brawl, NPC behaviour, task
progression past `pub-upstairs`; Switch builds of UC1/UC3.
