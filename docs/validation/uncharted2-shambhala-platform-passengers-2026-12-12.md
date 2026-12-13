# Chapter 25: passengers left behind by the collapsing terrace

**Reproducer:** BCAS20097, CrySirror direct original checkpoint
`sham-vista-building-collapse`, fresh private save, no controller input,
720p / 16 ms simulation tick. The reported 12 s silent recording selects
ticks 28–776 (stride 2); tick 322 is approximately 4.70 s into that file.
This is **not** evidence that walking in from the chapter entrance fires the event.

## Evidence from the disc

* `sham-vista-ingame10.pak` parents both `continue-chloe-sham-24` and
  `continue-elena-sham-23`, and `npc-sham-vista-{5,6,7}`, to
  `sham-plat-1`. The five records are not inferred from their proximity.
* `sham-river-platform.pak` ships TAG_INT `parenting_joint_name`, payload
  (offset 0x85f88) 0x87f13bc2, the StringId of `main`, skeleton joint 5.
  There are 17 foreground collision records. Binding zero uses joint 0;
  record 4 uses joint 5 and includes the walkable stone under Drake
  (triangle 194). These joints move independently. For example, during
  the critical span a corner of triangle 194 moves from
  [-119.31, 43.32, -75.60] to [-108.76, 43.10, -75.34], while a corner
  of root-joint triangle 58 remains [-107.5, 44.2, -83.6].
* EBOOT 0x47928 compares the actual TAG_INT name at 0x47f6c (TOC
  literal address 0xAEDAB8 = `parenting_joint_name`) and stores the
  payload in the art-group record +0x538. During foreground creation,
  0x399EE0 reads this field when the caller has no resolved explicit override;
  0x917F0 resolves the joint, and the 192-byte foreground record whose
  descriptor (+0xB4) has that joint at +0x20 becomes collection[8].
  0x396EF0 reads this index. 0xE2858 obtains the binding for the platform
  controller, 0xE2E40 registers passengers, and 0xE2248 applies the
  relative transform to still-bound passengers. A named joint is not
  the array index or the visual actor's outer placement.
* The slide starts at 1.296 s; the script requests loss-of-balance reactions
  at 1.472 and 3.744 s. Drake's 1.40 s in-place full-body clip in the latter
  group has no explicit action-point locator. No need to change the clip,
  teleport anyone, or replace gravity, collision or camera settings.

## Runtime failures and corrections

**Drake (P95).** While ordinarily standing the controller already rode the
actual rigid support. An unlocated full-body scripted reaction instead cached
a world-space origin for the entire clip. Platforms and their passengers could
also be sampled in arbitrary hash-map order. Pose the platform first, and
keep the starting clip origin in the actual supporting body's frame. Do not
rebase an explicitly located/bound clip; an additive reaction does not own
the root. With identical checkpoint and input, at tick 322 (5.152 s)
the old handoff recorded [-111.56, 43.09, -73.25], with no floor. P95
hands off at [-102.08, 42.57, -70.59], with floor 42.53; tick 360 still
rides the moving body. The following no-input death is a separate event
(`hero-multi-death-front` at 5.776 s even on the platform); a red frame or
respawn alone cannot diagnose falling or complete combat.

**Explicit child actors (P96).** The old child-spawner code transformed
visual pieces relative to the stationary outer node, and left the NPC
simulation root behind. Read the original parenting-joint tag and select the
matching registered rigid record. Use that same transform to carry agent
roots and render pieces during free locomotion and unlocated scripted
reactions; avoid applying it again while a clip owns the root. Keep explicit
action points, detached children, and the zero-binding fallback separate.

The installed regression
`installed_shambhala_platform_carries_five_spawners_on_named_main_not_root`
reads the original files and checks all five spawner records, the real tag,
joint and record count, and independent rotation/translation of the chosen
binding while joint 0 stays fixed. This component test alone is not frame
or combat acceptance.

**Observed P96 checkpoint result (not original console footage).** At tick
322 compare the final GPU-posed ankle joint of each actor in X/Z against the
original posed triangles of the named joint, not against the body AABB or a
static floor. Before the changes, no actor had either ankle projected on this
moving main deck. P96 puts both ankles above the main deck for Drake, Chloe,
Elena and soldier 5. Drake's physics root is 0.019 m from triangle 194. The
companions' ankle distances range 0.22–0.46 m while stepping, and soldier 5's
are 0.17 / 0.28 m. An ankle is not a shoe sole; this does not prove accurate IK.
The no-input P96 run still ends in a death (5.168 s), not proof of successful
gameplay.

Soldier 6 is commanded to die at 1.488 s after his separately located fall
clip; treating every off-deck NPC as a standing bug would be incorrect.
Soldier 7 is a distinct unresolved case: both ankles initially project onto
triangles 194/195 at 1.456 s; the selected 1.472 s backwards reaction takes
the pelvis about 2.18 m across the moving deck by 2.880 s, when only the left
ankle still projects onto triangle 169. By 3.728 s both are off the main deck.
This was measured in the deck frame from the three vertices of original
triangle 194 and final GPU bones; motion of the platform was removed. It does
not establish that the original PS3 chose the same reaction or that the
subsequent state is correct. Original script, not a fixed NPC placement,
starts the second in-place reaction at 3.744 s. Retain the unresolved support
handoff; never pin a scripted falling actor to repair it.

Evidence under `p95-float/p96`: `run.log`, `probe/contact.json`,
`cliptrace/run.log`, `feet-{92,181,234}/probe`, `check-crossing.py` and
`foot-crossing.tsv`. Both real package regressions passed (named Shambhala
joint and live train region); ordinary library tests: 145 passed, zero failed.

### Continuous entrance: the first and second collapse animations use different frames

Starting at the actual Chapter 25 vista task (`sham-vista-intro`), the ordinary
keyboard route in `tests/data/shambhala-vista-to-collapse.json` goes around
stone edge #67, down the original steps, around the tree, and jumps the gap;
it does not change the stage or move an actor directly. At 52.384 s Drake
enters retail region 5482. At 52.400 s the first authored 9.60 s group starts;
at 62.000 s the director changes to `sham-vista-building-collapse`, 82.192 s
to the post-collapse task and 97.120 s to the courtyard intro. This is not the
same starting state as directly loading the building-collapse checkpoint. It
does not prove the companions traversed the entire entrance, that the full
courtyard movie returned control, or that all the soldiers remain supported.

At phase 3.856 s of the second platform animation, the direct checkpoint's
triangle 194 is around (-108.76,43.10,-75.34); on the ordinary entrance it
was (4.87,0.42,7.63). The offset equals the original unparented spawner
`sham-plat-1` origin (-113.6275,42.6742,-82.9697), rather than a physics drift.
The first group is authored with absolute motion; its zero animation base is
valid, but the director later calls `get-spawner-locator` to start the second
group. The port returned the animated actor's live transform instead of its
authored *spawner*. The original `0x14bf58/0x14c138 -> 0x7fa3c` tests parent
at +0x40; for an unparented record it combines its own position with the level
group origin and copies its authored quaternion. It never queries the active
actor on this branch. The port now returns the already world-resolved archive
placement there; querying the actor itself still returns live animation.
Regression: `installed_shambhala_spawner_locator_does_not_follow_its_own_animated_root`;
the original archive regression and 145 ordinary library tests passed.

**Release, matched original input, not console footage.** Ground body 311,
triangle 194, first vertex (meters, world space, rounded):

