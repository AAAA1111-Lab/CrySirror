# Uncharted joint-hierarchy programs (2026-12-23)

Scope: the ICE joint-hierarchy programs stored in every `JOINT_HIERARCHY`
block (helper drivers, curves, pivot joints, segment-scale compensation and
position/rotation constraints) on Uncharted 1, 2 and 3 rigs. Before this
change, helper joints followed the bind pose or a fixed relative transform,
and every rig composed scale with glTF inheritance. Elbows, knees, shoulders
and thighs therefore stretched or clipped through clothing in motion.

## Implementation

- `crysirror-asset::rig` (shared, device-free): `JointRig` with driver
  angles, piecewise-cubic channel curves (replace or add), driven rotations
  and vectors, constants and field copies, hierarchy links with optional
  segment-scale compensation, parent-position, point and weighted rotation
  constraints, and internal joints without model nodes. GLB document extras
  `crysirror_joint_rig` carry it (ordinary and linear animation libraries).
  `anim::global_pose` composes the rig's joints whenever a model has one,
  so the renderer and every adapter pose query use the same result.
- `crysirror-naughty-dog::joint_rig`: decodes the program table of JH 1.10
  (UC2/UC3) and JH 1.9 (UC1) blocks into a `JointRig`. Command formats are
  documented in the module. Unknown commands, flags or non-quad channel
  offsets fail the skeleton load.
- `skeleton::read` attaches the rig. `scene::add_rig` maps it onto the
  document's joint nodes.

## Reference evidence

The formats and arithmetic were characterized against the BCAS20097
(UC2) `IceAnimation` SPU job, which `tools/replay_nd_joint_program.py`
runs one handler at a time. The interpreter's extended-range float mode
matches the SPU: exponent 255 is a normal number and results saturate.
Findings that differ from a naive reading:

- SdkDriversRot stores every Euler angle at the current output quad and
  advances only past selected axes. An unselected Z therefore lands one
  quad past the outputs, and later curves read it (`elena`, `marlowe`).
- SdkRunSegs output bit 1 adds to the channel. Two curves can drive one
  channel this way.
- CreatePivotJoints copies another joint's field when the source has bit 0
  clear. Header `u16` +0xe counts the pivot joints that only the programs
  use (`cruise-ship-a-containers`: 25 joints and 33 pivots).
- Parenting bit 0 selects segment-scale compensation. With it, parent scale
  moves only the child's translation. It also writes the root entry as the
  identity with unit scale.
- ConstraintRot is `normalize(Σ w · R(world space) · R(source local) ·
  offset) · post`, with per-destination post rotations (UC3 `proto`).

UC1 handlers were not replayed. The JH 1.9 records use the 1.10 layouts:
the UC1 and UC2 `proto` programs place the same commands at the same
offsets. Only the command word differs; it has no argument count.

## Compilation

- `cargo check --release -p crysirror-naughty-dog --features runtime --tests --examples`
- `cargo build --release -p crysirror-desktop --bin crysirror`

## Behaviour validation

All runs were local on macOS with user-supplied disc data. They do not
establish PS3 image parity.

| Check | Result |
| --- | --- |
| Decode every rig: `joint_rig_eval` over all dumped JH blocks (UC1 509, UC2 951, UC3 1498 packages) | All decode; rigs without programs report none |
| Rust rig against the SPU job end to end: programs 0 then 1, three random poses with unit scales, 50 rigs with SDK/constraint programs (UC2 and UC3 characters, weapons, props) and the two pivot rigs | Palette matrices agree within 8e-5 on 51 rigs. `sullivan-base` (UC2) agrees within 5.3e-4 (single-precision trigonometry in SdkDrivenRot). |
| Same with random non-unit scales 0.8–1.2 | ConstraintRot differs by up to 0.1 (one case 1.8) when the space joint's world basis carries scale. The SPU's matrix-to-quaternion step for scaled bases is not identified. |
| `library_pose … relaxed-run --rig-delta` (UC3 `proto`) | Helper joints move up to 0.32 m compared with glTF composition (knee muscles, biceps/triceps, shoulder and elbow helpers) |
| `skin_stretch hero-london proto anim-proto-relaxed relaxed-run`, UC3 | Frame 20: triangles stretched over 1.6× 137 → 50. Frame 5: over 4× 2 → 0. |
| Same for `relaxed-idle^run-90-l` frame 5 | Over 1.6×: 181 → 146. Over 4×: 2 → 0. |
| `skin_stretch hero-default proto anim-facility-0 hero-turn-idle`, UC1 | Over 1.6×: 503 → 429. Over 4×: 42 → 40. The remaining 4× triangles occur with and without the rig. |
| `crysirror play` UC3 `--start-task pub-upstairs`, headless, 300 frames | The player rig (232 joints, 12 steps) is evaluated in the render path |
| `cargo test --release -p crysirror-asset` and `-p crysirror-naughty-dog --features runtime --lib` | 44 and 504 passed |

Open items: the SPU behaviour for scaled constraint spaces; the UC1
handlers themselves; `SdkDrivers`, `SdkCopy*`, `SdkRunBaked`,
`ConstraintAim` and `PatchConstraintData` (no shipped program uses them;
decoding fails visibly); and the runtime weights that `PatchConstraintData`
could set.
