---
name: crysirror-memory-management
description: Review allocation budgets, async resource ownership, or GPU lifetimes.
---

# Memory on the console targets

Hardware memory (public specifications):

| Target | Memory |
| --- | --- |
| PS Vita | 512 MiB main RAM + 128 MiB CDRAM (video memory) |
| Switch | 4 GiB LPDDR4, shared by CPU and GPU; applications get about 3.2 GiB. Homebrew started in applet mode gets much less; start it by title takeover for the application budget |

CrySirror's configured budgets:

| Budget | Value |
| --- | --- |
| Vita newlib heap | 300 MiB, reserved at startup (`platform/psv/PLATFORM.md`) |
| Renderer textures per presented frame | 256 MiB (consoles keep the default) |
| Resident CPU pixel lease catalog | 512 MiB |
| Cached file reads | 256 MiB |

Details: [memory contract](../../../docs/MEMORY_MANAGEMENT.md),
[PS Vita](../../../platform/psv/PLATFORM.md), [Switch](../../../platform/switch/PLATFORM.md).
