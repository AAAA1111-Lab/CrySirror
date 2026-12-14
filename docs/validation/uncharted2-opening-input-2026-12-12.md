# Uncharted 2: first visit, opening tutorial, input and presentation

Scope: the first New Game from the original BCAS20097 disc, not the
return-to-wreck chapter or a direct checkpoint. The five initial Enter presses
select the ordinary menu; all action thereafter uses normal gameplay input.
1300-series entity IDs below are from this particular fresh save, not constants
used in the implementation. No controller hardware is asserted.

## Why the first prompt was absent

* The retail `train-wreck-climb-fg-ingame10.pak` Hint
  `hint-move-player-1` requests `HINT_MOVE_PLAYER` in `*hud-hint*` for
  5 seconds, repeating every 10. The unrelated `hint-climb-1` uses that
  same channel but has `off-leave-region=1` and a different region. It must
  not erase the move prompt. Native A4A50 → D45C4 records the originating
  object pair (Hint +0x30/+0x38, owner pair at manager +0x20/+0x24).
  A512C → D2718 guards removal by matching owner. The port previously removed
  the entire channel; it now guards by the originating hint. Changing the
  message within one slot invalidates the presentation content, even with
  no intervening blank frame.
* The original English text table says `Use |LA| to move Drake` and
  `Press |X| to jump`. The native formatter at 0x73dd3c consumes inline
  tokens, default left stick glyph 15 and cross glyph 5. Font-face
  switch 0x020ce8 maps face 2 to `symbol3.fnt`. Unlike the packed menu
  font, that original description uses all color channels and two textures:
  color 294a1d96 and coverage d77fd2a0 in `misc1/debugrenderingf.pak`.
  The player now draws the original atlas/metrics in the tutorial string
  rather than printing pipes or replacing the glyph with a platform emoji.
* D0448 positions the regular text independently of the optional action
  picture at 8a26d0. The latter is gated by CFB64 / F30177D8; A5C80 tests
  two optional targets and the `dpad-activate` flag read at A556C.
  All four opening tutorial Hint records leave the targets unset and set
  that bit to zero. A persistent extra triangle is therefore incorrect.
  The regular tutorial placement uses D0448's x=250 and y=height−150.
  Swapped controls and the exact PS3 text luminance/scale are not calibrated.

Evidence: `target/uncharted2-validation/ultra-1210/opening-manual-1212/`.
The pinned early build had no prompt; the intermediate ownership-only build
showed literal markup + an extra triangle. At frame 5700 of the final
formatting build the native stick graphic is visible **inline** in the move
prompt and there is no standalone triangle. Two control-identical Metal runs
use a new save, first chapter, and no movement; the full frame and matched
crops are `uncharted2-opening-hud-5700.jpg`. These comparison panels are the
port before and after, not an original-console capture. The corresponding
retail walkthrough is not a synchronized capture of this exact prompt.

## What happens when you press W or A

After original control hand-off, 94 identical simulation ticks of A moved
the player from rail #7 to #5 horizontally (about 0.54 m) in the baseline.
W started `ledge-climb-up-2` and raised the root about 0.92 m. This is not
proof W was valid. The first-grip capture has the specific native data:

* actual grip: `trn-wrk-rail-1`, body 1298 edge 7 (flags 0xa005, no CAN_STAND);
  links 5 and 9. All 12 features in this handrail lack CAN_STAND.
* the old permissive check accepted the **rail itself** as a floor just
  0.136 m above the probe; the synthetic 0.45 m forward probe also had upright
  clearance. The nearest flagged features are ~1 m away on a **different**
  body, `train-wreck-car-b-1`, not reachable through the rail's links.
* 0x587d08 → 0x6c5f50 projects the original feature handle in one of two
  directions with 0x59aa48, tests candidate bit 1 and the candidate entry
  clearance via 0x6c5cd0. The alternate 0x6c56b0 likewise requires a projected
  valid bit-1 feature. 0x5072e4 resolves adjacency from native +0x38/+0x3a
  and preserves the same feature owner. Merely testing a nearby height did
  not implement even that necessary condition. The new negative guard rejects
  a pull-up when there is no linked standable feature; it is NOT a port of the
  entire native projection/clearance algorithm. Climbing to a different
  handhold, shimmying, jumping and scripted actor actions are separate.

