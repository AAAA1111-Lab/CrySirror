---
name: crysirror-network-storage
description: Change NFS or SMB game detection, resource reads, or caching.
---

# Network game sources

See [network storage](../../../docs/NETWORK_STORAGE.md).

- Keep the actual provider; never fall back silently to local paths or copy
  the installation.
- Game assets stay read-only; saves go to the local overlay.
- Never persist credentials or put them in errors.
