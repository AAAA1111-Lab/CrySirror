# YU-RIS / ERIS loose-source contracts

Profiles: Firstia ERIS 0.92 loose authoring layout, the ERIS β4 loose
authoring layout, and compiled `ysbin` projects (see the last section).
Runtime claims are scoped to the evidence matrix.
The instruction identity is the uppercased macro name (or a bare-text
dialogue line). Program counters are bounded indices into source
statements, excluding labels/comments, not original executable byte
addresses. The ERIS adapter does not execute arbitrary YST libraries;
compiled programs are lowered as described in the last section. The denominator of all ERIS operations is unknown.

| Input | Accepted form | CrySirror service / completion | Open |
| --- | --- | --- | --- |
| System entry | `SYSTEM_START` selects `GO[#=es.ERIS]` (β4) or `GOSUB[#=es.ERISMAIN]` (0.92), then `SCENARIO_START` | Bounded CP932 source worker publishes indexed scenario to owner; nested .txt files remain under the source root | General boot and library calls |
| Title | β4 design group and `TITLE(@L(n),-1)`; 0.92 `BTNDEF`/off-and-over images, authored `TITLE.STARTLABEL` and `TITLE.BGM` | Shared images/layers and input; β4 Start returns authored value to local, 0.92 Start selects its authored label from the fresh menu, End halts | Native load/options/hotkeys, timeout, pre-existing original persistent state |
| Branch | `GO(label)`, equality `GO.IF(@L(n)==integer,label)`, `GO.TITLE` | Resolve authored label before moving program counter | Other condition and return forms; native title reset semantics |
| Select | `SEL.GO(labels…)` then `SEL(text…)`; 0.92 basic `SEL.E` existence masks with literals or initial globals, and `AUTOCRP` with prompt terminator | Validated equal counts, shared button image/text, advance to selected source label; absent choices are not admitted | General dynamic state, timed, image, scrolling, hover or return-value forms |
| Dialogue | Simple text, one line per page | Shared text layer and next input edge | Full ERIS text-window, inline syntax, layout, backlog and animation parity |
| Background/effects | `BG`, zero `BG.CMXYZ`, `FOUT`, `FIN` | Scoped loose image, shared transition and masks, logical wait | Color/wait subselectors, 3D background depth and exact mask/timing parity not measured |
| Time/end | Bounded `WA`, `END` | Simulation clock, allowed advance edge, host halt | Complete input-skip policy |
| Audio | 0.92 title music and basic BGM/SE; β4 BGM, SE, EBGM, ESE, E2BGM, E2SE, SBGM, SSE, S2BGM, S2SE, their slots 1–4 and bounded volume/fade/loop/stop forms | Literal `$T(38,n)` directories for supported β4 banks, scoped Ogg/WAV to shared channel admission, release and stop | Track definitions, VO, asynchronous end waits, original mixer and exact timing |
| Save | Stable title, choice and text waits | Framework snapshot; reload verifies matching CP932 source before owner restore | Original save UI, physical slot bytes, effect/transient/audio restore parity |

In the β4 profile, the original background macro’s second argument is Z
depth. The stock startup logo’s depth 200 is shown flat, not as projected
equivalence. The 0.92 macro instead uses positional fade time and rule
number for its second and third operands. Transition number 0 uses a
crossfade even when its definition includes the β4.8 placeholder image.

