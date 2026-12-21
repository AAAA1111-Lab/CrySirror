# YU-RIS / ERIS loose-source contracts

Profiles: Firstia ERIS 0.92 loose authoring layout and the ERIS β4 loose
authoring layout. Runtime claims are scoped to the evidence matrix.
The instruction identity is the uppercased macro name (or a bare-text
dialogue line). Program counters are bounded indices into source
statements, excluding labels/comments, not original executable byte
addresses. The adapter does not execute arbitrary YST libraries or
binary programs. The denominator of all ERIS operations is unknown.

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
