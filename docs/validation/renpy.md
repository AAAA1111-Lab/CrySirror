# Ren'Py 6.99.12.4 bring-up

2026-11-26 JST, macOS on Apple M4 Max with the Metal renderer.

The Python and Ren'Py release suites passed 37 tests. Runtime cases cover
the decision and visible output of a shared
screen button, dialogue rendered by the authored screen, a timed dissolve,
ATL position and transparency during a dialogue wait, and a fresh engine
reading explicitly saved persistent data. A nested screen action transfers
control to the parent label and restores context-local values. The rollback
fixture restores a mutable object in place, including references shared with a `NoRollback`
object, while data reachable solely through the excluded object survives.
A Python 2 regression covers the unparenthesized tuple iterable used in
the original spline module and checks that Python 3 rejects that syntax.

The separately run installed-data test mounted DDLC's four original RPA
files and decoded 35 game and 44 common compiled scripts. DDLC executed
past the console, graphics-test, IAP, NVL and spline initialization code.
Startup then hit the `import tarfile` at `renpy/common/00updater.rpy:27`.
The installed library supplies `lib/pythonlib2.7/tarfile.pyo`. The workspace
interpreter currently runs Python source and its own code objects. It has
no CPython 2.7 bytecode loader. This run did not reach the DDLC title or a
playable scene. The [adapter README](../../crates/crysirror-renpy/README.md)
records the implemented behavior and remaining runtime families.

The desktop release linked successfully. The normal `play --headless`
entry point used a separate data directory for each run. With its
12-frame input track, the source fixture displayed `game/room.png` and
`Right choice` at line 14. The shared audio mixer rendered 8,448 frames
with one active channel, a peak of 0.1831 and zero underruns. The desktop
player also reproduced the installed DDLC `tarfile` error. Neither run
opened a window or audio device.

```sh
cargo test --offline --locked --release -p crysirror-python -p crysirror-renpy
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
CRYSIRROR_RENPY_DDLC="$HOME/Downloads/game-renpy-DDLC" \
  cargo test --offline --locked --release -p crysirror-renpy \
  --test execution ddlc_native_script_index -- --ignored --nocapture
CRYSIRROR_RENPY_DDLC="$HOME/Downloads/game-renpy-DDLC" \
  CRYSIRROR_RENPY_CHECK_INIT=1 \
  cargo test --offline --locked --release -p crysirror-renpy \
  --test execution ddlc_native_script_index -- --ignored --nocapture
```

## Native runtime, release matrix (2026-11-28 JST)

macOS on Apple M4 Max, release build, `crysirror play --headless` with a
fresh data directory per run and a 300-frame budget, no input track.

Fixtures are the MIT-licensed `the_question` and `tutorial` games with
`renpy/common`, `renpy/__init__.py` and `vc_version.py` exported from each
reference tag (`git archive`). For 6.18.3.761, 6.99.12.4.2187, 7.0.0.196,
7.3.5.606, 7.4.11.2266, 7.5.3.22090809, 7.6.3.23091805, 7.8.7.25031702,
8.0.3.22090809, 8.1.3.23091805, 8.2.3.24061702, 8.3.7.25031702,
8.4.1.25072401, 8.5.3.26051504 and 8.6.1.26111705, both games ran the release's bootstrap,
init phase and start label and yielded `WaitForInput` at their first
interaction with no Ren'Py exception in the native log. The only log
lines besides timings were upstream's own messages that Steam is not
available. The 6.18, 7.4, 8.3 and 8.6 runs were repeated after the last
runtime change with the same result. Captures of the 6.18, 7.4 and 8.6 main
menus show the release's menu layout. The 8.6 menu text is drawn from the
WOFF2 fonts that release ships.

This records boot-to-first-interaction only. It does not establish
dialogue, menus, saves, transitions or rendering fidelity for these
releases; the 8.3.7 dialogue/menu playthrough of 2026-11-28 in the adapter
history is the deepest interaction evidence. No third-party game was run.

The module surface was compared with every reference release by the
ignored `api_surface_matches_reference_releases` test (all importable
upstream modules and their top-level names): missing names per release
went from 330–712 to 200–468 during this work.

