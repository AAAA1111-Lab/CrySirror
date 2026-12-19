// SPDX-License-Identifier: MPL-2.0
//! Offline campaign movies. The loading presentation, demo playback, title
//! menu and the actual game-pause page have different owners.
use super::{HostServices, InputFrame, MenuAction, NaughtyDogVm, Result, Session, json, menu_rows};
use crate::{
    menu::Page,
    pad::{self, Pad},
};

pub(super) const PAGE: &str = "PAGE_PAUSE_MOVIE";
// UC1 actual movie pause constructor 6474C8–6477CC; the type-4 spacer
// between Subtitles and Skip is measured but is not an input row.
pub(super) const UC1_HEADING: u32 = 0x5cc2_f09f;
pub(super) const UC1_ROWS: [u32; 3] = [0x48b6_673b, 0x6459_f585, 0xc910_2b75];

#[derive(Clone, Copy)]
pub(super) enum PausePage {
    Catalog(usize),
    Uc1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Resume,
    Subtitles,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Ignore,
    Pause,
    Skip,
}

/// 436E28 → 437C44, 4383E8. This is the *task* word, not the mapped
/// picture flags. For the normal installed disc (23670, 23C9C..23DD8:
/// no developer path override) profile +7580 is set. The separate DB33C
/// raw Triangle abort requires that byte clear; raw Cross abort requires
/// demo mode (978C4). Neither is a generic "any button skips" path.
fn control(options: u32, pad: Pad) -> Control {
    if !pad.hit(pad::START | pad::TRIANGLE) || options & 1 != 0 {
        Control::Ignore
    } else if options & 2 != 0 {
        Control::Skip
    } else {
        Control::Pause
    }
}

/// BCUS98103 B19DC clears boot flag +0x2e1 for stock retail.
/// FC204..FC230 checks that flag is still clear,
/// the rising cooked 0x10 bit (Triangle: cdce8..cdfc0), and runtime
/// bit 0 before the FA528 decoder-abort path. The task-to-decoder
/// mapping preserves bit 0. START is handled by the native UI route.
fn uc1_story_abort(options: u32, pad: Pad) -> bool {
    options & 1 == 0 && pad.hit(pad::TRIANGLE)
}

/// Native cooked 0x1000 is START (cdce8–cdfc0). 643CFC and
/// 644620–644640 consult the task's original movie record +8 flags:
/// bit 0 inhibits opening; bit 1 invokes the direct abort instead.
/// The retail override byte +0x2E1 is zero (B19DC), so Triangle
/// remains the non-modal decoder command, not another Pause binding.
fn uc1_control(options: u32, pad: Pad) -> Control {
    if !pad.hit(pad::START) || options & 1 != 0 {
        Control::Ignore
    } else if options & 2 != 0 {
        Control::Skip
    } else {
        Control::Pause
    }
}

pub(super) struct Pause {
    pub page: PausePage,
    pub selected: usize,
    pub(super) since: u64,
    audio_paused: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Wait,
    Redraw,
    SetCaptions(bool),
    Exit(Choice),
}

impl Pause {
    fn uc1_input(&mut self, pad: Pad) -> Action {
        // Only the three actual controls accept focus. Leave any
        // generic Cancel/Start shortcuts to their original handler.
        if pad.hit(pad::UP | pad::DOWN) {
            let step = if pad.hit(pad::UP) { 2 } else { 1 };
            self.selected = (self.selected + step) % UC1_ROWS.len();
            return Action::Redraw;
        }
        match self.selected {
            0 if pad.hit(pad::CROSS) => Action::Exit(Choice::Resume), // 64A30C→64AAA8
            1 if pad.hit(pad::LEFT | pad::RIGHT) => Action::SetCaptions(!pad.hit(pad::LEFT)),
            2 if pad.hit(pad::CROSS) => Action::Exit(Choice::Skip), // 64AA9C→FA7E8
            _ => Action::Wait,
        }
    }

    fn input(&mut self, page: &Page, pad: Pad) -> Action {
        let mut rows = menu_rows(page, None);
        let count = menu_rows(page, None).count();
        if pad.hit(pad::CIRCLE | pad::START) {
            return Action::Exit(Choice::Resume);
        }
        if pad.hit(pad::UP | pad::DOWN) && count != 0 {
            self.selected = if pad.hit(pad::UP) {
                (self.selected + count - 1) % count
            } else {
                (self.selected + 1) % count
            };
            return Action::Redraw;
        }
        let Some(MenuAction::Movie(choice)) = rows.nth(self.selected).map(|row| row.action) else {
            return Action::Wait;
        };
        match choice {
            // Type 3, 404F00 → 4035C0/40460C/404498. Provider 1 binds
            // 0..1 through 430AC8 → 41A738/41A748, not a command button.
            Choice::Subtitles if pad.hit(pad::LEFT | pad::RIGHT) => {
                Action::SetCaptions(pad.hit(pad::RIGHT))
            }
            Choice::Resume | Choice::Skip if pad.hit(pad::CROSS) => Action::Exit(choice),
            _ => Action::Wait,
        }
    }
}

