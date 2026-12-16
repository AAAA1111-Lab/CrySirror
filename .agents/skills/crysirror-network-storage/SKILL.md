---
name: crysirror-network-storage
description: Change NFS or SMB game detection, resource reads, or caching.
---

# Network game sources

See [network storage](../../../docs/NETWORK_STORAGE.md) for scoped readers,
protocol identity, bounded caches and failure semantics.

- Keep the actual provider through detection, archives and runtime reads.
  Do not silently fall back to local paths or copy the whole installation.
- Keep NFS/SMB game assets read-only and saves in the local scoped overlay.
  Do not persist credentials or leak them into errors.
- Preserve client/session ownership through cancellation and retries. A
  transport retry cannot widen authority or reuse stale cached data blindly.
- Record the protocol and tested operation; a mounted path is not playback.
