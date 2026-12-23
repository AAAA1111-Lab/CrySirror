---
name: crysirror-archive-onboarding
description: Add or change a shared archive reader, format profile, or resource transform.
---

# Archive integration

See the [resource contract](../../../docs/RESOURCES.md) and
[DecodeContext](../../../crates/crysirror-resource/src/context.rs).

- Readers use bounded scoped random access; no host path, window or
  whole-file copy.
- Keys and transforms come only from the documented profile and the client's
  key scope; missing or unknown material fails visibly.
- Never copy keys or game bytes into fixtures.
