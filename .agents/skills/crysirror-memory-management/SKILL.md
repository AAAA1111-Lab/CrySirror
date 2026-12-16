---
name: crysirror-memory-management
description: Review allocation budgets, async resource ownership, or GPU lifetimes.
---

# Resource lifetimes

See [memory budgets](../../../docs/MEMORY_MANAGEMENT.md) and the actual target:
[PS Vita](../../../platform/psv/PLATFORM.md) or [Switch](../../../platform/switch/PLATFORM.md).

- Account for physical backing, staging copies and old/new overlap, not just
  object counts. Unified memory is not two independent budgets.
- Track owner, publication and last consumer across async work and in-flight
  GPU frames. Cancellation cannot publish into a successor session.
- Evict only safely reclaimable allocations. Keep live handles valid and
  report allocation failure without claiming partial resource success.
- Name the platform, measurement and tested budget; an emulator or desktop
  result is not a console acceptance result.