## Flicker: currently bounded, not closed

With empty keyboard input on the hanging train, contiguous captures 7998–8002
have visible moving snow. Independently matched textured patches on two roof
panels, the car center and the left mountain ridge had (0,0) median displacement
in every consecutive pair (14–25 matches/region). This only rules out an
obvious persistent shrink of those objects in that stationary interval. The
camera selects its authored exterior animation at 94.6 s; that does not explain
a **local** pulse. No source has yet been identified for the exact area of the
user's reported flash; no assumption about TAA, lens zoom or weather was
applied.

The negative guard passed the real regular-input A/B at the end of the same
94 W ticks: old `ledge-climb-up-2`, Y=−21.4343; new `ledge-grab`,
Y=−22.3594, still on edge #7. A instead reaches edge #5: before/after
identical root [12.718768, −22.342609, −0.025298], same animation/edge
parameter, zero reported script errors. `after-hold-{w,a}/` contains the
fresh-save results; `uncharted2-chapter1-first-rail-w.jpg` shows the same
time and crop. 120 regular runtime tests, all 3 font checks (including
installed data), and the installed opening-camera/control receiver test passed.
The independent normal macOS window initialized 1280×720 Metal, but exited
without its planned terminal image; these verified A/B results are from
ordinary keyboard input supplied by a track in the public **offscreen** player.

## Upward camera: separate the nearest cliff snow from a false patch on the car

The reference is **normal New Game**, not the similarly named return chapter.
In the first grip the authored view already looks up about 59°. At this
point holding the regular up or down camera key wakes the same authored
camera transition; their identical displayed lens does not constitute an
up-versus-down A/B. During actual movement the nearest snowy shape can be
different from the snowy material on the car.

**Dynamic cull replay.** With the ordinary first-chapter track, one real
GPU presentation per simulation tick after warm-up, take 8968..9041
inclusive. Tag actual opaque draw IDs and eye-space depth in the same
pixel, table-join to the uploaded descriptor, and compare the near
shape against a completely separate projection of its original 603
triangles (pak22, train-wreck-b mesh 1 primitive 2, native material
trnwrk-cliffwall-snow). Exclude MSAA mixtures from ownership estimates.
The surface stays in the draw list every time. Its on-screen pixel
count falls 13,483 → 1,773 (8998) → 207 (9008) → 2 (9014) → 0.
At 9018 every triangle is outside the camera frustum. Independently
clipping the source triangles against the lens, and applying the
surface's single-sided winding, predicts this transition (area
correlation 0.99988). Repeating the projection with 0.01 m instead
of 0.10 m near clipping changes zero on-screen silhouette pixels in
all 74 frames. This does not prove that all user-reported popping is
normal. The separate corrugated-metal/snow surface actually on car B,
mesh 0 primitive 81, stays submitted and visible (27–65 interior
pixels at this angle, lower 5th-percentile depth 8.31–8.54 m).
Sparse screenshots/culled-ranges alone would not distinguish these cases.

**Actual roof defect.** Frame 6350 shows a polygonal pale patch near the
front roof rim. Disabling only falling snow does not remove it.
GPU pick in its interior (e.g., 580,185 and 585,189 at 1280×720)
lands on car B primitive 3, while the adjacent roof at 610,185 is
primitive 148, trnwrk-ceiling-blend-ingame. Original actor27/car B
PM flags are 0x4800 on fragments 0..5 (end exclusive) of
general/shadowblocker-double/shadowblocker, material pass state
0x7880. The importer recognised the shadow-subset bit 0x0800 on
two *other* shadowblocker templates but not on this double-sided one.
Retain these triangles and sidedness for shadow casting, and the
normal/collision/native snow receivers; do not render the proxy as a
visible colour surface. Both installed shadow-subset tests pass,
including an unflagged control in the boxcar. No broad culling
override, flattened snow or near-plane change is used. Captures and
reproducible numerical evidence: target/uncharted2-validation/ultra-1210/
opening-manual-1212/upward-near-snow/.

