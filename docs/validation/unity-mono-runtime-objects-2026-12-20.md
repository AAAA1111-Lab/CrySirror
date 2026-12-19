# Recent Mono GameObject construction and lifecycle

Dot's Linux Mono object bindings use the mounted build's original
CoreModule and method shape to select 2023.2.22f1, 6000.0.85f2 and
6000.7.0f1. Handles resolve only through the owning player. The bindings
reuse the live scene hierarchy and its existing callback dispatch.

Forty-eight focused Release cases passed across the three profiles. They
exercise object construction and lookup, adding managed scripts and
required components, deferred destruction, immediate destruction during
Update, live tag reads and edits, single and collection tag searches, and
layer reads and writes. The checks cover activation order, callbacks,
invalid and stale handles, guest string lifetime, and live 3D-physics layer
filtering. The immediate route is verified for Update on scene objects and
attached components. The AddComponent route exercises managed scripts.

Ten additional original CIL cases confirmed that replacing a Transform
with a RectTransform retires the previously allocated wrapper handle across
2023.1, 2023.2 and the eight audited Unity 6 releases. Owned output lists
validate the reference element type and publish the prepared results as a
single list edit.

## Scene object cloning

Two focused Release cases passed on each original profile. The mounted
player test calls the original public `Object.Instantiate` wrappers for a
scene-root GameObject and a parented clone in all three profiles. The
native-boundary test checks
world and parent membership, wrapper and temporary handle ownership, and
validation before mutation. The admitted paths cover the source fixture's
empty GameObject with its Transform. Other object types, scripted templates,
and Instantiate overloads are outside this result.

## Component name lookup and messages

Four additional focused Release cases passed on each original profile.
The tests use the stock GameObject and Component string overloads and
check native class names, managed script names, case rules and local
component identity. Public SendMessage, SendMessageUpwards and
BroadcastMessage exercise their different walks through the live hierarchy.
The cases also cover disabled receivers, original argument selection,
callback phase diagnostics and invalid or retired handles.

## Unity 6.7 explicit teardown and parented clones

The original 6000.7 wrapper calls `GameObject.IsDestroying` before cloning
under a parent. The verified binding reads world-owned teardown state.
Explicit GameObject teardown deactivates the hierarchy, then marks each
object as its destruction callbacks run. This preserves the original
difference between cloning into a parent already being destroyed and
cloning into a child whose destruction has yet to begin.

Two focused cases passed against the original Linux Mono player modules.
The public fixture exercised immediate, zero-delay and delayed
GameObject destruction, plus destruction of a single component. The
ABI case checked the native leaf, live name and handle ownership, and
the original parent rule. Eighteen additional Release cases passed on
the three supported profiles for immediate and deferred destruction and
cloning. Scene unload and shutdown retain their own lifecycle paths.