## Releases 6.7 – 6.17 and input playthroughs (2026-11-29 JST)

Same host and build flags. Fixtures for 6.7.1b, 6.9.3c (`the_question`
only; the tutorial starts in 6.10), 6.10.2d, 6.11.2b, 6.12.2.1531,
6.13.12.1728, 6.14.1.366, 6.15.7.374, 6.16.5.525 and 6.17.7.521 were laid
out as each release shipped (`common/` beside `renpy/` through 6.14).

All 50 runs (both games, 6.7 through 8.6) used one 1,650-frame input
track: clicks at the Start positions of the 800x600 and 1280x720 main
menus, then 25 clicks at (400, 250) to advance. Every run ended
`WaitForInput` with no Ren'Py exception. Final captures show:

- `the_question` 6.7.1b at its first in-game choice menu;
- `tutorial` 6.10.2d at "What would you like to see?" with the tutorial
  list clipped by its viewport;
- `tutorial` 8.3.7 in the screen-position lesson, with the code panel shown;
- `the_question` 8.6.1 in dialogue.

The pre-6.17 main menus (6.7, 6.9, 6.11) match their release layouts. This
is still a fixed click track: choices were taken where the clicks landed,
and saves, loads and rollback were not exercised.

## Releases 4pr1 – 6.6 (2026-11-29 JST)

Same host and build flags. The demo game of each renpy.org release archive
(4pr1, 4.0, 4.1, 4.2, 4.3.1, 4.4.2, 4.5, 4.6.2, 4.7.2, 4.8.10, 5.0.1, 5.1.6,
5.2.1, 5.3.3, 5.4.5, 5.5.4, 5.6.7, 6.0.0, 6.1.1, 6.2.0, 6.3.3, 6.4.0, 6.5.0,
6.6.3) and `the_question` for 5.6.7 – 6.6.3, laid out as shipped, kept in
the git-ignored reference directory.

- Boot: all 24 demos reach their main menu (4pr1, which has none, reaches its
  first line). Captures match the release layouts (4.3.1 shows its blue
  button frames).
- Mouse track per release: a click on Start Game at the position of that
  release's menu, then 150 clicks at (400, 500 / 530). Every run ended
  `WaitForInput` with no Ren'Py exception and was in game: dialogue, the
  demos' choice menus, or the demo's own game menu.
- Keyboard menu selection (Down × k, Enter) was checked on the 4.5 menu and
  the 6.0 main and topic menus. 5.0.1 and 6.0.0 were sampled every 1,200
  frames over 7,200 and moved through several demo topics; 6.0.0 later
  stopped at the "Do you think you'd ever use menus" choice under that track
  (not investigated further).
- Regression: the 48 `the_question` / `tutorial` runs for 6.7 – 8.6 on the
  earlier mouse track still end `WaitForInput` without exceptions.

Not exercised: saves, loads and rollback on these releases; complete
playthroughs of each demo; audio output (the old audio layer was only
driven through the music statements the demos run).


## Screen language 1 (2026-11-29 JST)

`tests/sl1.rs` parses every screen of the 6.11.2b, 6.12.2, 6.13.12, 6.14.1,
6.15.7, 6.16.5 and 6.17.7 tags (common, tutorial, the_question, launcher;
5, 20, 24, 44, 47, 50 and 53 screens) through screen language 1 and compiles
each generated module; a second test checks `screen 1` selection for 6.18,
7.5, 7.6, 8.0 and 8.1. The 6.11 – 6.17 fixtures of both games, now running
SL1 screens from source, play the click-through track past the main menu
into dialogue. Compiled screens come from the official 6.13.12 and 6.17.7
SDK archives (local only): the 6.13.12 tutorial and common `.rpyc`/`.rpymc`
files with every source removed, and the 6.17.7 `renpy/common` compiled
files under the 6.17.7 tutorial, both play the same track; the pickled
main menu and quick menu render. All 55 the_question/tutorial fixtures for
6.7 – 8.6 pass the track with the same build. No compiled 8.0 screen
language 1 script was available, so the Python 3.9 node conversion is
untested.