The actual fixed 6350 capture reproduces the before eye, target and
unjittered projection matrix exactly. All 527 interior proxy-patch pixels
in the comparison crop change by at least 8/255. The two interior picks now
resolve to legitimate roof primitive 148, as does the unchanged adjacent
control. Original precipitation is on in **both** captures, and no cleanup
filter is used. See `uncharted2-car-roof-shadow-proxy.jpg`. Original
recorded footage at 84.45 s corroborates the shot and wagon, but is a
different camera and carries the chapter-title overlay; do not use that
clip as a pixel-aligned acceptance comparison.

## Physically pressing the camera key must not change a task

A desktop Page Down key produces both the held bit and a pressed edge on
the first tick. The UC2 keyboard maps the held bit to right-stick X, but
the adapter used the pressed edge to reload the next task even in ordinary
play. Historical camera tracks set only the held bit; therefore passing
their chapter tests did not cover this physical key conflict. The same
issue affects normal play from a menu or an explicit start task.

Production A/B, M4 Max, same BCAS20097 disc, fresh private saves, start
`sham-vista-intro`. Both input sequences press/hold Page Down at tick 180
and let go at 200; only the physical-key case supplies the pressed edge.
Unfixed, at 181 the latter resets VM frame 126 to 0 and enters
`sham-vista-building-collapse`. By tick 289 Drake is 83.40 m from the
control endpoint. The old held-only record stays in the original task.

Page Up/Down may still navigate the dedicated level viewer; task stepping
in gameplay is an expressly enabled developer operation
(`ND_DEBUG_TASK_STEP=1`). Ordinary play never consumes a camera edge as
a developer skip. The evidence directory is
`target/uncharted2-validation/ultra-1210/opening-manual-1212/shambhala-key-collision/`.
This is **not** evidence that any particular user pressed Page Down, or
that correcting it restores companion AI, destruction, or the full HUD.

The rebuilt release with the *same* physical input stayed in
`sham-vista-intro` through 289, with exactly the hold-control position
and camera vector. Enabling the debug environment explicitly reproduced
the old skip and its exact position. Ordinary adapter suite: 121 passed.

## Clip C: injured Drake's wrist pose versus the fixed climbing pipe

The 11.8 s A/C contact sheet is a video edit: the 6.4 s cut skips
2,584 game ticks. This does **not** explain a separate real contact fault
inside C. At ordinary first-chapter New Game tick 13866 the physics
controller holds pipe `0xf850ab99`, 3.225 m along its 8.051 m length,
fall=0. The visual draw is `wrk-bottom-shimmy-rail-1`, owning mesh
1313080341 / instance 1302. The two presented wrists in P33 are
35.97/33.12 cm from the local curve axis. In a registered diagnostic
render, 8,008 unambiguous depth pixels of this visible mesh give
31.77/29.52 cm minimum distances to its visible surface. The local
curve at these wrist heights passes within 2.64/1.75 cm of that surface.
At tick 13932 the same controller still holds the pipe; both wrists
remain 38.03/36.59 cm from its axis. Neither frame is a fall or gameplay
release. Distances refer to the wrist joint, not the fingertip.

The original StiffVine controller (factory 0x528568, constructor 0x682cc0,
vtable 0xd7f328) does not keep the idle clip's reference indefinitely.
The qualifying branch at 0x685cb8 calls 0x2edba0 on the *active* animation
tree to obtain the composite `align * apReference` for that frame. The
source values in the actual injured actor are (X,Z)=(0.02127,0.43349) m
for `hurt-wall-pipe-idle`, but (−0.03122,0.08867) m for the climb entry
and climbing clips. The original optional per-limb IK is explicitly
disabled for this particular rail by its property 0x614defc0.