Source evidence: [vendor manual](https://yu-ris.net/manual/manual.html) and
loose scripts in the packages listed in the
[release matrix](../validation/yuris-eris-release-matrix.md). No third-party
script bodies or data are redistributed.

## Compiled `ysbin` projects

Adapter `yuris-yst` with `config.compiled = "ysbin"`. The launcher selects it
when `ysbin/yst_list.ybn` parses as a script index, either loose, inside a
root-level `.ypf`, or inside a YPF appended to a root-level executable
(`yuris/ypf-exe`, located by the 16-byte aligned `YSER` block in the PE
overlay). Packages mount at the asset root in shadowing order: the
executable package, other `.ypf` files, then `update1.ypf`–`update9.ypf`
as loaded by 0.466 and later engines. `ysbin/yscfg.ybn` supplies the screen
size and is required. Compiled scripts are lowered to the same YST
statements as loose sources, so command semantics stay in the shared YST
runtime; lowering is not a second interpreter. Execution enters at
`SYSTEM_START` (compiled script 0 when absent).

| Container | Accepted form | Source of the contract |
| --- | --- | --- |
| YSTB layout | Releases before 0.300: 32-byte header (command size, expression size, expression offset = 32 + command size), inline commands of opcode, argc, u32 line and 12-byte descriptors. 0.300 and later: header with count; 4-byte commands, 12-byte descriptors, expression bytes and u32 line numbers | 0.285 and 0.292 loaders; 0.466/0.479/0.495 loaders |
| Descriptors | Attribute id, type (low two bits: integer, float or string result), assignment operator index 0–8 (`=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`), size, offset. Every value except `WORD` text is expression bytecode. IF/ELSE with three descriptors and LOOP with two carry branch targets after the first; plain ELSE has none | 0.495 LET handler, IF/ELSE/LOOP handlers; MIT reference below |
| `RETURNCODE` | Inline: 4-byte record (8 bytes in 0.290). Its size field 1 places `PREP[TEXTVAL=1]` before the next statement; 0 is nothing. Text fragments on one source line form one dialogue statement | 0.285/0.292 loaders; reference |
| Encryption | One 4-byte XOR key restarting at 0 in each section, recovered from the first descriptor's zero offset field. All scripts must decode and lower under one candidate | Loaders; 0.495 derives the key from a per-build string |
| `ysc.ybn` (YSCM) | Opcode table in command order with attribute names; otherwise a stock table for the release | `YSCom.ycd` order equals engine opcodes: GO=24 (0.285, 0.292), 28 (0.466, 0.479), 43 (0.495) |
| YSTB version | The SDK release number hardcoded by each YSCom, even where `YSCom.ycd` carries a shared format version (283 for 0.285, 481 for 0.481–0.493) | Nine stock YSCom.exe builds |
| `ysl.ybn` (YSLB) | Name, hash, position (byte offset before 0.300, instruction index after), script, IF and LOOP depth. MurmurHash2 (length seed), Adler-32 or CRC-32; one function must verify every record | 0.495 `sub_451E90`; real 0.255 and 0.494 projects |
| `ysv.ybn` (YSVR) | u16 count; scope (1 global, 2 static, 3 folder), a save-group byte from 0.481, script, id, type (0 = undefined compiler variable), dimensions, initial value (i64, f64 or u16-sized expression). Ids below 1000 are compiler (system) variables; the compiler reuses their undefined slots for locals | 0.292/0.466/0.479/0.495 loaders |
| `yst_list.ybn` (YSTL) | Index, CP932 path, FILETIME, variable and label counts, and a text count from 0.470. A negative variable count marks a source with no compiled script | Real projects; reference |
| `yscfg.ybn` (YSCF) | Screen size at 0x14 before 0.300 and at 0x10 afterwards | 0.292 and 0.466+ loaders; real projects |
| Variables | `@`/`$` plus `$@` (numeric as text, before 0.300), `&$` and `&@` (references, 0.300+); a lone final `&` is a reference argument | Reference; real projects |
| Static, folder and suffixed global declarations | Runtime no-ops in compiled projects; YSVR supplies them. `IFBLEND`, `DEBUGLIST`, `PREP`, `LABEL`, `RETURNBREAK` are no-op stubs | 0.495 handler table (`sub_4634D8` returns 0) |
| Labels | Case-sensitive in compiled projects; computed GO/GOSUB targets are string expressions | 0.495 `strcmp` label lookup; ERIS button code |

Name tables are generated by
`python3 -I tools/yuris_ycd_tables.py crates/crysirror-yuris/src/ybn_tables.rs yu-ris_0NNN_MMM/.../YSCom.ycd...`
and keyed by release. Witnessed SDKs: 0.255, 0.285, 0.292, 0.466 and every
release from 0.479 to 0.495 (45 revisions); 0.481–0.493 share one table.
A release without a witness uses a table only if its nearest witnessed
releases share it, or, failing that, if every type-and-dimension record of
its own `ysv.ybn` matches the table. Otherwise a system variable fails when
first lowered.

The runtime evaluates with exact 64-bit integers and doubles, the nine
assignment operators, bitwise operators and N-dimensional arrays.
Commercial 0.555 projects ship their own `ysc.ybn`; their system-variable
ids are resolved by the YSVR match above. Title-specific YPF swap tables are
not supported. Releases before 0.255 have no evidence and fail visibly.

## Script version 119 (2003 `sydxmm.exe`)

Adapter `yuris-ys119`, module `crates/crysirror-yuris/src/ys119`. The
launcher selects it when a `pac/*.ypf` package (YPF version 118, `update1`
first) holds `ysbin/yst.dat` with script version 119 and `ysbin/yscfg.dat`.
The packages mount at the asset root as fallbacks below loose files, which
is the engine's lookup order (loose file, `pac\update1.ypf`, named package).
This generation predates the `ysbin/*.ybn` layout above and has its own
fixed command set, so it is a separate VM, not a lowering to YST. Evidence:
[validation note](../validation/yuris-ys119.md).

| Item | Contract | Source |
| --- | --- | --- |
| YPF 118 | `YPF\0`, version, count, then 288-byte records: 256-byte plain name, u32 zlib flag (0/1, others fail), size, stored size, offset | `sub_468870` |
| Project files | `yst.dat` (count < 512, entry and global script, version 119); `yscfg.dat` (`YSCF0001`, mode, size, screen mode, title); `yscom.dat` (60 commands, checked against the built-in order); `ysh.dat` (globals: id, kind int/double/int64, dimensions, value) | `sub_467988`, boot |
| YSTB 119 | Header: code size, data size, data offset = 32 + code size. Instruction: u32 opcode, argc, 16-byte arguments (attribute, kind, assignment op 0–4, size, offset); expression text in the data section. GO/GOSUB carry (script, byte offset, IF depth); IF carries comparison, ELSE and ENDIF targets | `dword_573740` handlers |
| Expressions | Integer (i64), float (scalar reads through f32) and index-list parsers; `@0NNNN` ids; ids below 1000 are keys, mouse edges, wheel and movie state; division by zero is ignored | expression parsers |
| Layers | 256 × 384 grid of X, Y, W, H, mask (black opaque), A (0..256), transition rule (T, TA), blend mode, visibility; composited bottom-up over black. Masks and rules map to the shared mask filter in source space | `sub_42E5E8` |
| Text | One glyph queue; the typewriter advances double-byte w−2, single-byte w/2−1, lines h+3, with the engine's kinsoku sets and margins (0, 352). RETURNCODE marks kidoku per script, appends the line to the backlog ring and runs the TEXT line-end GOSUB | `sub_429910`, `sub_439D54` |
| Backlog | 128 slots of 512 text bytes and kinds; the line count of a slot accrues while the *next* slot is written, so slot i holds the height of entry i−1. The log page walks back from y 320 to y 80 and draws 20 px glyphs clipped to rows 40–430 | `sub_42BCCC` |
| Native screens | Mode 1 title, 2 side menu, 3 hidden window, 4 options, 5 choices, 6/7 save/load, 8 extras, 9 sound room, 10 backlog, 12 extra scenarios, 13 CG gallery, 14/15 scene galleries. They use grid rows of their own and talk to the scripts through `@01000`–`@01050`. Mode 11 (ZZZ_SHIFT) never leaves its wait state and no script calls it; it fails visibly | `sub_405F8C`, `sub_421C10`, `sub_422B7C`, `sub_425540`, `sub_426D00` |
| Saves | `save/NNN.dat`, slot = page·5 − 4 + plate (100): version 120, 80×60 BGR thumbnail (8×8 average of the scene with menus hidden), day, plate text, program state (pc, script, IF and GOSUB stacks), line mark, SELECT point, the text queue, then the story globals at 103544. Layers are not saved; POSITION_003 restores the state (the SELECT point while `@01040` is set) and the scripts rebuild the scene | mode 6/7, `sub_43F018` |
| System files | `yu-ris.dat` (0x3FC bytes, eight options at +0x100, each clamped; 0 or missing reads as 1), `save/pk.dat` (script count, 0x400 kidoku bytes per script), `save/save000.dat` (`@01003`, `@01010`, `@01016`, `@01018`, `@01019`). All three are rewritten together | `sub_467D74`, `sub_429044`, `sub_467F8C` |
| Volumes | Voices and effects play at `32·(2·option−2)`/256 of full scale (option 1 is silent); effects 900–999 and the system sounds use the music option. The music player volume is `@01011(option)`/256, set by the option screen and by BGM fades; BGM attribute 10 sets it directly | `sub_401F0C`, `sub_431810` |
| Faces | Option 5 selects 標準ゴシック (weight 400) or 標準明朝 (weight 700). They are resolved through the host font catalogue as themselves, then as ＭＳ ゴシック/ＭＳ 明朝 (Windows substitutes), then the host default with a log line | `sub_467D74` |

Gaps and deliberate differences:

- The game's encrypted launcher writes `yu-ris.dat`, and the engine refuses
  to start without it. Its first-run values are unknown, and option 1
  mutes both volumes. A missing file therefore starts from CrySirror's
  own block (music 5, voice 5, text speed 3, animation 2, gothic,
  windowed, right click hides the window, skip read text only), which
  the option screen then rewrites.
- The screen-mode option is stored but does not resize the host window.
- The sound room's "previous" with no track selected reads before the
  engine's track table; CrySirror plays nothing in that case.
- CG effects SAI, MONO, MOZA and KAKU, the VWORD command and the clock
  system variable are not implemented; no script of the witnessed game
  uses them, and each fails visibly.
