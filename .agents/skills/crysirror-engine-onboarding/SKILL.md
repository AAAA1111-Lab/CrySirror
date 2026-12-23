---
name: crysirror-engine-onboarding
description: Connect an engine to the player using CrySirror’s adopt or integrated contract.
---

# Engine integration

Start at the [engine page](../../../docs/wiki/README.md). Follow
[the onboarding contract](../../../docs/ENGINE_ONBOARDING.md) and
[ADR 0102](../../../docs/adr/0102-engine-adoption-and-runtime-integration.md).

- Preserve the selected mode. **Adopt** keeps the VM/ABI in the adapter
  and places reusable capabilities in shared services. **Integrated**
  keeps the maintained runtime behind an explicit host/storage/output
  seam; it does not own the host window, event loop or devices.
- Keep the implementation in workspace crates with pinned provenance.
- Record failures and untested branches next to the engine.