The previous adapter reused the fixed idle reference even when presenting
the injured actor's climb clips. It now preserves the original contact
plane samples for the relevant clips and uses the presented time/weights on
the fixed pipe. It does not pin both wrists, change the mesh or rewrite
along-pipe progress. The installed-disc original-skeleton test
`installed_injured_pipe_uses_presented_contact_plane` checks both clips
and a partially weighted blend without a reference in its other layer.
A moving hand need not have the same distance as the gripping hand. This
increment covers the transverse contact plane, not the full native pipe
controller, other climb transitions, or an identified near-snow flicker.

The fixed release replay at tick 13866 retained both the same camera eye
and byte-identical rendered rail entity (including mesh, transform and
animation). The controller was still at the exact same distance along the
same spline. Relative to the axis the measured wrists moved from 35.97/33.12
to 11.66/8.33 cm. The corresponding minimum distances to the same 8,008
visible rail surface samples were 31.77/29.52 → 10.87/6.84 cm. The torso
moved 34.88 cm from its erroneous static-reference position. Source
fixture and 123 ordinary tests passed; see `p34-measured-replay-13866.json`
and `uc2-climb-contact-tick13866.jpg` in
`opening-manual-1212/upward-near-snow/car-under-motion`. No edited camera
cut, pose override or manual wrist IK was introduced.

At tick 13932 the same normal-input run still climbs the same visible rail
at 3.596028 m; the actual car/rail entity is again byte-identical. Both
runs present the injured climbing clip. Left/right wrist-to-axis distances
change 38.03/36.59 → 22.40/7.22 cm. The hands alternate in this clip; the
moving hand is not pinned to the rail. The camera eye shifts 5.45 mm.
See `p34-measured-replay-13932.json`; no steel-surface measurement or
per-finger acceptance is inferred for this second frame.

The continuous C comparison now uses all 84 four-tick samples from 13600
through 13932 (5.376 s, original 16 ms tick, no A→C splice). The same
wrist-plane fix was also exercised in one private fresh-save New Game
through tick 84200 with normal input, not a direct chapter selector.
It enters the exterior window with the rail/seat/window clips, is caught
on the last jump, plays both flashbacks, crosses the snowy wreck and tanker,
and enters the original dagger region at 1091.312 s. After the retail
movie, at 1271.360 s it selects museum-start in museum-sewer-start,
starting at XZ (−111.863,69.216). Ordinary movement at the end takes
Drake to (−115.204,71.678), 4.15 m horizontally, with no missing script
natives. The normal frame-84192 capture is in the isolated p34-route
directory. This regression does not establish that every input or pose
on the cliff, underwater rendering, or the entire second chapter matches
the PS3.

### Moving uphill carriage view: tracked geometry negative control, not acceptance

The owner-excluded frame-6350 proxy fix above is not the reported moving
snow issue. Recheck one separate candidate from below during the first-chapter
climb, ticks 13744–13789, using its pinned release. Capture actual colour and
tagged primitive/positive view-space depth **separately**: the visual output
of the tagged diagnostic is not normally shaded game footage. Assert that the
camera eye, target, projection and train car B matrix match for every paired
instant. Reproject interior source pixels on the actual moving car through
its local space into the new camera; reject 3×3 mixed-ID edges.

Across 23 adjacent pairs (one or two ticks apart), 128118–130020 interior
points on the car within 5 m projected inside the next image. Per pair 9711–10123
had all original RGB channels >65/255. None of those bright points switched to
a *known different, farther* opaque owner (>12 cm behind expected depth).
This does not test final transparency, particles or untagged sky as a replacement,
all viewpoints, or every game tick. Only 122690–128874 points per pair were
certified same primitive and within 2.5 cm of expected depth; do not count
the remainder as missing draws. Candidate window did not reproduce a large
near-car white surface disappearing. Keep the user's report open. Data:
`upward-near-snow/close-car-13700/registered-color` (unaltered colour),
`packed` (diagnostics), `reproject-car.py` and `point-continuity.json`.
