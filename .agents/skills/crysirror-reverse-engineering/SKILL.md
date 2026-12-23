---
name: crysirror-reverse-engineering
description: Trace native engine behavior, ABI, opcodes or formats from the original program.
---

# Original-engine analysis

Tool: [setup](references/tool-setup.md). Engine notes go on the
[engine page](../../../docs/wiki/README.md); native mappings sit beside the
source, with the [native references](../../../docs/native-api/README.md).

- Use the matching original build and read the real call/branch; treat the
  decompiler, old notes, our code and third-party ports as fallible.
- Keep profile, receiver, opcode/subselector, operand widths and PC units
  explicit. Separate original behavior, original no-op, inference and
  unknown; unknown or unsupported behavior fails visibly.
- Keep game data and analysis artifacts private and originals read-only.
  Do not send private paths, keys, dumps or game data to search services.
- For shared API changes, use the
  [compatibility review](../../../docs/api/README.md#compatibility-assessment).