| Ordinary vista sample | Ground vertex | Drake physics root | Camera eye |
|---|---|---|---|
| 61.984 s, outgoing clip 9.584 s | -122.20,44.00,-86.07 | -110.44,43.76,-83.79 | -129.59,47.15,-82.42 |
| 62.000 s, incoming clip 0 | -122.20,44.00,-86.07 | -114.72,43.86,-84.65 | -129.59,47.14,-82.42 |
| 62.016 s, incoming clip .016 | -122.20,44.00,-86.06 | -114.72,43.89,-84.65 | -105.69,51.12,-86.56 |
| 65.856 s, incoming clip 3.856 | -108.76,43.10,-75.34 | -102.08,42.57,-70.59 | -102.75,44.43,-67.71 |

A paired input changed only the rightward movement key, held immediately before
the transition. At 62.000 s the two player positions are bit-identical; at
62.016 s the rightward-input root is (-114.74181,43.88569,-84.64639), already
0.02267 m from the no-input root. The platform and camera are unchanged between
these inputs. Thus 62.016 s is the first observed responsive movement tick;
renderability or the mask value alone is not evidence of regained control.

Static terrain body 0 triangle 18420 maintains the same point
(-130.374,35.330,-94.060). At the matched 3.856 s instant the old ordinary
camera was (10.36,1.96,15.37), near the erroneous world origin. The physics
floor at the corrected Drake root is 42.53. The actor's bent pose still places
its ankle joints 0.49/0.51 m above triangle 194; a root touching the deck
does not certify feet or performance parity.

The outgoing to incoming shot also moves the *rendered* pelvis from
(-110.41,44.76,-83.86) to (-114.79,44.87,-84.68) while the floor stays put.
At exactly 62.000 s retail task 660027cc calls get-spawner-locator
(continue-player-sham-22 = f00b081b) and animate(player,bindpose, that locator,
option 12 = true). The latter spawner's original archive position is precisely
(-114.7185,43.85955,-84.64660). This proves the placement request; not that
the original PS3 shows a pop. Check the preceding animation and camera cut
against console video, rather than adding an interpolation to original data.
With no new input after tick 3540 this fixed-position scene eventually kills
Drake; this is not proof of a regression or of slide completion.

**Ordinary companion navigation.** Original one-metre up/drop and half-metre
drop use separate per-character placements/clips. The follow implementation
formerly stopped again when its feet passed microscopically outside polygon
27. On the archived geometry Chloe's XZ offset from the closest edge was
0.0000067 m and the vertical error less than 0.000002 m. The port demanded
strict start containment even though the original locomotion path finder
(0x2aef88 -> 0x2bb6d0) can recover the start on the *current* mesh. Reuse
the already implemented native same-mesh start recovery without connecting
disconnected islands. An original-package regression reproduces and recovers
the two exact stops. On the same continuous input both move beyond x=-171,
perform their genuine one-metre drop animations (45.440/45.600 s), and are
still approaching the player on nav mesh 3 before the scene takes control.

**Different remaining failure inside the shot.** On the ordinary non-checkpoint
route Chloe and Elena start at unparented spawners. The begin-collapse and
handoff place them over the deck (ankles within 0.03–0.20 m). The original
second-stage continue locators for both are children of sham-plat-1, whereas
their original birth records remain unparented. At 65.856 s on P98 their
ankles instead project 1.70–2.24 m above the closest original collision
surface (side surface 105, no main floor beneath them). Check their *live*
support separately from an NPC explicitly born on the deck. No global gravity
change, ground snap, or fake reset of the two cast members. Natural control
after the slide and support of the independent scripted soldiers remain open.

**Live passenger diagnosis (P100).** Native 0x1abf28 can replace a living
actor's current space from a new foreground object; 0xf47f8 removes the old
registration and registers the passenger with the new platform controller
(0xe2e40). A birth parent is therefore not an exhaustive passenger list.
Capture a true walkable-main-rigid contact before the foreground animation
moves, then apply that rigid's delta to the free NPC root without flattening
or replacing authored motion. After the actors' respective located bindpose
placements, both are over triangle 194: the signed root-floor differences at
the first stumble (62.176 s) are Chloe +0.043 m and Elena +0.013 m. At
63.456 s the original leftward Chloe clip has raised that to +0.209 m
above triangle 196 of the same rigid; Elena's backwards clip ends within
0.002 m of triangle 179. Requiring the *first contact* tolerance on every
subsequent tick discarded Chloe's real moving space while this step finished.

Actual visible-mesh vertex check: with `ND_POSE_PROBE_DIR` set, optionally
provide `ND_PROBE_FOOT_ENTITIES` (comma-separated runtime entity IDs).
It evaluates the display LOD's indexed vertices influenced >=50% by the
left/right ankle, foot or toe, with the actual four-weight palette, morphology
and render transform, excluding hidden / shadow-only meshes. This measures
3D geometry selected to render, not screen-pixel visibility. Use
`tools/measure_nd_deck_shoes.py PROBE ENTITY...` on the resulting files.
At 65.856 s with the first contact-only change, all 94 left and 116 right
Elena vertices project on the main deck (minimum +0.169/+0.146 m). Chloe
still had zero of 135 left and 158 right above it. Drake's local minimum was
-0.021/+0.082 m. A different follow-up reaction was selected on the moved
platform; these are matching platform time / input, not necessarily identical
body poses. The isolated main NPC rig has only 5–8 weighted points per side:
do not mistake the rig proxy for the soldier's visible body/boots assembly.

### P101: register the moving contact for its actual lifetime

The native controller retains the registered platform space throughout the unlocated
stumble. The port now retains this space across a temporarily raised alignment root.
When ordinary locomotion resumes, carry only while the actual supporting body and
rigid beneath the living actor still match. An explicit locator, detach or level
reset ends the registration; no extension of the first-contact tolerance.

Same ordinary chapter entry and input, lowest rendered ankle/foot/toe-weighted
vertex over the **posed main deck**, left / right in meters (negative means below):

| Route time | Chloe | Elena | Drake |
|---|---:|---:|---:|
| 62.176 s | +0.079 / +0.034 | +0.024 / -0.021 | +0.348 / +0.305 |
| 63.456 s | +0.245 / +0.200 | +0.017 / -0.033 | +0.338 / +0.312 |
| 64.432 s | +0.229 / +0.210 | +0.008 / -0.026 | +0.344 / +0.328 |
| 65.856 s | +0.332 / +0.345 | +0.107 / +0.102 | -0.021 / +0.082 |
| 66.768 s | +0.319 / +0.348 | +0.100 / +0.098 | +0.352 / +0.385 |

At 65.856 s P100 lost Chloe's left 135 and right 158 weighted foot vertices
outside the entire main deck. P101 keeps all 293 over the deck. This **does
not** cure vertical clearance: both shoes are still about 0.33 m high after her
second stumble. Repeating the *actual video checkpoint* at tick 322 independently
gave Chloe +0.337/+0.310 m, Elena +0.116/+0.113, Drake −0.020/+0.082. Direct
soldier 7 is still off the main platform; see its specific backwards reaction above.
Do not infer ground adhesion or combat parity from the successful rigid registration.

Native grounding lead: BCAS20097 original instruction addresses 0x1af55c and
0x1af86c load the two distinct AdjustToGround diagnostic strings via the original
secondary TOC at 0xda5930. Both are in the same routine 0x1aec80 called from
0x1b0150, where grounding helper 0x1aa760 produces a corrected position.
The instantaneous reset branch and weighted difference branch are distinct;
the latter queries 0x2ec578 with mask 0x10, mode 2. This is a separate stage
from passenger registration. These static callsites alone do not establish
which weights or contact samples Chloe had on PS3 at this instant; do not
repair by subtracting a fixed world Y or by globally pinning feet.
Four installed original-data regressions and 145 library tests passed. Retained
evidence: `p101-contact-lifetime/{actual.log,feet.json,matched-*,ground-xrefs.txt}`.

