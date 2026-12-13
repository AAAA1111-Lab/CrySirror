# BGI upstream integration

Mode: `integrated`.

| Item | Recorded value |
| --- | --- |
| Repository | [https://github.com/xmoezzz/ethornell-rs](https://github.com/xmoezzz/ethornell-rs) |
| Complete-runtime base | `011a4495ec29a5bc140636baa724cf6ba7de5205` |
| Source record | [SOURCE.json](SOURCE.json) |

Previous synchronized revision: `904a7296b5e9756473e174cf204feb5393f238e2`.

The update propagates the version-specific `getchar` layout through BP loading,
execution and snapshots. It validates configured BP API sets, applies native
decibel attenuation, and extends desktop glyph fallback. Directory probes
check the requested save path and undo temporary directories. CrySirror's
capability backend mirrors this behavior inside the private overlay. The
standalone upstream CLI remains outside the player.

## Changes retained in CrySirror

- Select system glyph fallback after loading the session primary face on macOS, Linux and Windows, independently of the standalone window feature.

- CrySirror-owned session worker, immutable completed frames and session-owned 48 kHz stereo PCM. The host output queue uses the upstream independent scene/movie schedule.
- Keep host-selected bootstrap, font, input/dialog handling and installed-resource view. Launch detection uses the retained BP image bounds and language-tag policy.
- Primary-root native writes use the existing private user overlay; this subsumes the upstream BGI.gdb alias while keeping the resource directory read-only. Upstream test cases that require its narrower writable-name whitelist are not imported.
- Upstream mobile audio route recovery remains behind the optional non-host backend; integrated sessions retain CrySirror-owned devices and PCM.
- Keep existing GPU namespace, file-policy/platform seams and MPEG codec boundary; no standalone upstream launcher or audio device is enabled.

When updating, compare the new upstream revision with the source record and
retain the host changes above. Update this record and SOURCE.json together.
Later selected imports, rendering/output paths and platform boundaries are in
[the integration reference](../../docs/INTEGRATED_ENGINES.md). Compilation and
observed behavior belong in the linked validation notes, separately from the
imported source revision.

Latest synchronization: [2026-12-12 validation](../../docs/validation/bgi-siglus-sync-2026-12-12.md).
