---
name: crysirror-engine-semantics
description: Change a native ABI, opcode, syscall, or compatibility contract.
---

# Native ABI and semantics

Use the [native references](../../../docs/native-api/README.md) and the
engine's page in the [wiki](../../../docs/wiki/README.md).

## Dispatch and verification

- Keep profile, receiver, opcode/subselector, operand widths and PC units
  explicit. Distinguish implementation, original no-op, unknown, unsupported,
  and tested behavior. A decoder, dispatch arm or alias is not a parity claim.
- Trace values, waits, completion and save effects before mapping to shared
  capabilities. Preserve unknown or unsupported behavior visibly.
- Put native mappings next to source and update the inventory from its real
  dispatch. For shared API changes, use the
  [compatibility review](../../../docs/api/README.md#compatibility-assessment).
