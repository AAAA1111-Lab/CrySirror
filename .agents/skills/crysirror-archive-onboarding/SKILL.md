---
name: crysirror-archive-onboarding
description: Add or change a shared archive reader, format profile, or resource transform.
---

# Archive integration

Use the shared [resource contract](../../../docs/RESOURCES.md) and
[DecodeContext](../../../crates/crysirror-resource/src/context.rs). Keep
native format/profile detection separate from reader implementation.

- An archive reader uses scoped random access. Keep offsets, sizes,
  decompression and name resolution bounded; do not require a host path,
  window or whole-file copy.
- Select transforms only from the documented profile and the client's key
  scope. Missing or unknown material must fail visibly; never copy keys
  or game bytes into fixtures.
- Validate the shared registration, malformed input and known-member
  bytes independently of the game drawing a frame.
