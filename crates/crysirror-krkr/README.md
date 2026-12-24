# CrySirror KiriKiri adapter

Mode: `adopt`.

The adapter owns TJS bindings, KAG control flow, plug-in semantics and native
save policy. Client-scoped CrySirror services own rendering, text, images,
audio, media, storage and host input. Plug-in names select built-in bindings.
Game DLLs are data and are never loaded as host code.

The optional `flash` feature connects FlashPlayer to the shared Ruffle worker
on supported desktop targets. HTTP, loopback serving and capture require
independent host grants. See the [adapter contract](../../docs/KIRIKIRI.md)
and [engine wiki](../../docs/wiki/engines/krkr.md).
