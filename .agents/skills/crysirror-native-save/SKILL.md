---
name: crysirror-native-save
description: Change original save formats, game-slot I/O, or staged restore.
---

# Original save and restore

See [save formats](../../../docs/SAVE_FORMAT.md) and
[staged restore](../../../docs/adr/0099-staged-original-save-restore.md).

- State the native profile, save version and tested read/write direction.
  Framework snapshots are not original save compatibility.
- Keep original slots read-only during verification and write to an isolated,
  scoped local overlay. Never use a user's live save as a test target.
- Stage fallible resource work before replacing live state; commit through
  the owner and discard failed or stale candidates. Parsing a slot does not
  mean it loaded. Match the existing adopt/integrated boundary rather than
  replacing the native save policy.
