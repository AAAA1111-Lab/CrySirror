# YU-RIS / ERIS loose-source contracts

Profile: Firstia stable Beta 4.7 (0.479/0.14), loose CP932 scenario.
The instruction identity is the uppercased macro name (or a bare-text
dialogue line). Program counters are bounded indices into source
statements, excluding labels/comments, not original executable byte
addresses. The adapter does not execute arbitrary YST libraries or
binary programs. The denominator of all ERIS operations is unknown.

| Input | Accepted form | CrySirror service / completion | Open |
| --- | --- | --- | --- |
| System entry | `SYSTEM_START` selecting ERIS, `SCENARIO_START` | Bounded CP932 source worker publishes indexed scenario to owner | General boot and library calls |
| Title | Stock design group, named images, coordinates, first-run local branch; `TITLE(@L(n),-1)` | Shared images/layers and reported input; Start returns the authored number to that local, End halts | Other title controls, timeout, pre-existing original persistent state |
| Branch | `GO(label)`, equality `GO.IF(@L(n)==integer,label)`, `GO.TITLE` | Resolve authored label before moving program counter | Other condition and return forms; native title reset semantics |
| Select | `SEL.GO(labels…)` then `SEL(text…)` | Validated equal counts, shared button image/text, advance to selected source label | Disabled, timed, image, conditional, scrolling, hover or return-value forms |
| Dialogue | Simple text, one line per page | Shared text layer and next input edge | Full ERIS text-window, inline syntax, layout, backlog and animation parity |
| Background/effects | `BG`, zero `BG.CMXYZ`, `FOUT`, `FIN` | Scoped loose image, shared transition and masks, logical wait | Color/wait subselectors, 3D background depth and exact mask/timing parity not measured |
| Time/end | Bounded `WA`, `END` | Simulation clock, allowed advance edge, host halt | Complete input-skip policy |
| Audio | Plain `BGM`, `SE`; this adapter bounds optional fade/loop parameters | Scoped Ogg/WAV to shared channel admission, receipt, release and stop | Advanced rule, channels, voice, native clock/parity |
| Save | Stable title, choice and text waits | Framework snapshot; reload verifies matching CP932 source before owner restore | Original save UI, physical slot bytes, effect/transient/audio restore parity |

The original background macro’s second argument is Z depth. The stock startup
logo’s depth 200 is shown flat in this profile; this is a known visual
limitation, not projected equivalence.

Source evidence: [vendor manual](https://yu-ris.net/manual/manual.html) and
loose scripts in the vendor β4.7 sample package listed in
[dated validation](../validation/yuris-eris-beta47.md). No third-party
script bodies or data are redistributed.