### Original NPC adjust-to-ground: executable controls

BCAS20097 0x2e3610 copies a 0x48-byte state record to the active animation
entry +0x6c. The original state flags (+0x0c) therefore become entry +0x78.
0x2ec578(mask 0x10, mode 2) reads each entry's actual flag at +0x78 and
weight at +0xe4. Original animation-state list (+0x328) is distinct from the
SimpleAnimator one-shot clip list (+0x34, 0x2de078).
The four base states actually observed for the two companions on the ordinary
entry route are original `anim-npc.bin` ambient idle 0x50200, combat-gunout
idle 0x38200, walk 0x58000, run 0x458000. All return suppression weight 0
from the original PPU; a control state carrying 0x10 returns 1.

`tools/replay_nd_npc_ground_adjust.py EBOOT.elf anim-npc.bin` runs the intact
0x1aa760 and 0x2ec578 routines in isolated PPC RAM. Given a confirmed ground
contact, non-reset ordinary mode, start (0,1,0), requested (0.02,1,0)
and floor Y=0.98, return is (0.01414214,0.98585784,0). The direction
points at the requested X/Z and physical hit Y but its length is capped at
the original motion distance. Stationary actor 0.2 m above the test floor
returns unchanged; only with native +441 reset set is it set down immediately.
These are verified original calculations, not evidence of a particular PS3 clip
or a complete NPC/IK implementation.

A separate direct-checkpoint GPU readback (draw+opaque-eye-depth, actual
sham-river-platform stone tile material, 6479 interior samples projected onto
the posed walkable main): tile minus collision median −0.004 m, interquartile
−0.028 to +0.004 m; 262 tile samples near Drake median −0.007 m. No tile from
this material was visible directly around Chloe's feet in this camera. The
render clock read 5.120 s vs simulation 5.152 s: pairing the same rendered
shoe geometry with the 5.120 s collision instead changes Chloe's clearances
by only ~2 cm (0.316/0.289 vs 0.337/0.310 m). Do not claim that a
thirty-centimeter clearance is an exact PS3 discrepancy without matched
console evidence.

### Ordinary supported NPC step: actual moving-rigid validation (P102)

The grounded ordinary branch above is now consumed for an alive, non-detached
NPC on the *contacted* foreground during unlocated full-body motion. Previous
corrected and authored roots are kept in the moving rigid's local frame; an
explicit locator, unknown/suppressing state or absent original contact is not
a license to ground actors. Four installed original-file regressions and 146
library tests pass. Real M4 Max / Metal vertex and collision measurements, in
meters from the actual skinned shoes (left/right minimum) to main deck:

| Entry / seconds | Chloe P101 | Chloe P102 | Elena P102 |
|---|---:|---:|---:|
| Normal vista / 64.432 | +.229 / +.210 | +.022 / +.003 | +.007 / -.026 |
| Normal vista / 65.856 | +.332 / +.345 | -.001 / +.012 | -.010 / -.016 |
| Normal vista / 66.768 | +.319 / +.348 | -.016 / +.013 | -.018 / -.020 |
| Direct collapse / 5.152 | +.337 / +.310 | +.004 / -.023 | -.001 / -.004 |

Drake is unchanged at both matched 3.856 s samples. This is a *companion*
correction. The two visible screen-left bipeds in the direct checkpoint at
tick 322 are soldiers, not Chloe/Elena (both project outside the shot).
Armor body and second soldier body were identified using opaque GPU draw ID +
eye depth. The soldiers' sparse base rigs are NOT sole measurements; do not
infer that these onscreen soldiers were fixed from the companion table above.
Evidence next to P101 baseline: `p102-ground-step/{feet.json,matched-*,direct-depth-322}`.

### Vista soldiers: actor state, support and heading (P103–P108)

