# crysirror-il2cpp

CrySirror's adopted IL2CPP frontend is written in Rust. It reads the game's
global metadata and original Windows i386 PE32 or AMD64 PE32+ image. The default feature set
only reads metadata. The `runtime` feature enables registration lookup, method
translation and execution through the workspace CLR.

`LoadedModule::load(metadata, image)` owns both files for the life of a
session. It identifies the v27 or v31 metadata layout, checks the PE and
recovers the native type registration. Calling a static method by assembly
and name or assembly and MethodDef token looks up its signature and code
pointer. The first invocation translates its supported reachable paths to CIL.
Subsequent invocations reuse the compiled method and the module's mutable
state. Two loaded modules have independent CLR domains and field caches.

The scalar frontend translates register arithmetic, cdecl or Windows x64
argument passing, selected stack loads and stores, forward comparisons,
image-byte guards and direct calls across the image's registered managed
assemblies. The target must identify a unique method. The x86 decoder tracks
ESP, EBP, locals and callee-saved
registers. The AMD64 decoder accounts for home space and register saves.
The CLR owns each translated method and its image bytes across calls.
Reads of an undefined value, overlapping instruction boundaries and writes
to read-only sections fail during translation.

On v27 AMD64, the runtime also recognizes the generated static-delegate
publication sequence. It resolves TypeInfo, MethodDef and closed MethodRef
usages using the loaded registration. Ordinary translated calls to the verified
metadata helper publish their slot through a domain-local CLR action on the
executed branch. The generated Burst path validates the generic delegate types
and stores strong references to the original method targets in the domain.
The portable runtime selects Burst's managed fallback using the original
disable-compilation option. Generated direct-call initializers run each class
constructor against its registered target and assign its deferred pointer
field according to that option. Calling arbitrary published delegate targets,
general instance method dispatch, virtual calls, exception handling and Unity
native methods have separate execution requirements.

In the Unity 2020.3 AMD64 profile, class loads resolve to domain-local
metadata identities. The translator follows validated class initialization
guards and checks scalar static field offsets, types and widths against the
registration. A static constructor runs once on first guarded access. A
recursive call within the same constructor can see the current state and
a failed constructor retains its failure. Separate players have separate
managed fields and class initialization state.

The same profile supports allocation of ordinary, verified reference-class
layouts. Objects have domain-owned identities, zero-initialized instance
fields and GC roots. Their references can be stored in compatible instance
and static fields. A checked `Array.Empty<T>` call returns one shared empty
vector per closed reference element type per domain. The allocation table
retains published instances until domain teardown and enforces per-domain
count and memory limits.

For the Unity 2020.3 HDRP startup path the domain keeps the active render
pipeline object, subsystem class map and registered XR displays. The Unity
adapter supplies the pipeline selected by the player's serialized settings.
The v27 AMD64 frontend checks the generated initializer and its call targets
before applying the original display settings. The desktop host currently
starts with an empty XR display registry.

Original-installation tests cover Unity 2020.3 v27 and Unity 6 v31.
[Validation and commands](../../docs/validation/unity-player-bootstrap.md)
