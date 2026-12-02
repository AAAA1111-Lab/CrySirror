# ExHibit v1 title load paths and Flash entry, 2026-12-01

## Implementation

- ExHibit v1 (Famisupi) `cmdExHIBIT` native calls 2/3/24/25, from the
  original `ExHIBIT.exe` (`RetouchSystem::load` 0x57810, `UxAdvSystem::restart`
  0x3e890, `execLoad` 0x3dfd0, the liteExec LoadException handler at 0x72f91,
  `createSaveTitleCallback` 0x547a0, `system_dialog` 0x5d6d0), in
  `crates/crysirror-exhibit/src/v1_load.rs`. Deviations are listed in the
  crate's SATD-exhibit-rld row of this date.
- Fixes found while running: a restored session binds its message frame even
  when the persisted sreg 14 already names it; v1/v3 `userDialog` selections
  ignore the caller's layer input counters.
- `flash` adapter (`crates/crysirror-bgi-integrated/src/flash.rs`) and `.swf`
  detection (`crates/crysirror-launch/src/detect/flash.rs`).

## Compilation

- `cargo test --release -p crysirror-exhibit`: 206 passed, 7 ignored.
- `cargo test --release -p crysirror-launch`: 24 passed, 1 failed
  (`circus_recognition_selects_only_the_available_native_profile`, whose last
  case now gets the newer Circus "no native interpreter yet" message; not
  affected by this change), 2 ignored. The new `.swf` detection test passes.
- `crysirror-bgi-integrated`'s test target does not compile (existing test
  modules reference `winit` and `crysirror_codec_mpeg`); the Flash unit tests
  therefore did not run. `cargo build --release -p crysirror-desktop` passes.
- Famisupi parser census: 119 → 86 rejected records.

## Behavior (macOS, headless `crysirror play`, Apple M4 Max)

Famisupi title (`title.rld`), each button run from a fresh copy of one data
directory:

| Button | Result |
| --- | --- |
| New game | Opening and prologue play; autosaves `user/a0`, `user/a1` written. |
| Continue (call 3 + 24) | Newest autosave restored: CG, music, frame, toolbar, resumed in the saved block. |
| Load (call 2 + 24) | Native screen with ID/SAVE/TIME/COMMENT rows, page switching, auto page, memo buttons on used rows only; slot 000 restores the prologue. |
| Questionnaire (call 25) | Dialog 4 shown; NO and YES both close it. Headless has no presenter, so OpenUrl is refused (treated as a failed ShellExecute); no browser was opened. |
| Extras | Disabled by the title's block 9000 until the clear flag is set (native gating). |
| Exit | VM halts. |

Flash, with Ruffle test movies (`ruffle` `f64085ef` `tests/tests/swfs`):

| Movie | Result |
| --- | --- |
| `visual/simple_shapes/heavy_tesselation` | Canvas 871×528; mean absolute difference 1.39/255 against Ruffle's low-quality reference, 1.7 % of pixels over 16. |
| `avm1/button_goto` with the reference pointer sequence | Traces `rollOver, dragOut, dragOver, rollOut`, equal to the reference output. |
| `audio/stream_incomplete_loop` | 182,784 PCM frames at 48 kHz submitted over 240 frames, peak 0.80. |

Not run: windowed playback, real audio output devices, a commercial SWF,
Windows/Linux, consoles (the Flash adapter is not built there).