The direct checkpoint and the ordinary entrance are distinct. In the former
the armored NPC on screen left (#7, a1035fd1) never plays the 13.2 s authored
sol-building-collapse-d animation that started at 52.432 s in the latter.
The shared 0x677b30 selector is **directional**. Direct start: the spawner
set yaw to 120 degrees, then our line-of-sight path changed the actor body
to 161.4 degrees, across the 135-degree selection boundary. The backwards
reaction left the main deck. A walkable ray on a disjoint broken piece is
not proof that the main deck supports the actor.

* 0x25ecc0 / 0x25ec44, 0x200a88 and 0x202060 select the Soldier animation
  profile from the installed archetype and primary skill. The old placeholder
  animation set names were absent on disc. The installed test checks actual
  combat idle binding, not just presence of a rig.
* 0x1ca208 / 0x1b9418 use a cached probe at the previous location. A hit
  resolves a named support via 0x1abf28, not the struck mesh fragment; a
  static hit clears the frame. A miss retains the space. 0x1af4ec / 0x1aa760
  distinguish free fall, suppressed controllers, and supported movement.
  The native unsupported branch uses the previous X/Z, not unchecked authored
  horizontal motion. Retained movement and contact improvements alone did
  **not** fix the direction selection.
* 0x1aec80 / 0x1aef48 / 0x1afa08 evaluate the state flags masked by 0x20c.
  With the direct checkpoint headings, the original PPU fragment preserves
  120 degrees for the stationary state and carries a 6-degree animation delta
  as 6 degrees, unlike the walk control. Replayed with
  `tools/replay_nd_npc_ground_adjust.py` (including 72 heading cases).
  Line of sight is not permission to orient a stationary body. No authored
  heading, clip choice, or contact position is hardcoded in the adapter.

M4 Max release, no new input after the ordinary entrance input track;
checkpoint starts with no input. Direct now selects the **right** clip at
1.472 s and an in-place clip at 3.744 s. In the ordinary route #7 selects
right twice. Signed root-to-posed-deck heights from
`p108-turn/evidence.py` with rig/world and contact diagnostics, meters:

| Route / tick | #7 | #5 | #6 |
|---|---:|---:|---:|
| direct 320 | -.00003 | -.00007 | +.38772 |
| direct 322 | -.00001 | -.00007 | +.38772 |
| direct 324 | .00000 | +.00007 | +.38774 |
| direct 342 | -.00006 | -.00009 | +.38802 |
| direct 394 | -.00002 | -.00056 | +.38975 |
| ordinary 4117 | +.00001 | +.00001 | +.38774 |

At direct 322 the #7 root now belongs to main triangle 169; one foot extends
over the edge. Do not compare these roots to the former 3.26 m **visible
boot** measurement as if both were shoes. The #7 ordinary sparse soles are
+.047 / +.038 m. The P102 ordinary 65.856 s companion result is preserved.
148 default library tests plus 5 selected installed regressions passed.
#6 has a separate scripted death and presentation issue. No claim of complete
gameplay, exact two-foot contact, or level completion from these probes.

### P109–P110: request phase and weighted motion (supersedes P108 results)

BCAS20097 ss-sham 0x13cac requests the collapse clip with a source locator
and option 5 = 0.8. The 0x2da900/0x2db0c4 builder writes the normalized
start at request +28. The first sample of #6's 13.2 s clip is 10.56 s,
not zero. Confirmed 10.72 s at direct 1.456 s. This changed the direction
of #6's first response, and #7's second stagger then selected a different
variant from the shared random sequence. P108's contact result did not
generalize: the second response ended near a steep side, not a walkable
top. The original installed nav query also permits the final point; the
edge is not a reason to clamp, change the selected action or move a shoe.

In the original, 0x1aec80 reads the active state (+12, via 0x2e4828).
Installed anim-npc full-body and full-body-AP states have flags 0x1070
and 0x1074. The animation controller (0x1ac150, 0x2e2728, 0xe5a28) also
blends **per-step motion**, not just the rendered local pose. The 0.2 s
stagger blend contributes 8% after 16 ms. Replay with
`tools/replay_nd_npc_ground_adjust.py` checks 14 motion blend cases,
7 phase cases, 4 health cases, and later 24 Dead handoff cases.
These are isolated original PPU paths, not PS3 video measurements.

M4 Max release, fixed 16 ms, same two entrances and input as above.
Signed heights to the posed deck (root, metres) after restoring the
motion blend and state flags:

| route / ticks | #7 | #5 | #6 |
|---|---:|---:|---:|
| direct 294 (4.704 s) | +.02321 | +.02196 | +.38769 |
| direct 322 (5.152 s) | +.02238 | +.01843 | +.38772 |
| direct 394 | .00000 | +.00001 | +.38975 |
| ordinary 4117 (65.856 s) | +.13085 | +.11201 | +.38774 |

At direct 322 all 16 sparse #7 shoe samples now project onto the deck;
the lowest on each side is +.083 / +.255 m, not a two-foot stance.
At 394 they are +.060 / +.020 m. At ordinary 4117 Chloe and Elena
still have samples within 2 cm. The ordinary #7 discrepancy remains.
150 default tests and 5 selected installed tests passed. Neutral input
after the entrance track still led to player death (normal 67.552 s,
direct 6.240 s); this does not demonstrate live passage to the courtyard.

The remaining #6 height in this run is **not** a normal passenger:
ss-sham calls npc-die at 0x13cbc after the stagger replaces wait-animate.
After that track ended its outfit was still driven by combat idle and the
non-agent branch attached it as scenery using the spawner transform.
The 0x22b8b8 / 0x1b738c / 0x1bb0f0 / 0x1b98f8 path instead checks
physics eligibility and controller completion before handing the last
keyed pose to dynamic slot zero (0x1b6b48 → 0x3e050 → 0x3cd458).
That is a separate handoff problem, not a reason to offset all actors.

### P111 / P113 / P114: separate #6's scripted death from the live actors

P112 was the independent title regression, see the campaign acceptance log.
The no-impulse, non-suppressed call to `npc-die` here ends the actor's
active AI; it does not turn it into scenery. Its final animation still
runs before releasing the main rig. The BCAS20097 Dead path checks the
actor class, eligibility, delay and busy slots, not just elapsed clip time:
0x1b9f84..0x1ba050 → vslot 0x138 → 0x1b6b48 → 0x3e050 → 0x3cd458.
The actual handoff from these two paths was at age 43 ticks, with both slots
idle, at 2.176 s direct and 62.880 s ordinary. The two incoming pelvis
samples agreed within 0.1 mm. These are adapter observations, not a claim
of measured console timestamps.

For npc-normal-base, the installed character pack supplies 17 capsule bodies,
16 joints, and 16 simple animation mappings plus a chain. The installed-data
regression checks the bind reconstruction (<1 mm, <0.1 degree), continuity
of the release pose and gravity. The dead actor's body, outfit and accessories
now use that rig's motion, not a live idle over the authoring locator. Static
terrain is identified by triangle coordinates, not cached BVH indices.
Registered moving fragments retain their independent kinematic transforms.

For all eight limited cone joints, atom +0x110 selects A.x vs B.x and
+0x124 selects A.x vs B.y with the perpendicular mode. Original PPU
0x9cccdc / 0x9ce318..0x9ce3d8 measures the angle between these axes then
uses the selected sign and offset (0xe112f4 / 0xe112f8). In the 16-case
isolated sweep, ±0.31 rad gave +0.30483 rad for cone, ±0.30483 rad for
plane. This is not a second symmetric swing limit. The Rapier constraint
uses the complementary angular interval without a duplicate pivot. This
does not reproduce all Havok solver behavior or its angle approximation.

Release SHA-256 `b0776ec79579a50612f1fb56130376e22558cf8e7fea88708d1a9ee3f882aa53`.
Reproduce each row with a fresh temporary directory. For the direct rows
use `--start-task sham-vista-building-collapse` **without** the input track;
for the ordinary rows use the invocation below, replacing 4117 as needed:

```sh
out=$(mktemp -d)
mkdir "$out/probe"
ND_CONTACT_LOCATOR=npc-sham-vista-6 ND_TRACE_NPC_SUPPORT=npc-sham-vista-7 \
ND_POSE_PROBE_DIR="$out/probe" ND_PROBE_FOOT_ENTITIES=278,284,346,367,368 \
ND_CONTACT_RADIUS=32 ./target/release/crysirror play "$UNCHARTED2_ROOT" \
    --headless --no-audio --data-dir "$out/save" --frames 4117 \
    --start-task sham-vista-intro \
    --input-track crates/crysirror-naughty-dog/tests/data/shambhala-vista-to-collapse.json
python3 tools/measure_nd_dynamic_contacts.py "$out/probe"
```

Smallest capsule separation from exported solid triangles; negative = overlap.
These are neither boots nor roots nor a test that the triangle faces up.

| route / ticks | #6 capsule | surface / triangle | separation (m) |
|---|---:|---|---:|
| direct 322 | 13 | sham-plat-1 / 194 | −.027145 |
| direct 394 | 8 | level / 29416 | +.011469 |
| ordinary 4117 | 15 | sham-plat-1 / 80 | +.009786 |
| ordinary 4289 | 9 | sham-plat-1 / 102 | −.001619 |

Thus there is actual motion and support after release. The direct route
still has transient overlap. The two paths do **not** necessarily leave
the body on the same fragment. This is an isolated actor simulation,
not shared scene-wide corpse interaction or retail removal parity.
The ordinary route with no further player input entered the player's
death animation at 67.536 s, before the last sample. No natural traversal
to the next area is claimed.

Direct 322 and ordinary 4117 reproduce the P110 #5/#7 measurements above.
At ordinary 65.856 s #7 is in idle with local Y .840218, sensor Y .709240
and zero proposed displacement. The isolated stationary PPU control does
not snap, so the remaining discrepancy cannot be solved by arbitrarily
setting its feet on the triangle. 152 default library tests, 7 selected
installed tests and 5 joint tests passed on P114.

### P115 — unlocated script ownership, not lifetime of the rendered layer

The new checkout head was bba24e811ed7a8a30a9afe452c2b0028bd4218fe. No
ND/physics changes from 11cee63f were in that commit. This is the dirty
working-tree release, not a claim that all these changes are in Git:
P115 executable SHA256 055072aca9ea75f3dd949719f29cbe0caa8cbf4f2be0efcbdbeef001e2c68b57.
The same script, adapter, NPC, SS, physics and combat sources were hashed
again after the replay (p115-controller/identity and targets.sha256).

In 1B644C component 24 is built by 230F5C, with final vtable D68C48.
7C19B0 starts the controller even when there is no action point. Its +1C
and +20 slots (230E10/230DE0, 1A3E14/1A3D6C) set/clear actor+512. 1CE564
then skips both existing autonomous skill dispatch and new selection.
This is not a blanket prohibition on sensing, advancing timers, explicit
script actions or incoming damage. 7C0A30 and 7C35F0 release ownership
during the outgoing blend, not when the last visible pose disappears.
The PPU fixture exercises the set/reset and both dispatch branches with
and without a current skill: six cases in replay_nd_npc_ground_adjust.py.

On the 4,289-step ordinary route use ND_TRACE_COMBAT=1,
ND_TRACE_NPC_SUPPORT=npc-sham-vista-7 and ND_TRACE_TRAIN_ROUTE=1.
Both live Soldiers here get the same action at 62.176 and 64.448.
The measured exclusive intervals were [62.176,62.992) and
[64.448,65.264). Convert two-decimal timestamps to their nearest 16 ms
tick before comparing. P114 had 6 autonomous events during a visible
script, but **4** inside the exclusive intervals. P115 had **0** inside.
Events in the outgoing blend are valid. Combat event counts can vary
across runs: the combat RNG is seeded but agents use HashMap iteration.

All four P114 contact probes reproduced, including the residual ordinary
foot gaps. 154 default tests and 7 selected installed tests passed.
Continuing on foot with W held at ticks 3876..4060 after the existing
shambhala-vista-to-collapse.json prefix, one run reached the third reaction
and lost the moving support as its clip ended (70.224 s), then fell to
death at 75.568 s. Input track SHA256
46c1e82c04749b4eb57ef5356f1f3afb16f3707c9e7f5218bbc7eb17e1c9efc5.
This is not proof of survival on every attempt or passage to the courtyard.

### P116: player support registration during the third stagger

Build-start base bba24e81, dirty main, M4 Max, desktop release SHA256
40d3bc8f136b7983a0b6ae29e3203b96f052946257472c328e6b3924423e500e.
A concurrent unrelated merge advanced HEAD to 4e861bdb. No tracked changes
to the adapter or physics crates between these two commits. The source
hashes checked before and after the build matched.

The player was losing its reference frame after the third stagger.
BCAS20097 4FE68C → 542CAC → 5420E4 (also 63B840) runs the support query
independently from the walking controller. 54204C obtains the current
position plus controller delta. 542170/54250C supply the single-player
displacement. 5421A4..542248 perform a down sweep (+.5, -.85, radius .4,
filter 26), not a landing test. 6C5258 → 6C4620 → 6C3CA0 returns the
closest shape; 542280..5425A8 consults result flags (+32 bit 6), body
(+44) and owner (+52), and hands the parent to D72488+CC → 577DFC →
F47F8. The isolated PPC replay (tools/replay_nd_npc_ground_adjust.py,
player_support) checks the query geometry and four result paths: miss,
skip, moving, nested. This is not a complete Havok or frame replay.
The current adapter only **retains** an existing rigid group when the
centerline and closest sphere hit agree; it does not infer an unrelated
new group. Landing distance and acceleration are unchanged. Unit test:
player_registration_above_deck_does_not_snap_or_bridge_to_other_geometry.

With P115's exact W input, 16 ms steps, 6100 ticks, ND_TRACE_TRAIN_ROUTE=1,
ND_TRACE_NPC_SUPPORT=player, ND_TRACE_COMBAT=1 and ND_TRACE_ENCOUNTER=3760:6100,
the player emerged over main-deck triangle 194 (owner 311, group 4) at
70.224 s: ~.20 m above the moving plane. At 70.384 s the prior build was
.542 m above the plane. Here the parent is still 311/4, Y=26.2416 over
26.1543 (.0873 m), followed by fall-land-soft-idle at 70.400 s. That
run died **from damage** at 72.672 s, not a fall. Another attempt on this
input died at 68.208 s, before the third stagger. Do not treat matching
input as matching combat outcome. This is not a successful courtyard run.

The unchanged reference entrances at direct ticks 322/394 and ordinary
4117/4289 still produced #6 capsule separations -.027145, +.011469,
+.009786 and -.001619 m. #7 at ordinary 4117 still shows +.13085 m
at the root and approximately +.178/.169 m on the sparse sole probes.
155 default and 7 selected installed tests passed.

### P117: the terminal script guard

Working tree 4e861bdb, desktop release SHA256
3f0e4fc5201a29d7af737d65c3806d687860d63eb9342924b2872636b3990831.
BCAS20097 ss-sham 140AC and 140DC both call player-in-state? with
4f875693 (Death), negate the result and branch around the remaining
operations if the player is dying. At 140DC that skips removing #7 and
#5, the white fade and the following script sequence. Native 675664
sends 27807427; 708EF0 compares the active action's class. The adapter
published the locomotion class before the death decision and never
reported Death, even while its death timer was running. Publish the
active action after the decision but before the SS tick. Do not infer
death from an unavailable player or a similarly named clip.

Installed regression installed_shambhala_collapse_does_not_advance_during_death
runs the actual 140DC lambda, both ways. Living: removes both actors,
white fade, suspend. Dying: returns without those effects. 156 default and
8 selected installed tests passed. These are controlled branch inputs;
a player dying several seconds before the check does not exercise the
guard if a reload occurs first. This does not change incoming damage,
establish the correct restart timing or prove ordinary passage.

### P118: dispatch order, distinguished from combat fidelity

Base 4e861bdb, local uncommitted runtime; desktop release SHA-256
f29db909ac119ce74739ee189abc0b6b9b5c32c3b8c2b1ab881c34621b2f76a8.
In P117 three identical intro runs (P116 W input) began the player's
death at 68.368, 69.760, 70.704 s. One specific source of nondeterminism
was assigning draws from a shared random stream by Rust HashMap order.

BCAS20097 NpcManager uses a registration array. 1D0820 → 1DE91C appends
a generation-checked entry once; 1B6C78 / 1CA9E4 → 1DDBE8 fills a vacancy
with the last entry. 1DEA90 advances past a replaced stale handle until
the next cleanup pass. 1DE438 resets the cursor. 1DEB5C → 1E0DB8 checks
the clock; 1DF050 advances the cursor before making a rotated copy.
1DDD08 rejects a stale handle. 1DF1C8 hands the list to the actor tick.

The npc_schedule section of tools/replay_nd_npc_ground_adjust.py executes
eight list cases and two stale-generation cases in isolated PPC code.
With entries 7,6,5 the first three dispatches are 6,5,7 then 5,7,6 then
7,6,5. Re-registering a live actor does not clone its slot. Removing 7
puts 5 in slot zero, not 6. The manager test covers the same ordering.
This adapter registers scripted births at spawn, otherwise at sync in
declaration order. It does not reproduce the entire PS3 process manager
or RNG. The wrapper can support more than the retail 32-entry limit.

Three independent runs per entrance, with ND_TRACE_NPC_DISPATCH=1,
ND_TRACE_COMBAT=1, ND_TRACE_ENCOUNTER=72:1290 or 3760:5512 and
ND_TRACE_STUMBLE=1, produced identical sequences **within each route**
in the four measured channels before the crash below. Direct: 903 dispatch
lines, 20 combat events, 42 HP/player/view samples, 20 stumble selections;
intro: 4,429 dispatch lines, 30 combat events, 34 samples, 20 selections.
The encounter sample excludes the trailing unordered actor map. The
complete log is not byte-identical: for example, ambient bird animation
commands at the same timestamp can be listed in different order.
P118 default tests 157; selected installed tests 8. Repeated input is not
proof of identical PS3 behavior or of a successful traversal.

### P119: restarting the same task with an already registered external clip

Local working tree on 4e861bdbeb9887d845c99a7552673b0af27c8a17; release
SHA-256 21a17d6a67b4e9f91296b5d86f05c2736c7e56367ea08e6e60b1ed7ea109bdad.
Use the P118 trace channels above and separate empty data dirs. Direct:
start sham-vista-building-collapse, empty key set, 1,290 frames. Intro:
start sham-vista-intro with shambhala-vista-to-collapse.json and append
W at frame 3876 and release at 4060; 5,512 frames. Both are headless
playbacks, no audio. This does not run the entire campaign.

In all six P118 runs, the first player death triggered a second task
begin. Beginning cleared the CPU pose rigs but retained the registered
external animation libraries. The next lookup hit the cache and skipped
add_external. Soldier #6 (a5c24266) requested e98b3173 from anim-sham-vista
(soldier-loses-balance-big-forward-01) again. The scripted death evaluator
then terminated the VM with "unknown live rig clip". Restart now retains
the immutable pose libraries with the other caches, but not the agents,
transforms, simulated bodies or death tracks. The installed test
installed_vista_soldier_checkpoint_reuses_script_pose_without_its_actor_state
checks the second evaluation against the first, without a second import.

Each route ran to its frame limit three times. In each run the pre-failure
prefix and clip data matched P118 (985 and 4,513 trace entries). After
restart the direct route replayed the clip at 16.800 s, the intro route at
73.216 and 84.144 s, following restarts at 71.744 and 82.672. Full P119
four-channel counts (dispatch, combat, encounter, stumble) within each
route now repeat at (1135,20,51,25) and (5280,53,73,40) respectively.
Default tests 157; selected installed tests 9.

This fixes a crash, not survival. The intro idle control still dies at
69.760 s. P119 still reports force-death-camera unbound and region/spawner
warnings. The platform gap is distinct too: at frame 322 on direct entry,
#7 root clearance was +0.022 m. At frame 4117 on the intro route #7 was
+0.131 m with shoe minima +0.178/+0.169 m, and #5 was +0.112 m with shoe
minima +0.193/+0.167 m. The extra W interval did not remove this gap.

### P125–126: common script updates, timed rail release and camera request lifetime

Audit target BCAS20097 01.00, `ss-sham.bin` and the original executable.
The earlier neutral-input deaths precede the slide trigger. They are **not**
proof of a broken slide or license to suppress combat. In particular, the three
omissions below are real camera/runtime defects, not proof of a survival fix:

* The original 7C88B0 calls 7DDF44 on the active state and then on common
  29BA234B (`--all--`), separate from event dispatch. Our ss scheduler had
  common event dispatch but not the update. `run_common_update` now runs
  for the same owner after its active update. Confirmed `+1399C` starts and
  refreshes the collapse camera while its condition holds. No new global
  immunity, damage or level-readiness override was added.
* The original 35C740 → 35B7A0 → 35C9C4 and 35BD40 → 362C14 → 362D10
  take a timed transition; disabling a rail is not necessarily an immediate
  cut. The 1.5 s request here corresponds to 450 ticks. Isolated executable
  samples at 0/90/225/360/450 give incoming weights
  0/0.196827/0.720532/0.975936/1. Keep sampling the outgoing rail during
  that transition, distinguish explicit zero from omitted duration.
* The 67-frame `camera-warzone-tower-collapse` clip has a loop flag and
  66 intervals at 30 Hz. `+1405C` clears the request condition rather than
  explicitly stopping the clip. Original 1423B0 → 366730 → 366A28 and
  36664C refresh a named loop without resetting phase. 3652A8 / 36491C
  sample it, 3657D0 weights the ramps, and 366C64 retires it after the
  deadline. 1422E0 → 364550 → 365028 gives an explicit fade its own
  deadline. P125's indefinite modulo sampler never expired this request.
  P126 carries the duration fields through ss into `CameraAnimation`.
  Isolated original logic with a fixture slot, stubbed lookup and the real
  loop bit: refresh at ticks 3000/3005/3010 retains start=3000 and gives
  deadlines 3030/3035/3040. Alive at 3040, gone at 3041. A separate
  150-tick fade requested at 3041 sets deadline 3191.

P125 dedicated release 4e861bdb + local edits,
SHA-256 `5262321de793a077f8213d98fe09b7286ae03e1a1bc724d3488daa4d7391f6f4`.
Compared with P124 using identical recorded input bytes, independent fresh
saves and the same task on each side:

| input window | common +1399C before → after | camera clip start / rail release | matched #7 / combat rows |
| --- | ---: | ---: | ---: |
| direct 325 ticks | 0 → 247 | 1.264 / 2.800 s | 244/244 and 17/17 |
| ordinary entrance 4110 ticks | 0 → 265 | 61.536 / 63.504 s | 226/226 and 24/24 |

The measured camera delta to P124 decayed from 5.971 to 0.010 m by 4.608 s
direct, 8.411 to 0.010 m by 65.280 s ordinary. Both windows still reported
65 HP on the last combat sample and a separate 1E38235A region warning.
No claim of exact camera fidelity, changed actor contact, survival or full
courtyard acceptance. P126 was tested separately in the debug runtime:
161 library and 15 selected installed-data tests passed, including
`installed_shambhala_common_update_refreshes_only_the_owners_active_requests`,
`installed_shambhala_timed_rail_honours_the_owners_fade` and
`installed_shambhala_camera_loop_expires_after_last_update`.
P126 is not part of the preceding P125 release or matched run.

### P127: interrupted AP target confirmed; ordinary clearance still fails

Static comparison first. In the same installed BCAS20097 `ss-sham.bin`,
+13A8C addresses #7's located `sol-building-collapse-d` at ap-pos-13,
interrupted 9.744 seconds into the 13.2 second clip by the first collapse
wave. #5 has the corresponding B action. Direct entry has no such #7
predecessor. 2DA900 / 7C1204 resolve 0.20 s pose and translation entry.
7C1118 and 2E7B88 clear pending commands, **not** the active list at +808.
2E2A5C advances the outgoing entry and 2E5010 / 2E40B4 retire it after
both incoming weights reach one. In 1AC150, 2D60F8 supplies the live
located target and 2D5F04 the incremental incoming target. E5A28 mixes
the targets, not their velocities. In a controlled PPU helper test, the
outgoing AP still contributed 0.92 at 0.016 and 0.04 at 0.192; it was
gone at 0.208. This is not a PS3 gameplay capture.

Stage::animate used to discard that input together with the old wait
token. The local adapter now retains only a fully weighted fixed AP for
a qualifying supported passenger transition (installed 0x1074 → 0x1070).
No resurrected wait token, script event, ground snap or damage change.
Library 162 and selected installed-data 16 passed; see
`passenger_entry_keeps_the_live_ap_target_but_not_its_script_token` and
`installed_shambhala_interrupted_ap_uses_the_advanced_target_not_a_frozen_root`.

Local HEAD 4e861bdb + P126 and P127, isolated release SHA-256
`1599489f9f7f15d1049353237e9c0553e2ad928f031b8012a865033d8de1e0f6`.
Same two inputs, lengths and fresh data directories as P125. The outcome
is **negative for the suspension symptom**. These are before-step root
heights above the sensor ray in the registered frame, not shoe minima.

| Input / time | P125 | P127 |
| --- | ---: | ---: |
| direct 5.152 s (322) | +2.23 cm | +2.23 cm |
| ordinary 62.176 s (first entry) | +8.78 cm | +8.78 cm |
| ordinary 62.992 s | +22.30 cm | +25.45 cm |
| ordinary 63.728 s (idle) | +12.95 cm | +16.08 cm |
| ordinary 65.728 s | +13.10 cm | +16.20 cm |

All 244 direct #7 rows match. The ordinary transition changed the pose
path: 226 rows each, no probe miss in either, but the final signed root gap
increased by 3.10 cm. All 17 direct and 24 ordinary combat/stumble records
match the prior build, final observed HP 65 in each, region 1E38235A still
unresolved. Do not infer foot contact, a successful slide or a death fix
from these windows, and do not turn the measured error into a Y offset.

## P128 — Release phase and contact gate (Dec 13 JST)

Source first: the primary script controller's virtuals 230C58, 230DE0
run at natural completion (7C35F0). When alive and not blocked by
23437C, 1A0EA4/1A0EF0 read the requested posture and demeanor. 1ED170
selects one of six idle entries. 230D58..230DB0 -> 2E7C38 enqueues
phase zero, both transitions equal to the outgoing request's blend-out.
The compatibility adapter had simply resumed a ticking previous idle.
Isolated calls with the installed states verified all six requests and
two negative controls (dead, blocking skill). The adapter now restarts
the bound eligible passenger idle once per presented rig and request.
This is not a rule to reset unrelated idles or override an active skill.

Separate finding: 1B89B0 installs the leg controller. 257390 projects
both ankles and casts through 44F80 / 45458 / 44720. The external contact
path alone is not this terrain solver. With flags 1070 -> 38200 and no
override, 258200 -> 257618 -> 256BA4 checks the smaller of the two
weights against .9998999834. Controlled 16 ms steps in the original PPU
gate give (mode, weight) = (0, 0) at .992, then (2, .032), (2, .064)
after full entry. This does not establish SPU output or explain a root
gap during fade-in. No height adjustment was added.

Dirty main 4e861bdbeb9887d845c99a7552673b0af27c8a17, isolated release
SHA-256 bb4a2f2c871eb50e7290fabbe99c79228d97f5051f84926b459dccda7952d810.
Runtime lib suite: 163 passed; installed subset: 17 passed. p128-space
artifacts under the same validation directory: audit.md, release-hook.py,
ik-probe.py, window.sh, compare.py, metrics.py. Same inputs and lengths,
new isolated profiles. Soldier #7's four model parts each reset once at
2.288 s direct and 62.992 / 65.264 s ordinary; old 1.008, 1.56, 2.272 s
phases now enter at .016 s. Against P127 the 244 + 226 sampled roots,
17 + 24 combat records and 10 + 15 camera records matched. Direct tick
322: +2.23 cm. Ordinary 65.728 s: +16.20 cm before step, still fading in.
Last sampled tick 65.744 s, last observed HP 65. No evidence of full
shoe contact, survival through the slide or arrival at the courtyard.

## P129–132 — separate #7's root, rendered soles and the retail leg job (Dec 13 JST)

Scope: ordinary vista approach and matched direct checkpoint, no additional
engine edits after the heading candidate. The observed departure below is
**local**. There is no synchronized retail gameplay trace for this actor.

### P129 heading candidate (not a standalone fix)

On dirty main `4e861bdbeb9887d845c99a7552673b0af27c8a17`, isolated
release SHA-256 `0b7eabe87863ec9c175891c3c238b9511c4cf6a3833f3d668ce088a4c6a9aeaa`.
The original 1AEC80 -> 1AC150 -> 2D5F04 applies a translation-only align
step in the live actor frame *before* projecting the heading horizontally.
The old support-relative base froze that orientation. p129-heading/audit.md,
motion.py and motion.log retain the isolated PPU fixtures and boundaries.
The 164 library and 17 installed subset tests pass. This is not acceptance:
same registered pre-step height metric as above, P128 -> P129, centimetres:

| Route and time | P128 | P129 |
| --- | ---: | ---: |
| Direct 5.152 s (322) | +2.23 | +5.36 |
| Ordinary 62.176 s | +8.78 | +8.78 |
| Ordinary 62.992 s | +25.45 | +28.11 |
| Ordinary 63.728 s | +16.08 | +19.40 |
| Ordinary 65.728 s | +16.20 | +17.81 |

p129-heading/window.sh, metrics.py, direct.metrics and ordinary.metrics:
all 244 direct and 226 ordinary root queries hit. These are not boots.
The isolated ordinary run ends at 65.744 s, not at the courtyard. The
candidate made the later root metric worse. No height offset or engine
change was made on the strength of the probes below.

### P131 first local clearance

crysirror-wgpu/src/pbr.rs filters by ankle/foot/toe. For this rig that
misses heel and ball. Rebuilt the actual armor body palette and skinning
from the recorded layers and installed inverse binds; all 128 old points
(16 per sample) matched to 0.040 mm. The extended ankle/heel/ball set
covers 88 left, 89 right. Its minimum also agrees with the lowest point
of the unfiltered body over the same triangles. Signed vertical gaps
to the displayed platform, post-step, centimetres. Negative = penetration.

| Ordinary s | Actor root | Left boot | Right boot | Activation |
| ---: | ---: | ---: | ---: | --- |
| 62.160 | 8.78 | -5.92 | -1.22 | outgoing located action |
| 62.240 | 13.61 | -0.87 | 8.37 | 32% incoming |
| 62.256 | 13.73 | 0.81 | 11.00 | 40% incoming |
| 62.384 | 13.34 | 8.29 | 28.49 | incoming only |
| 63.216 | 24.44 | 20.08 | 26.71 | before outgoing layer dropped |
| 63.232 | 23.99 | 21.82 | 25.97 | after layer dropped |
| 63.728 | 19.42 | 18.01 | 20.59 | full idle |
| 65.728 | 17.78 | 18.43 | 17.06 | later idle at 96% |

The first local double clearance during this handoff is between ticks
3891 and 3892: lower boot rises 1.68 cm vs root 0.12 cm. The later
four-layer budget cannot explain its onset. See p131/contact.sh, samples.py,
feet.rs, fit.py, fit.log and handoff.csv. With recorded previous actor,
moving frame, AP/align samples, weights, measured hit and unobstructed
navigation supplied as inputs, retail PPU 1AEC80 up to 1AF2EC produced
positions within 0.027 mm at 62.240, 62.256 and 62.384 s (p131/check.py,
check.log). This isolates the root calculation, not the complete frame.

### P132 two original-function discriminators

* Timing: ss-sham.bin 13DEC waits **five 30 Hz frames** relative to the
  collapse cue. At 13E5C the #7 call (A1035FD1) reaches script-user-funcs
  474 / 5FFABEB7: spawned, not killed and outside 5367DF21 are prerequisites.
  PPU 7D6914 -> 7D94F8 and 7DCC2C -> 7D9E88 gave .166666672 s: pending
  at 49/300, released at 50/300. The first 16 ms step from 62.000 s
  satisfying this is 62.176 s. Given the recorded actor pose and the two
  supplied cast results, 677B30 selects F3AB026B. This checks neither
  actual console membership nor the console collision results. See
  p132/timer.py, timer.log, choose.py and choose.log.
* Pose: 1E5608 startup leaves +144/+147 clear. The real type-1 job
  (2D0F10 -> 935A78, DA6800 slot 3, ELF CB3400, plugin 32B4 -> 6010)
  uses 608-byte packets. For 1074 -> 1070 with no override, PPU 258200
  sets mode 0 and zero weight across all 15 samples from 62.160 to
  62.384 s. Four supplied 124-joint poses, including both sides of the
  first clearance, return via 6090 with no joint mutation. 65.728 s is
  a second fade-in under the .9998999834 activation threshold. Leg IK
  therefore does not explain the *first* departure for those inputs.
* There is a separate later conditional gap. Rig setup 257F10 -> 25810C
  gives the pelvis, thigh, knee, ankle, heel, ball chains 2/3/5/7/9/11
  and 2/4/6/8/10/12. After the first idle reaches full weight at 63.488 s,
  the PPU enables mode 2. 5DE8 checks that both results are present;
  3528 also tests the valid-contact bit (447F0 / 43C1C / 258200).
  Replayed 16 consecutive jobs with retained solver state and the
  **conditional** input of a valid deck point and normal under each ankle.
  The registered carrier is joint 5 of the platform's own 209-frame
  building-collapse track, not the 179-frame alias in anim-sham-vista.
  Its matrix entries agree to 0.000011 at seven probes. At 63.728 s,
  with weight .512, skeleton root Y changes by -7.97 cm. Rebuilding FK
  and skinning from output local rotations/translation gives +10.17 and
  +13.21 cm, down from +18.01 and +20.59, still **not contact**. This is
  not an actor position write. FK through both ankles cross-checks to
  0.01 mm; the final ankle rotation stores do not propagate to all child
  matrices here, so the sole estimate refers specifically to rebuilt FK.
  See p132/init132.py, ppu132.py, dispatch.py, solve.py, car.rs, seq.py,
  chain.py, chain.log and verify.log. Harness uses host FP estimates;
  not claimed bit-exact SPU hardware or actual asynchronous sensor history.
* To identify the earliest **retail divergence**, need matched live data
  for A1035FD1 from just before 13DEC through handoff and when stationary:
  actual region and cast results, controller/animation stack, registered
  transform and contact owner, joint array entering 6010, job fields at
  +208..+607 and resulting roots/feet. The supplied local pose is **not**
  a capture of the retail pre-IK blend. No conclusion on whether the
  original character lifts both feet briefly, or on current survival.

## P133–135 — independent progression checks, not a #7 closure (Dec 13 JST)

The existing RPCS3 configurations point at BCAS20097 and contain firmware,
installation data and compilation caches. The checked profile and isolated
profile contained no title save, live state, savestate or frame capture at
the required point. Neither was running. No profile was altered or started.
This leaves the paired retail observation at P132 unavailable. The original
leg solve is an independently demonstrated missing path for eligible poses;
those eligibility checks reject the handoff frames under the supplied inputs.
It cannot be used to explain those first frames, or as a constant Y offset.

### Static checks and conditional original-function results

* The reported `sham-courtyard-trans-1` warning is real, but is **not**
  evidence of a missing progression gate. The single-area field 36CCA78A
  goes through 15AAB0 (E872B627 data, audio type C7D6E83B); 2FCAC0
  and 2FDF64 resolve 413FD2F4, `env-sham-exterior / rev-outside`.
  `sham-sound-const-ingame10.pak` +6560 points at the +75B0 descriptor
  C013A7CD, ID 1E38235A. See P133 region.c / route.c and 117278,
  110444. This identifies an audio path, not all possible handlers.
  No synthetic activation, suppressed warning or control release.
* Profile selection (572E0) is not HP loss. The Normal tuple 2.5/5/8
  had been read at index 1 and applied unconditionally. On the single-event
  Soldier path (1C59D0; count at +16 <= 1), use the skill's +8 integer
  selected by the original archetype +80, 1CF7A8 / 1E33E8 and
  25ED90 / 25EC44. First truncate the modified input. 1B2AB0 then calls
  5780C / 5708C with DDA settings 0D211E1F +40 and truncates the result.
  At the default 5, #2/#4 give 7, #5/#7 give 5 and #8 gives 0, not
  an absent entry. P133 all.py/log: original PPU with an injected current
  DDA, receiver modifier 1 and controlled relation. Installed regression
  `installed_vista_profile_curve_matches_original_integer_events` compares
  four profiles × eleven inputs × seven difficulty/modifier combinations.
  57598's live player statistics and other event types remain unverified.
* 57C400 → 52C3F4 → 3F6A0 supplies the player's +348 health component
  (D62DE8). The Stage used the default 1 for both getters, and previously
  deferred setter visibility. 677140 → A2720 writes integer points and
  update time immediately. 670A68 → A2468 returns whole points;
  146670 → A265C for the active character returns the nonnegative points
  divided by the maximum. P134 hp.py/log invokes all three using original
  code and controlled player/clock lookups. Ten samples include 110 and
  signed -3 (1.1 and 0.0 respectively, not capped stored points).
  `player_health_natives_share_live_points_and_report_distinct_units`
  also checks an actual hit and same-lambda reads. Global SS +CF0 reads
  player HP; sham +1072C, +10ABC and +10D1C set 100 later. This does not
  demonstrate a missing HP condition at the collapse-to-courtyard gate.
* Initial spawn is distinct from recovery on the first Attack. 576530 puts
  C4189FB4 at spawn argument +12 → +8; 57C400 copies it to actor +6968.
  57C450/57CA48 initialize the rate to zero. Attack 0539335E at 5B4538
  resolves the same symbol at 5B6C14: `*player-health-settings*` in
  `player-settings.bin` at +810, not `player-health-settings.bin`. Record
  max/delay/rate are 100, 6 s, 20/s. Ordinary single-player modifiers
  460F1C / 460EE4 via 460378 are 1. A21F8 and A2430 set rate and delay,
  with a 300 Hz integer conversion at 5B6C88. A297C reads A2468 before
  subtracting and dating the next event. A2468 projects from the last stored
  points and truncates the gain, rather than integrating each elapsed frame.
  The previous 4 s / 30/s path advanced even the entire frame crossing the
  threshold. P135 regen.py/log executes the original event slice 5B6C14
  through 5B6CA8 and component functions, using an isolated clock, actual
  record and mode queries fixed to ordinary single-player. A 65 HP base
  gives 65 through tick 1814, 66 at 1815, 85 at 2100 and 100 at 2325.
  A new 5-point event at 1814 leaves 60. The installed test checks all 19
  clock samples in both units. This is not a measurement of the PC or PS3
  hit schedule, a claim about all Attack state flags, or a death/reload fix.

### Matched input checks

Main working tree base 4e861bdb. Builds were isolated from the user's
`target/release/crysirror`. P133 54786ded184febf2a2164882c081f12c893dc72daeeb3eaf54fa2e5fa7ae1f51
versus P129 using the same inputs and private data dirs: four early events at
4.54, 4.77, 29.68 and 31.47 s went from 5 to 7. All passenger/encounter
trace rows in the late windows matched byte for byte, through 4110 intro
frames and 325 direct frames. The intro tick 4104 reading remains 65.
P134 debug library tests: 166 + 27 installed. P135: 167 + 28 installed.

P135 isolated release
830278b023d1abf8f632cb2c65c819ef1929deb5d4d8674029171f89a7c3b227,
compared to P133 with the same input files, frame counts (16 ms ticks),
private profiles and no audio; see p135/compare.sh, before-* and after-*.
Ordinary and motion (continued forward) play from sham-vista-intro ran
4,430 and 4,400 frames. Each had exactly 21 differing sampled HP values:
at frame 768, 100 → 76; 840, 100 → 79; by 912 both have 100. Past 3648
all sampled HP agreed. Both end with 10 at 4344 and 0 at 4368, damage
at 69.74 s, not falling or script-kill. Neutral direct collapse (880 frames)
shows 10 HP at 864; no death within this short run. No difference in
passenger (807 / 777 / 1132), boundary (670 / 640 / 808), combat (27 /
27 / 18) lines, or in any of 403 encounter samples after excluding HP.
All still warn on 1E38235A. These checks exercise ordinary recovery,
not a successful courtyard exit, a #7 pose fix, or evidence that taking
damage while standing still is itself a bug.

P135 release library 4c5bbfdcde9b886ed04d0041361db3f4cab7c2ebb112b1131e8a716180a8f2ec
also passed 167 ordinary and 28 installed vista/Shambhala regressions.
Inputs and binary hashes are listed under p135/id-release and each run's
inputs.sha256, with release-mac.log and build-release.log for build identity.
