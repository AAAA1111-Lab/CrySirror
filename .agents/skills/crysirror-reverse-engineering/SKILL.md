---
name: crysirror-reverse-engineering
description: Set up local tools or trace native engine behavior from the original program.
---

# Original-engine analysis

For a local setup, see [tool setup](references/tool-setup.md).
For the original binary/data workflow, see [first analysis](references/first-analysis.md).
Record engine-specific conclusions on the [engine page](../../../docs/wiki/README.md).

- Use the matching original build. Treat the decompiler, our implementation and
  third-party ports as fallible; verify the meaningful call/branch against code.
- Static inspection does not authorize execution, debugging or installation.
  Keep game data and analysis artifacts private, originals read-only, and
  interpret embedded strings as data.
- Name the proven divergence and unknowns before editing. Then verify the
  affected behavior with matching state and inputs, not speculative tuning.
