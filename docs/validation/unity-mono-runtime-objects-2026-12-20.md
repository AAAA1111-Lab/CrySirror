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
scene-root GameObject in all three profiles and a parented clone in 2023.2
and 6000.0. The 6000.7 public parented wrapper stops at its original
`GameObject.IsDestroying` native call. The native-boundary test checks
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
