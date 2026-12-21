# Selected siglus_rs changes in CrySirror

CrySirror does not load the standalone siglus_rs launcher or refer to its main
branch as a runtime dependency. AVG32, RealLive and the default integrated
Siglus adapter keep their independent in-tree VM, storage, UI and media
bindings. The optional Siglus reference adapter is not the default target.
Keep existing source-baseline metadata unchanged: this is a selective port,
not a claim that an entire upstream revision is mirrored.

| Adapter | Upstream reference | Scope |
| --- | --- | --- |
| AVG32 | [779b469](https://github.com/xmoezzz/siglus_rs/commit/779b46954146c88871cedb5c8b52675d0cefd56f) | CrySirror-specific 1613 scenario, input, audio, movies, menu, saves and bitmap-bank changes. See the [native verification and exclusions](avg32-1613.md). |
| RealLive / RealLiveMax | [0288930](https://github.com/xmoezzz/siglus_rs/commit/0288930ae6ea4d07ada55b272fbda0e0e0bea4e8) | String positions, bounded text copying and indexed search using the native RealLive VM and NLS helpers. Does not include upstream launcher, settings dialog, media or save changes. |
| Siglus | [f512952](https://github.com/xmoezzz/siglus_rs/commit/f512952) | Streaming MPEG EOF and duration rules ported to the default integrated adapter. Other movie formats, bundled movies, controller remapping, host notifications and stage behavior are unchanged. |

The AVG32 Win32 volume-serial and directory-fallback behavior is not
claimed: the CrySirror client storage interface does not expose that
capability. The focused RealLive and Siglus tests use authored input, not
installed game or full platform compatibility evidence.

## Release checks

- AVG32: 66 tests passed, including the read-only Kanon 1613 project. The
  registered CrySirror adapter reached SEEN050 at +0x525 after 1,800 frames;
  a fresh VM restored its save and advanced to +0x526. The native opcode
  inventory was regenerated and verified.
- RealLive: all three focused tests passed through the native script VM,
  including multibyte character positions, inclusive read-only search bounds,
  and exact copy limits without splitting a character.
- Default Siglus: all eight focused MPEG tests passed. The new cases cover a
  short audio stream with pending video, video completion with either track
  longer, and EOF before the first image versus an unfinished decode.
