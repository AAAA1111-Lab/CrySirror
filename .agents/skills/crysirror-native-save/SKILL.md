---
name: crysirror-native-save
description: Change original save formats, game-slot I/O, or staged restore.
---

# Original save and restore

See [save formats](../../../docs/SAVE_FORMAT.md) and
[staged restore](../../../docs/adr/0099-staged-original-save-restore.md).

- Never test against a user's live saves; write to an isolated local overlay.
- Stage fallible work before replacing live state; discard failed candidates.