impl NaughtyDogVm {
    /// Stop the owner video clock and its audio channel together. Retain the
    /// host timestamp for the modal interval; never infer a decoded frame.
    pub(super) fn movie_menu(
        &self,
        host: &mut dyn HostServices,
        session: &mut Session,
        input: &InputFrame,
    ) -> Result<bool> {
        let Some(options) = session.story_movie_options else {
            return Ok(false);
        };
        let sources = host.input_sources(self.client).ok();
        let pad = Pad::read_sources(
            &session.stage.pad,
            input,
            sources.as_ref().map(|s| &s.sources),
        );
        let uc1 = session.game.as_ref().is_some_and(|g| g.rt.dc.uc1);
        if uc1 && session.movie_pause.is_none() {
            if uc1_story_abort(options, pad) && let Some(id) = session.movie_orders.current() {
                session.movie_orders.request_skip(id);
                if !session.pending.is_empty() { session.stage.pad = pad; }
                return Ok(false);
            }
            if !session.pending.is_empty() {
                // Consume early input once; don't synthesize another edge
                // just because transport/asset preparation later finishes.
                session.stage.pad = pad;
                return Ok(false);
            }
        }
        // Skip-only clips have no menu to open. Keep their original START
        // binding without turning a request to pause (Escape) into an abort.
        let ui_pad = if session.movie_pause.is_none() && (uc1 || options & 2 != 0) {
            pad
        } else {
            pad.menu_input(input, sources.as_ref().map(|s| &s.sources), session.movie_pause.is_some())
        };
        let now = host.now_ms();
        let mut world = Vec::new();
        let action = if let Some(pause) = &mut session.movie_pause {
            if !pause.audio_paused {
                pause.audio_paused = session.soundtrack.pause_movie(host, self.client, true)?;
            }
            match pause.page {
                PausePage::Catalog(page) => pause.input(&session.menu_pages[page], ui_pad),
                PausePage::Uc1 => pause.uc1_input(ui_pad),
            }
        } else {
            let control = if uc1 { uc1_control(options, ui_pad) } else { control(options, ui_pad) };
            match control {
                Control::Ignore => return Ok(false),
                Control::Skip => {
                    if let Some(id) = session.movie_orders.current() {
                        session.movie_orders.request_skip(id);
                    }
                    return Ok(false);
                }
                Control::Pause => {}
            }
            if session.ui.is_some() {
                return Ok(false);
            }
            let page = if uc1 {
                // With an active retail movie, 643DE4..643E2C chooses
                // UI+616+4*24, precisely the movie page at +0x2C8.
                // Never open a blank modal on an unready host picture.
                if !session.movie_orders.can_pause() {
                    return Ok(false);
                }
                PausePage::Uc1
            } else {
                let Some(page) = session.menu_pages.iter().position(|p| p.name == PAGE) else {
                    return Ok(false);
                };
                PausePage::Catalog(page)
            };
            session.movie_pause = Some(Pause {
                page,
                selected: 0,
                since: now,
                audio_paused: session.soundtrack.pause_movie(host, self.client, true)?,
            });
            world.push(json!({"op":"pause", "paused":true}));
            Action::Redraw
        };
        // Keep held-button history continuous but do not dispatch UI edges to
        // the scene, or let a paused VM accumulate a physics step.
        session.stage.pad = pad;
        session.last_ms = now;
        match action {
            Action::Wait => return Ok(true),
            Action::SetCaptions(value) => session.movie_captions.set_enabled(value),
            Action::Exit(choice) => {
                let pause = session.movie_pause.take().expect("open pause");
                session.start_ms = session
                    .start_ms
                    .saturating_add(now.saturating_sub(pause.since));
                if pause.audio_paused {
                    session.soundtrack.pause_movie(host, self.client, false)?;
                }
                world.push(json!({"op":"pause","paused":false}));
                if choice == Choice::Skip {
                    // UC1 64AA9C calls FA7E8 before joining Resume at
                    // 64AAA8; UC2 4362B8 calls D9D60. Only the regular
                    // movie end receipt can complete the task.
                    if let Some(id) = session.movie_orders.current() {
                        session.movie_orders.request_skip(id);
                    }
                }
            }
            Action::Redraw => {}
        }
        if std::env::var_os("ND_TRACE_MOVIE_PAUSE").is_some() {
            eprintln!(
                "nd-movie-pause ms={now} action={action:?} row={:?} clock={:.3} captions={} audio={:?}",
                session.movie_pause.as_ref().map(|p| p.selected),
                session.stage.real_seconds,
                session.movie_captions.enabled(),
                session.movie_pause.as_ref().map(|p| p.audio_paused)
            );
        }
        let layers = Self::ui_layers(session);
        self.submit_screen(host, session, layers, world, false)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::Button;

    fn press(pressed: u32) -> Pad {
        Pad {
            pressed,
            ..Pad::default()
        }
    }

    #[test]
    fn uc1_stock_movie_pause_distinguishes_start_pause_inhibit_and_skip() {
        assert_eq!(uc1_control(4, press(pad::START)), Control::Pause);
        assert_eq!(uc1_control(5, press(pad::START)), Control::Ignore);
        assert_eq!(uc1_control(6, press(pad::START)), Control::Skip);
        assert_eq!(uc1_control(7, press(pad::START)), Control::Ignore);
        assert_eq!(uc1_control(4, press(pad::TRIANGLE)), Control::Ignore);
        assert_eq!(uc1_control(4, press(pad::CROSS)), Control::Ignore);
        let mut pause = Pause { page: PausePage::Uc1, selected: 0, since: 0, audio_paused: false };
        assert_eq!(pause.uc1_input(press(pad::CROSS)), Action::Exit(Choice::Resume));
        assert_eq!(pause.uc1_input(press(pad::DOWN)), Action::Redraw);
        assert_eq!(pause.uc1_input(press(pad::RIGHT)), Action::SetCaptions(true));
        assert_eq!(pause.uc1_input(press(pad::CROSS)), Action::Wait);
        assert_eq!(pause.uc1_input(press(pad::LEFT)), Action::SetCaptions(false));
        assert_eq!(pause.uc1_input(press(pad::DOWN)), Action::Redraw);
        assert_eq!(pause.uc1_input(press(pad::CROSS)), Action::Exit(Choice::Skip));
        assert_eq!(pause.uc1_input(press(pad::TRIANGLE)), Action::Wait);
    }

    #[test]
    fn uc1_story_movie_abort_is_triangle_and_respects_skip_inhibit_bit() {
        for options in [0, 2, 4, 128, 1, 3, 5, 129] {
            assert_eq!(uc1_story_abort(options, press(pad::TRIANGLE)), options & 1 == 0);
            for non_abort in [pad::CROSS, pad::SQUARE, pad::START, pad::CIRCLE, 0] {
                assert!(!uc1_story_abort(options, press(non_abort)));
            }
        }
        assert!(!uc1_story_abort(0, Pad { held: pad::TRIANGLE, ..Pad::default() }));
    }

    #[test]
    fn story_movie_controls_distinguish_pause_from_abort() {
        for options in [0, 0x20, 0x40, 0xa0, 9, 2, 3] {
            let expected = if options & 1 != 0 {
                Control::Ignore
            } else if options & 2 != 0 {
                Control::Skip
            } else {
                Control::Pause
            };
            for button in [pad::START, pad::TRIANGLE] {
                assert_eq!(control(options, press(button)), expected);
            }
            for button in [0, pad::CROSS, pad::SQUARE] {
                assert_eq!(control(options, press(button)), Control::Ignore);
            }
        }
    }

    #[test]
    fn story_movie_resume_option_and_explicit_skip_have_separate_handlers() {
        let make = |name: &str, kind, condition, argument| Button {
            name: name.into(),
            text: name.into(),
            kind,
            condition,
            argument,
        };
        let page = Page {
            name: PAGE.into(),
            flags: 0,
            heading: None,
            title: None,
            buttons: vec![
                make("BUTTON_MOVIEPAUSE_RESUME", 2, 0, 0),
                make("", 3, 1, 0x346ae9ca),
                make("", 1, 0, 0),
                make("BUTTON_MOVIEPAUSE_SKIP", 2, 0, 0),
            ],
        };
        let mut p = Pause {
            page: PausePage::Catalog(0),
            selected: 0,
            since: 100,
            audio_paused: true,
        };
        assert_eq!(
            p.input(&page, press(pad::CROSS)),
            Action::Exit(Choice::Resume)
        );
        assert_eq!(p.input(&page, press(pad::DOWN)), Action::Redraw);
        assert_eq!(p.input(&page, press(pad::CROSS)), Action::Wait);
        assert_eq!(p.input(&page, press(pad::RIGHT)), Action::SetCaptions(true));
        assert_eq!(p.input(&page, press(pad::LEFT)), Action::SetCaptions(false));
        assert_eq!(p.input(&page, press(pad::DOWN)), Action::Redraw);
        assert_eq!(
            p.input(&page, press(pad::CROSS)),
            Action::Exit(Choice::Skip)
        );
        use crysirror_core::service::buttons;
        let keyboard = |key, open| {
            let input = InputFrame { buttons_pressed: key, ..Default::default() };
            Pad::read(&Pad::default(), &input).menu_input(&input, None, open)
        };
        assert_eq!(control(0, keyboard(buttons::ENTER, false)), Control::Pause);
        assert_eq!(control(0, keyboard(buttons::ESCAPE, false)), Control::Pause);
        assert_eq!(p.input(&page, keyboard(buttons::ENTER, true)), Action::Exit(Choice::Skip));
        assert_eq!(p.input(&page, keyboard(buttons::ESCAPE, true)), Action::Exit(Choice::Resume));
        assert_eq!(p.input(&page, keyboard(buttons::ENTER | buttons::ESCAPE, true)), Action::Exit(Choice::Resume));
        assert_eq!(
            p.input(&page, press(pad::START)),
            Action::Exit(Choice::Resume)
        );
    }
}
