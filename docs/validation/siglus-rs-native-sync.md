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

## AVG32 host differences retained

The 779b469 animation, INI and scenario-menu changes match the upstream
implementation after local module-path imports; flags and scene parsing are
identical. Scenario bytecode differs at the host boundary: CrySirror obtains
resource bytes and image buffers from its own VFS and bitmap surfaces.
The disc/configuration exceptions above are intentional. The upstream
launcher IME request is represented here by a CrySirror desktop capability,
separate from the per-client text session that owns committed characters.
The two desktop launchers are not copied between repositories.

## Follow-up VM behavior

- RealLive/Max (0288930): native selection decoding recognizes ordinary and
  cancelable forms, accepts mixed labels and produces -1 for Escape/right
  click only for cancelable choices. Max H/I/J flag banks use bounded
  transient storage and retain the native savepoint restriction. Nine
  focused tests passed, including the real retained UI bridge and existing
  child-object selection cases. The child-object support from 265ea55
  was already present; it was checked, not ported again.
- Integrated Siglus (f512952/6e015cb): ported the native G00BUF collection,
  MASK/SCREEN/STAGE values and event starts, effect aliases, wheel/flick
  input, and owner-aware EXCALL COPY_FROM. Nine targeted release tests
  passed. Other upstream host, platform and integration changes are not
  represented by these receipts.

The follow-up 03c74a6 port keeps the exact button group reference across
original-format saves, resolves relative indices in their owning stage,
and projects speaker-window visibility and frame sizing independently.
Fifteen targeted release tests passed. This does not replace the main
message-window animation or change the backlog schema.

The RealLive owner/return/key-wait follow-up ports script automatic timing
and retained-input behavior rather than copying the upstream presentation
loop. Thirteen focused release tests passed. System-menu CALL_PUSH/CALL_POP
is not reported as synchronized: it would also need to snapshot and restore
the host-owned presentation, not just clone the VM state.

The final media/window follow-up covers WMV and OMV empty EOF, MPEG/WMV
completion against both tracks, video clock fallback after audio EOF, and
closed message window state across save/load. Forty-four focused macOS
release checks passed. Browser-target behavior was checked at the shared
logic boundary, not with a browser build or a game.

The 0288930 RealLiveMax voice follow-up uses the native shared audio worker to
shorten eligible authored mono PCM while retaining its sample rate and
pitch. Short and stereo inputs are not shortened. Manual, auto and replay
modes select the cue's settings when the cue starts, and script waits
observe the actual mixer completion. Nine focused release checks passed,
including the existing Siglus audio transform regression. Hardware audio
was not tested.

The remaining differences include RealLive system-menu scene snapshots and
some historical wait/settings persistence, and Siglus controller remapping,
platform screens/thumbnail behavior and achievements. They are not claimed
as synchronized. Standalone README, launcher and packaging are deliberately
not copied into CrySirror.
