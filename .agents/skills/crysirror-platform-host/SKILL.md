---
name: crysirror-platform-host
description: Change a platform host, native bridge, package, or release build.
---

# Platform host changes

Use [native packaging](../../../docs/NATIVE_PACKAGING.md),
[desktop integration](../../../docs/DESKTOP_API.md), and the actual target:
[PS Vita](../../../platform/psv/PLATFORM.md) or [Switch](../../../platform/switch/PLATFORM.md).

- Preserve session/view ownership across detach, suspend and replacement.
  A late callback cannot tear down a successor view or publish stale output.
- Follow the selected native graphics/audio/input boundary. Keep user data,
  package identity and signing material separate from distributable artifacts.
- GitHub CI stays compilation/package-only. Local compilation, signing,
  installation and hardware behavior are separate claims.
- Use the scoped release/validation path, not another platform's binary.
