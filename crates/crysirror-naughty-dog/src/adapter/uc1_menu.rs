// SPDX-License-Identifier: MPL-2.0
//! UC1 retail native title pages. The sample disc is BCAS20024.
//! The shared executable assembles the pages itself;
//! there is no sequel-style dc1/menu.bin on the disc.
use crate::pad as pb;

pub(super) const FRESH_PLAY: u32 = 0xa947_cc78; // 63AC48 when current task is the default/no save
// 649620 -> 63AF78 resolves this fallback heading only while 63ACF8
// has no unlocked current task to describe.
pub(super) const FRESH_MAIN_HEADING: u32 = 0x317d_0541;

pub(super) const LEGAL: u32 = 0xc313_d6f2; // 644c50
const TITLE_PROMPT: u32 = 0x338a_0580; // 644ce4

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Title,
    Main,
    Pause,
    Difficulty,
    Options,
    Game,
    Controls,
    Language,
}

impl Page {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Main => "main",
            Self::Pause => "gameplay-pause",
            Self::Difficulty => "new-game",
            Self::Options => "options",
            Self::Game => "game",
            Self::Controls => "controls",
            Self::Language => "language",
        }
    }

    pub(super) fn heading(self) -> Option<u32> {
        match self {
            Self::Title | Self::Main => None,
            Self::Pause => Some(0x8208_1d31), // 645304
            Self::Difficulty => Some(0x7aca_d242), // 645630
            Self::Options => Some(0x382c_5a86), // 645978
            Self::Game => Some(0x4dcd_2019), // 645d54
            Self::Controls => Some(0x98ab_8e19), // 64601c
            Self::Language => Some(0xfeed_1348), // 647248
        }
    }

    fn rows(self, fresh_play: bool) -> &'static [Row] {
        match self {
            Self::Title => &TITLE,
            Self::Main if fresh_play => &MAIN_FRESH,
            Self::Main => &MAIN[1..],
            Self::Pause => &PAUSE,
            // Original mode-0 conditional text (6458BC/638770):
            // a fresh profile has no Hard completion unlock. The last
            // provider returns an empty string and a noninteractive row.
            // A saved trophy state is not inferred from a host checkpoint.
            Self::Difficulty if fresh_play => &DIFFICULTY[..3],
            Self::Difficulty => &DIFFICULTY,
            Self::Options => &OPTIONS,
            Self::Game => &GAME,
            Self::Controls => &CONTROLS,
            Self::Language => &LANGUAGE,
        }
    }
}

/// Native Camera Horizontal/Vertical settings at +0x2e8/+0x2ec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CameraAxis {
    Horizontal,
    Vertical,
}

impl CameraAxis {
    pub(super) fn index(self) -> usize {
        match self {
            Self::Horizontal => 0,
            Self::Vertical => 1,
        }
    }
}

pub(super) fn axis_label(flipped: bool) -> u32 {
    // Keys stored in both camera selector providers at 646518–530
    // and 6465e0–5f4. 638458 looks them up using the 0/1 position.
    if flipped { 0x3fd9_2158 } else { 0xf52b_2ef9 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Page(Page),
    FreshPlay,
    NewGame(u32),
    Speech,
    LiveDifficulty,
    MovieSubtitles,
    GameHints,
    Sensitivity,
    CameraAxis(CameraAxis),
    ResetControls,
    Heading,
    Unsupported,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub(super) label: u32,
    action: Action,
}

impl Row {
    const fn new(label: u32, action: Action) -> Self {
        Self { label, action }
    }

    pub(super) fn enabled(self) -> bool {
        !matches!(self.action, Action::Unsupported | Action::Heading)
    }

    pub(super) fn heading(self) -> bool { self.action == Action::Heading }

    pub(super) fn camera_axis(self) -> Option<CameraAxis> {
        match self.action {
            Action::CameraAxis(axis) => Some(axis),
            _ => None,
        }
    }
}

const TITLE: [Row; 1] = [Row::new(TITLE_PROMPT, Action::Page(Page::Main))];
// Retail 6496F4 constructs the first selectable text button (action 12).
// Offer Play only for the supported fresh branch of its 63AC48 provider;
// a saved task needs the separate native restore route, not a new game.
const MAIN: [Row; 6] = [
    Row::new(FRESH_PLAY, Action::FreshPlay),
    Row::new(0xfb08_c743, Action::Page(Page::Options)),
    Row::new(0x1e87_d7b1, Action::Unsupported),
    Row::new(0x16dc_f41e, Action::Unsupported),
    Row::new(0xb9ee_4f87, Action::Page(Page::Difficulty)),
    Row::new(0x7c89_4f27, Action::Unsupported),
];
// Chapter Select 64995C uses the distinct mode-1 conditional provider.
// 638838 checks the stock chapter table for an unlocked later entry.
// The mounted fresh tasks.bin records are all -1 at status +0x3c; no
// existing save or unlock state is inferred by this fresh-only route.
// Bonuses, mode 4 at 6498B0, separately checks the task subnodes
// enumerated by 51E0A8 for at least one nonnegative status (6387B0).
const MAIN_FRESH: [Row; 4] = [MAIN[0], MAIN[1], MAIN[4], MAIN[5]];

// 645704/7ac/854/908 enqueue 1031..1034; 64a2f0→64a94c saves
// action−1031. These are UC1's 0..3 values, not the sequel's 1..4.
// The fourth is a conditional text provider; do not unlock it here.
const DIFFICULTY: [Row; 4] = [
    Row::new(0x4617_48d6, Action::NewGame(0)),
    Row::new(0xed7f_c910, Action::NewGame(1)),
    Row::new(0xb0a0_9a11, Action::NewGame(2)),
    Row::new(0x36c8_ca98, Action::Unsupported),
];
// 6453E0 followed by the retail-only branch at 649C30 through 649EB4,
// then 6454A4/645530/6455D0. The two .35 gaps are not focusable rows.
// Do not give the visible stock labels an unverified save/restore callback.
const PAUSE: [Row; 6] = [
    Row::new(0xfb08_c743, Action::Page(Page::Options)),
    Row::new(0x1e87_d7b1, Action::Unsupported),
    Row::new(0xe9e6_a7f6, Action::Unsupported),
    Row::new(0x7c89_4f27, Action::Unsupported),
    Row::new(0x47a8_02ec, Action::Unsupported),
    Row::new(0xdc38_9381, Action::Unsupported),
];
const OPTIONS: [Row; 5] = [
    Row::new(0x3999_5359, Action::Page(Page::Game)),
    Row::new(0xecff_fd59, Action::Page(Page::Controls)),
    Row::new(0x5312_6e93, Action::Unsupported),
    Row::new(0x9644_d0dc, Action::Unsupported),
    Row::new(0x8ab9_6008, Action::Page(Page::Language)),
];
// Game action 1024, constructor 645d54..645f9c. Subtitle selector
// provider +0x10 points to 0x1057e55c, also read by movie code at FBE94.
const GAME: [Row; 3] = [
    Row::new(0xce14_a07c, Action::LiveDifficulty),
    Row::new(0x6459_f585, Action::MovieSubtitles),
    Row::new(0x95e6_0ced, Action::GameHints), // 645F84, provider +0x10 = 0x101AE618
];

pub(super) const LIVE_DIFFICULTY_ROW: usize = 0;
pub(super) const MOVIE_SUBTITLES_ROW: usize = 1;
pub(super) const GAME_HINTS_ROW: usize = 2;

/// The original Game provider dispatch 0x638210 resolves the same raw
/// 0..3 text keys as the separate New Game confirmation page.
pub(super) fn difficulty_label(value: u32) -> Option<u32> {
    DIFFICULTY.get(value as usize).map(|r| r.label)
}

pub(super) fn on_off_label(enabled: bool) -> u32 {
    if enabled { 0xd183_1446 } else { 0x3206_6ec9 } // provider +0x20/+0x1c
}

// Original action 1025 -> 64b18c -> 644730. The Controls
// constructor at 64601c–64678c groups Aiming and Camera with a heading
// and spacers. The Aiming X/Y writers are distinct from Camera X/Y;
// leave those two inactive until the actual aiming consumer is connected.
const CONTROLS: [Row; 8] = [
    Row::new(0x44db_c3b6, Action::Heading),
    Row::new(0xc9b6_4fcd, Action::Sensitivity),
    Row::new(0xf04c_27ea, Action::Unsupported),
    Row::new(0x90f3_c31d, Action::Unsupported),
    Row::new(0xff7e_bc3e, Action::Heading),
    Row::new(0xf04c_27ea, Action::CameraAxis(CameraAxis::Horizontal)),
    Row::new(0x90f3_c31d, Action::CameraAxis(CameraAxis::Vertical)),
    Row::new(0xb69a_538a, Action::ResetControls),
];

// Original action 1028 -> 64aeb0 -> 644730. Constructor 647320/3c4/468
// creates selectors 1,3,2 (text, subtitle mode/language, speech).
const LANGUAGE: [Row; 3] = [
    Row::new(0x3781_ecb5, Action::Unsupported),
    Row::new(0xaca5_2391, Action::Unsupported),
    Row::new(0xbb12_bb3d, Action::Speech),
];

pub(super) const SPEECH_ROW: usize = 2;
pub(super) const SENSITIVITY_ROW: usize = 1;

/// 642BC4..642BD0 accepts the native 0x5000 mask only when the
/// newly pressed bits are exactly START's 0x1000. In gameplay
/// 643D4C has the same independent L3 veto. A held L3 is not a new
/// L3 edge, and no movement or movie input is remapped here.
pub(super) fn start_requested(pad: pb::Pad) -> bool {
    pad.hit(pb::START) && !pad.hit(pb::L3)
}

const DIRECTIONS: u32 = pb::LEFT | pb::RIGHT | pb::UP | pb::DOWN;
// 642C44–642D88 checks physical before stick for each direction.
// Keep each input's own start time; OR-ing the two sources loses edges
// when the player adds a D-pad press while already holding the stick.
const DIRECTION_ORDER: [u32; 8] = [
    pb::LEFT, pb::LEFT, pb::RIGHT, pb::RIGHT, pb::UP, pb::UP, pb::DOWN, pb::DOWN,
];
const SECONDS_PER_TICK: f32 = f32::from_bits(0x3b5a_740e);

#[derive(Debug, Default)]
struct DirectionRepeat {
    held_since: [Option<f32>; 8],
    previous_tick: Option<i64>,
}

impl DirectionRepeat {
    fn sample(&mut self, pad: pb::Pad, seconds: f64) -> Option<u32> {
        let tick = crate::hud::overlay_tick(seconds);
        if self.previous_tick.is_some_and(|previous| tick < previous) {
            *self = Self::default();
        }
        let now = tick as f32 * SECONDS_PER_TICK;
        let [x, y] = pad.left;
        // Original CF458–CF4B8/CF7F4–CF81C strictly compares the
        // raw axes to ±0.5, before CF828 radial script conversion.
        // CellPad Y is positive down; the host Pad is positive up.
        let virtual_held = [x < -0.5, x > 0.5, y > 0.5, y < -0.5];
        let previous_tick = self.previous_tick.replace(tick);
        let mut winner = None;
        for (i, button) in DIRECTION_ORDER.into_iter().enumerate() {
            let physical = i % 2 == 0;
            let held = if physical { pad.held & button != 0 } else { virtual_held[i / 2] };
            // Also accept the existing host edge-only key when its down/up
            // both arrived between polls. It has no repeating hold.
            let edge_only = physical && !held && pad.hit(button);
            let started = self.held_since[i];
            self.held_since[i] = if held { Some(started.unwrap_or(now)) } else { None };
            if winner.is_some() || !(held || edge_only) { continue; }
            let event = match (started, previous_tick) {
                _ if edge_only => true,
                (Some(started), Some(previous_tick)) =>
                    Self::repeat_crossed(started, previous_tick, tick),
                _ => true,
            };
            // If the highest-priority lane has not reached its repeat,
            // retail returns no action, not a lower-priority edge.
            winner = Some(event.then_some(button));
        }
        winner.flatten()
    }

    fn repeat_crossed(started: f32, previous: i64, current: i64) -> bool {
        // CF030 subtracts the stored float press time with a fused
        // multiply/subtract and compares integer-truncated repeat buckets.
        const FIRST: f32 = 0.25;
        const EVERY: f32 = 0.10;
        let current = (current as f32).mul_add(SECONDS_PER_TICK, -started);
        if current < FIRST { return false; }
        let previous = (previous as f32).mul_add(SECONDS_PER_TICK, -started);
        previous < FIRST || ((current - FIRST) / EVERY) as i32 != ((previous - FIRST) / EVERY) as i32
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PlainFocus {
    pub(super) shape: f32,
    pub(super) alpha: f32,
}
impl PlainFocus {
    fn endpoint(on: bool) -> Self {
        let k = if on { 1. } else { 0. };
        Self { shape: k, alpha: k }
    }
}

#[derive(Clone, Copy, Debug)]
struct PlainFocusTrack { from: PlainFocus, at: f64 }
impl PlainFocusTrack {
    const DURATION: f32 = f32::from_bits(0x3e2a_ab8a);

    fn sample(self, seconds: f64, on: bool) -> PlainFocus {
        let elapsed = (seconds - self.at) as f32;
        let to = PlainFocus::endpoint(on);
        if elapsed <= 0. { return self.from; }
        if elapsed >= Self::DURATION { return to; }
        // 62ED88..62ED9C assigns this ordinary button's primary
        // +0xc appearance track through 642740, curve mode 0.
        // At 64250c appearance can overshoot but 64268c clamps alpha.
        let scale = f32::from_bits(0x3f55_5555).acos()
            .mul_add(f32::from_bits(0x3f22_f983), 1.);
        let k = -1.2 * ((elapsed / Self::DURATION).mul_add(scale, 1.)
            * std::f32::consts::FRAC_PI_2).cos();
        let a = k.clamp(0., 1.);
        PlainFocus {
            shape: self.from.shape.mul_add(1. - k, to.shape * k),
            alpha: self.from.alpha.mul_add(1. - a, to.alpha * a),
        }
    }
}

#[derive(Debug)]
pub(super) struct Menu {
    pub(super) page: Page,
    pub(super) selected: usize,
    main_selection: usize,
    in_game: bool,
    fresh_play: bool,
    directions: DirectionRepeat,
    focus_tracks: [Option<PlainFocusTrack>; CONTROLS.len()],
    focus_seconds: f64,
    redraw_focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Wait,
    ClosePause,
    Changed,
    FreshPlay,
    NewGame(u32),
    SpeechDirection(i8),
    DifficultyDirection(i8),
    SetMovieSubtitles(bool),
    SetGameHints(bool),
    SensitivityDirection(i8),
    SetCameraAxis(CameraAxis, bool),
    ResetControls,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Menu {
    pub(super) fn new(fresh_play: bool) -> Self {
        Self { page: Page::Title, selected: 0, main_selection: 0, fresh_play, in_game: false,
            directions: DirectionRepeat::default(), focus_tracks: [None; CONTROLS.len()],
            focus_seconds: 0., redraw_focus: false }
    }

    pub(super) fn gameplay_pause() -> Self {
        Self { page: Page::Pause, selected: 0, in_game: true, ..Self::default() }
    }

    pub(super) fn rows(&self) -> &'static [Row] {
        self.page.rows(self.fresh_play)
    }

    /// The already decoded pages whose visible body consists entirely
    /// of 62EC68 text buttons and, for fresh Main, two spacers.
    pub(super) fn native_plain_page(&self) -> Option<(u32, bool, usize)> {
        match (self.page, self.fresh_play) {
            (Page::Main, true) => Some((FRESH_MAIN_HEADING, true, MAIN_FRESH.len())),
            (Page::Difficulty, true) => Some((Page::Difficulty.heading()?, false, 3)),
            (Page::Options, _) => Some((Page::Options.heading()?, false, OPTIONS.len())),
            _ => None,
        }
    }

    pub(super) fn observe_pause_opening(&mut self, pad: pb::Pad, seconds: f64) {
        // Opening Pause consumes Start, but the pad still observes the
        // simultaneous directional hold for the next UI sample.
        let _ = self.directions.sample(pad, seconds);
    }

    pub(super) fn input_at(&mut self, mut pad: pb::Pad, seconds: f64) -> Outcome {
        let direction = self.directions.sample(pad, seconds);
        pad.pressed &= !DIRECTIONS;
        // 642BD4–642C44 routes one-shot confirm/back before direction.
        // Preserve the existing host bindings and keep Start one-shot.
        if !pad.hit(pb::CROSS | pb::CIRCLE) {
            pad.pressed |= direction.unwrap_or(0);
        }
        self.focus_seconds = seconds;
        // The last frame is redrawn once (before clearing the track).
        self.redraw_focus = self.focus_tracks.iter().any(Option::is_some);
        for t in &mut self.focus_tracks {
            if t.is_some_and(|t| (seconds - t.at) as f32 >= PlainFocusTrack::DURATION) {
                *t = None;
            }
        }
        let page = self.page;
        let previous = self.selected;
        let event = self.input(pad);
        if self.page != page {
            self.focus_tracks.fill(None);
            self.redraw_focus = false;
        } else if self.selected != previous {
            for row in [previous, self.selected] {
                if self.original_plain_action(row) {
                    let from = self.focus_tracks[row].map_or_else(
                        || PlainFocus::endpoint(row == previous), |t| t.sample(seconds, row == previous));
                    self.focus_tracks[row] = Some(PlainFocusTrack { from, at: seconds });
                    self.redraw_focus = true;
                }
            }
        }
        event
    }

    pub(super) fn focus_redraw(&self) -> bool { self.redraw_focus }

    pub(super) fn plain_focus(&self, row: usize) -> PlainFocus {
        let on = row == self.selected;
        self.focus_tracks.get(row).copied().flatten()
            .map_or_else(|| PlainFocus::endpoint(on), |t| t.sample(self.focus_seconds, on))
    }

    // Implemented 62EC68 plain buttons only. No assumption about
    // primary focus ownership of disabled rows or other widgets.
    pub(super) fn original_plain_action(&self, row: usize) -> bool {
        (self.page == Page::Main && self.rows().get(row).is_some_and(|r| r.enabled()))
            || matches!((self.page, row), (Page::Difficulty, 0..=2)
                | (Page::Options, 0 | 1 | 4) | (Page::Pause, 0))
            || (self.page == Page::Controls && self.rows().get(row)
                .is_some_and(|r| r.action == Action::ResetControls))
    }

    fn input(&mut self, pad: pb::Pad) -> Outcome {
        if self.in_game && (start_requested(pad)
            || (self.page == Page::Pause && pad.hit(pb::CIRCLE)))
        {
            return Outcome::ClosePause;
        }
        if pad.hit(pb::CIRCLE) && self.page != Page::Title {
            (self.page, self.selected) = if self.in_game && self.page == Page::Options {
                (Page::Pause, 0)
            } else if self.page == Page::Main {
                (Page::Title, 0)
            } else if self.page == Page::Language {
                (Page::Options, OPTIONS.len() - 1)
            } else if self.page == Page::Game {
                (Page::Options, 0)
            } else if self.page == Page::Controls {
                (Page::Options, 1)
            } else {
                (Page::Main, self.main_selection)
            };
            return Outcome::Changed;
        }
        let rows = self.rows();
        if self.page != Page::Title && pad.hit(pb::UP | pb::DOWN) {
            let step = if pad.hit(pb::UP) { rows.len() - 1 } else { 1 };
            loop {
                self.selected = (self.selected + step) % rows.len();
                if !rows[self.selected].heading() { break; }
            }
            return Outcome::Changed;
        }
        // 630188/6302a8 test selector bounds before the corresponding
        // change. Cross is not a substitute for the left/right selectors.
        if rows[self.selected].action == Action::Speech && pad.hit(pb::LEFT | pb::RIGHT) {
            return Outcome::SpeechDirection(if pad.hit(pb::LEFT) { -1 } else { 1 });
        }
        if rows[self.selected].action == Action::LiveDifficulty && pad.hit(pb::LEFT | pb::RIGHT) {
            return Outcome::DifficultyDirection(if pad.hit(pb::LEFT) { -1 } else { 1 });
        }
        if rows[self.selected].action == Action::MovieSubtitles && pad.hit(pb::LEFT | pb::RIGHT) {
            return Outcome::SetMovieSubtitles(!pad.hit(pb::LEFT));
        }
        if rows[self.selected].action == Action::GameHints && pad.hit(pb::LEFT | pb::RIGHT) {
            return Outcome::SetGameHints(!pad.hit(pb::LEFT));
        }
        if self.page == Page::Controls && self.selected == SENSITIVITY_ROW && pad.hit(pb::LEFT | pb::RIGHT) {
            return Outcome::SensitivityDirection(if pad.hit(pb::LEFT) { -1 } else { 1 });
        }
        // 630188/6302a8 bound the selector to native positions 0 and 1.
        // Left chooses Normal, Right chooses Flipped; Cross does neither.
        if let Some(axis) = rows[self.selected].camera_axis()
            && pad.hit(pb::LEFT | pb::RIGHT)
        {
            return Outcome::SetCameraAxis(axis, !pad.hit(pb::LEFT));
        }
        if !(if self.page == Page::Title { start_requested(pad) } else { pad.hit(pb::CROSS) }) {
            return Outcome::Wait;
        }
        match rows[self.selected].action {
            Action::Page(page) => {
                if self.page == Page::Main {
                    self.main_selection = self.selected;
                }
                self.page = page;
                // The page initializer writes selected index 1 at 645938.
                self.selected = usize::from(matches!(page, Page::Difficulty | Page::Controls));
                Outcome::Changed
            }
            Action::FreshPlay => Outcome::FreshPlay,
            Action::NewGame(raw) => Outcome::NewGame(raw),
            Action::ResetControls => Outcome::ResetControls,
            Action::Speech | Action::LiveDifficulty | Action::MovieSubtitles | Action::GameHints | Action::Sensitivity | Action::CameraAxis(_) |
                Action::Heading | Action::Unsupported => Outcome::Wait,
        }
    }
}

/// UC1 retail title action 1 uses widget flags 0xb (644D28..30).
/// The flag-1 draw path at 634390 reads UI clock seconds from the draw
/// context (642FE8..643084, 300 Hz clock at 0x101AD8F8+0xA0), then applies
/// 0.25 + 0.75 * (cos(4*t)+1)/2 to the label's alpha only.
pub(super) fn title_prompt_opacity(real_seconds: f64) -> u8 {
    let ticks = crate::hud::overlay_tick(real_seconds);
    let seconds = ticks as f32 * SECONDS_PER_TICK;
    let normalized = (4. * seconds).cos().mul_add(0.5, 0.5);
    let alpha = (1. - normalized).mul_add(0.25, normalized);
    (alpha * 255.) as u8
}

#[cfg(test)]
#[test]
fn uc1_title_prompt_uses_original_clock_and_quarter_alpha_floor() {
    assert_eq!(title_prompt_opacity(0.), 255);
    assert_eq!(title_prompt_opacity(118. / 300.), 159);
    assert_eq!(title_prompt_opacity(236. / 300.), 63);
    assert_eq!(title_prompt_opacity(471. / 300.), 254);
    assert_eq!(title_prompt_opacity(0.001), 255);
}

/// Native type-2 slider: 640970 supplies a 200 px box with height
/// 0.8*10; 64170C draws an alpha-only back and a 2 px inset fill.
/// The internal fill never disappears at minimum (641794-64179c).
/// Anchor to the end of the host-owned row; no outer page-layout claim.
pub(super) fn sensitivity_rects(row: [i32; 4], step: u8) -> [[f32; 4]; 2] {
    let [x, y, width, height] = row.map(|v| v as f32);
    let left = x + width - 200.;
    let top = y + (height - 8.) * 0.5;
    let percent = f32::from(step.min(10)) * 10.;
    let fill = (percent * (196. * 0.01)).max(1.);
    [[left, top, 200., 8.], [left + 2., top + 2., fill, 4.]]
}

/// Stable 16:9 menu frame: 0x6436a4 initializes the draw transform;
/// 0x642fb0 publishes viewport {0,0,width,height}; 0x637758 draws type 5
/// using horizontal centre (0x63df88–0x63df9c) and vertical start.
/// Type 5 measures 1024x512 at 0x6409b0 and draws with y−40 at
/// 0x6417fc. Keep the original full vertices; the canvas clips normally.
pub(super) fn title_logo_rect(view_width: i32) -> [f32; 4] {
    [(view_width as f32 - 1024.) * 0.5, -40., 1024., 512.]
}

/// Drawer::Init (63f92c–63fa44) asks for the language-suffixed stock
/// material, then falls back to the base material (63fc74/63fccc).
/// The English catalog is 2; 5/6/11/12 are German/Spanish/Japanese/Korean
/// on this disc. The shader samples unit 0 RGB and unit 1 red for opacity.
pub(super) fn logo(
    package: &dyn crysirror_core::service::AssetReader,
    materials: &crate::mesh::Loaded,
    descriptors: &[crate::texture::VramDesc],
    language: u32,
) -> anyhow::Result<Option<crysirror_image::ImageSurface>> {
    let selected = match language {
        5 => "General/menu/menu-logo-ger/Default",
        6 => "General/menu/menu-logo-spa/Default",
        11 => "General/menu/menu-logo-jpn/Default",
        12 => "General/menu/menu-logo-kor/Default",
        _ => "General/menu/menu-logo/Default",
    };
    paired_image(package, materials, descriptors, selected, Some("General/menu/menu-logo/Default"))
}

/// Stock menu-edge is the separate full-UV white-tinted slot-1 quad
/// (63FA3C/63FA7C -> 63D928). It is not the gameplay/movie pause grade.
pub(super) fn edge(
    package: &dyn crysirror_core::service::AssetReader,
    materials: &crate::mesh::Loaded,
    descriptors: &[crate::texture::VramDesc],
) -> anyhow::Result<Option<crysirror_image::ImageSurface>> {
    paired_image(package, materials, descriptors, "General/menu/menu-edge/Default", None)
}

fn paired_image(
    package: &dyn crysirror_core::service::AssetReader,
    materials: &crate::mesh::Loaded,
    descriptors: &[crate::texture::VramDesc],
    selected: &str,
    fallback_name: Option<&str>,
) -> anyhow::Result<Option<crysirror_image::ImageSurface>> {
    use anyhow::{Context, ensure};
    let dir = &materials.directory;
    let Some(table) = dir.items.iter().find(|item| item.kind == "MATERIAL_TABLE_1") else { return Ok(None) };
    let table = table.payload_offset as usize;
    let count = materials.u32(table + 0xc)? as usize;
    ensure!(count <= 4096, "UC1 title material count");
    let list = materials.ptr(table + 0x20)?;
    let mut fallback = None;
    let mut chosen = None;
    for i in 0..count {
        let entry = materials.ptr(list + i * 4)?;
        let text = materials.ptr(entry)?;
        let name = materials.data.get(text..).and_then(|bytes| bytes.split(|b| *b == 0).next());
        if name == Some(selected.as_bytes()) {
            chosen = Some(entry);
            break;
        }
        if name.zip(fallback_name).is_some_and(|(name, fallback)| name == fallback.as_bytes()) { fallback = Some(entry); }
    }
    let Some(entry) = chosen.or(fallback) else { return Ok(None) };
    let pass = materials.ptr(materials.ptr(entry + 0x10)?)?;
    let data = materials.ptr(materials.ptr(pass + 0x10)?)?;
    // Check the program itself, not a common default texture selector.
    // UC1 menu.pak original FP 0: TEX T1→R0.x, alpha = R0.x×COL0.a,
    // TEX T0→R2.xyz, RGB = R2.xyz×COL0.xyz.
    let program = crate::rsx::pass_program(materials, data)?;
    let [mask_sample, tint, alpha, color_sample, rgb] = program.as_slice()
        else { anyhow::bail!("UC1 title program shape") };
    let ops = [mask_sample.op, tint.op, alpha.op, color_sample.op, rgb.op];
    ensure!(ops == [crate::rsx::TEX, crate::rsx::MOV, crate::rsx::MUL, crate::rsx::TEX, crate::rsx::MUL]
        && mask_sample.texture == 1 && mask_sample.mask == [true,false,false,false]
        && alpha.mask == [false,false,false,true] && alpha.sources[0].swizzle == [0;4]
        && color_sample.texture == 0 && rgb.mask == [true,true,true,false],
        "UC1 title program sampler contract");
    let count = materials.u32(data + 0x10)? as usize;
    ensure!(count <= 256, "UC1 title binding count");
    let mut units = [None; 2];
    for i in 0..count {
        let row = data + 0x40 + 16 * i;
        let unit = materials.u16(row)? as usize;
        if unit < units.len() && materials.u16(row + 6)? == 0x202 {
            let binding = materials.ptr(row + 0xc)?;
            ensure!(units[unit].is_none(), "duplicate UC1 title sampler");
            units[unit] = Some(materials.u32(materials.ptr(binding)?)?);
        }
    }
    let texture = |n: usize| -> anyhow::Result<_> {
        let id = units[n].context("UC1 title sampler is not bound")?;
        descriptors.iter().find(|d| d.id == id).context("UC1 title sampler is not resident")
    };
    let mut color = texture(0)?.decode(package, dir.texture_base)?;
    let mask = texture(1)?.decode(package, dir.texture_base)?;
    ensure!((color.width, color.height) == (mask.width, mask.height), "UC1 title mask dimensions");
    for (p, m) in color.rgba.chunks_exact_mut(4).zip(mask.rgba.chunks_exact(4)) { p[3] = m[0]; }
    // Both retail callers (641884/63D94C) use 63EF20 -> 63ED18 -> 63E740.
    // Its vertex writer flips both V coordinates (0x63e780/0x63e8ac).
    // Our Host UVs cannot be reversed, so reverse the decoded rows once.
    crate::hud::retail_quad_uv(&mut color);
    Ok(Some(color))
}

#[cfg(test)]
mod tests {
    #[test]
    fn uc1_plain_focus_retargets_from_the_sampled_ordinary_row_and_retires() {
        let mut menu = Menu::gameplay_pause();
        let edge = |button| pb::Pad { pressed: button, ..Default::default() };
        assert_eq!(menu.plain_focus(0).alpha, 1.);
        assert_eq!(menu.input_at(edge(pb::DOWN), 1.), Outcome::Changed);
        assert!(menu.focus_redraw());
        assert_eq!(menu.plain_focus(0).alpha, 1.);
        menu.input_at(edge(0), 1.05);
        let live = menu.plain_focus(0);
        assert!(live.shape > 0. && live.shape < 1. && live.alpha > 0. && live.alpha < 1.);
        assert_eq!(menu.input_at(edge(pb::UP), 1.05), Outcome::Changed);
        assert_eq!(menu.plain_focus(0).shape.to_bits(), live.shape.to_bits());
        assert_eq!(menu.plain_focus(0).alpha.to_bits(), live.alpha.to_bits());
        menu.input_at(edge(0), 1.22);
        assert_eq!(menu.plain_focus(0).alpha, 1.);
        assert!(menu.focus_redraw());
        assert!(menu.focus_tracks.iter().all(Option::is_none));
        menu.input_at(edge(0), 1.24);
        assert!(!menu.focus_redraw());
    }

    use super::*;

    #[test]
    fn uc1_menu_direction_repeat_matches_native_sequence_and_independent_sources() {
        let mut repeat = DirectionRepeat::default();
        let mut poll = |ticks, held, pressed, left| repeat.sample(
            pb::Pad { held, pressed, left, ..Default::default() }, f64::from(ticks) / 300.);
        assert_eq!(poll(0, 0, 0, [-0.5, 0.5]), None, "no direction exactly at half stick");
        assert_eq!(poll(1, 0, 0, [-0.75, 0.75]), Some(pb::LEFT), "left before up");
        assert_eq!(poll(74, pb::RIGHT, pb::RIGHT, [-0.75, 0.75]), None,
            "left hold wins even on a new right press");
        assert_eq!(poll(77, pb::RIGHT, 0, [-0.75, 0.75]), Some(pb::LEFT));
        assert_eq!(poll(90, pb::LEFT, pb::LEFT, [-0.75, 0.75]), Some(pb::LEFT),
            "new D-pad Left has its own timestamp and precedence over the held stick");
        assert_eq!(poll(92, pb::LEFT, pb::LEFT, [-0.75, 0.75]), None,
            "duplicate host keydown is not a second first press");
        assert_eq!(poll(111, 0, 0, [-0.75, 0.75]), Some(pb::LEFT),
            "releasing D-pad does not reset the native left-stick stamp");
        assert_eq!(poll(500, 0, 0, [-0.75, 0.75]), Some(pb::LEFT),
            "one action on a delayed poll, not a backlog");
        assert_eq!(poll(500, 0, 0, [-0.75, 0.75]), None);
        assert_eq!(poll(1, 0, 0, [0., -0.75]), Some(pb::DOWN), "clock rebase");
        assert_eq!(poll(2, 0, pb::UP, [0., 0.]), Some(pb::UP), "edge-only host key");
        assert_eq!(poll(90, 0, 0, [0., 0.]), None);
    }

    #[test]
    fn uc1_l3_vetoes_only_a_simultaneous_new_start_edge() {
        let pair = pb::START | pb::L3;
        let both = pb::Pad { held: pair, pressed: pair, ..Default::default() };
        let held_l3 = pb::Pad { pressed: pb::START, ..both };
        assert!(!start_requested(both));
        assert!(start_requested(held_l3));

        let mut title = Menu::new(true);
        assert_eq!(title.input_at(both, 0.), Outcome::Wait);
        assert_eq!(title.page, Page::Title);
        assert_eq!(title.input_at(held_l3, 0.032), Outcome::Changed);
        assert_eq!(title.page, Page::Main);

        let mut pause = Menu::gameplay_pause();
        pause.page = Page::Game;
        assert_eq!(pause.input_at(both, 0.), Outcome::Wait);
        assert_eq!(pause.page, Page::Game);
        assert_eq!(pause.input_at(held_l3, 0.032), Outcome::ClosePause);
    }

    #[test]
    fn uc1_menu_direction_repeat_does_not_repeat_title_or_confirmation() {
        use Outcome::*;
        let mut menu = Menu::new(true);
        let sample = |held, pressed, left| pb::Pad { held, pressed, left, ..Default::default() };
        assert_eq!(menu.input_at(sample(pb::DOWN, pb::DOWN, [0.; 2]), 0.), Wait);
        assert_eq!(menu.input_at(sample(pb::DOWN, 0, [0.; 2]), 0.256), Wait);
        assert_eq!(menu.page, Page::Title);
        assert_eq!(menu.input_at(sample(pb::START, pb::START, [0.; 2]), 0.272), Changed);
        assert_eq!(menu.page, Page::Main);
        assert_eq!(menu.input_at(sample(pb::START, 0, [0.; 2]), 0.6), Wait);
        // 642C0C handles confirm rather than also moving down.
        assert_eq!(menu.input_at(sample(pb::CROSS | pb::DOWN, pb::CROSS | pb::DOWN, [0.; 2]), 0.616), FreshPlay);
        assert_eq!(menu.input_at(sample(pb::CROSS | pb::DOWN, 0, [0.; 2]), 0.872), Changed);
        assert_eq!(menu.selected, 1);
    }

    #[test]
    fn uc1_language_selector_routes_only_speech_and_returns_to_language_entry() {
        use Outcome::*;
        let mut menu = Menu::default();
        let mut send = |pressed| menu.input(pb::Pad { pressed, ..Default::default() });
        assert_eq!(send(pb::START), Changed);
        assert_eq!(send(pb::CROSS), Changed);
        assert_eq!(send(pb::UP), Changed);
        assert_eq!(send(pb::CROSS), Changed);
        assert_eq!(send(pb::LEFT), Wait);
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::RIGHT), Wait);
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::LEFT), SpeechDirection(-1));
        assert_eq!(send(pb::RIGHT), SpeechDirection(1));
        assert_eq!(send(pb::CROSS), Wait);
        assert_eq!(send(pb::CIRCLE), Changed);
        assert_eq!(menu.page, Page::Options);
        assert_eq!(menu.selected, 4);
    }

    #[test]
    fn uc1_camera_choices_are_bounds_not_toggles_and_reset_is_a_button() {
        use Outcome::*;
        let mut menu = Menu { page: Page::Controls, selected: SENSITIVITY_ROW, ..Menu::default() };
        let mut send = |pressed| menu.input(pb::Pad { pressed, ..Default::default() });
        assert_eq!(send(pb::DOWN), Changed); // Aiming horizontal, not Camera X.
        assert_eq!(send(pb::RIGHT), Wait);
        assert_eq!(send(pb::DOWN), Changed); // Aiming vertical.
        assert_eq!(send(pb::LEFT), Wait);
        assert_eq!(send(pb::DOWN), Changed); // Skip the Camera heading.
        assert_eq!(send(pb::RIGHT), SetCameraAxis(CameraAxis::Horizontal, true));
        assert_eq!(send(pb::RIGHT), SetCameraAxis(CameraAxis::Horizontal, true));
        assert_eq!(send(pb::LEFT), SetCameraAxis(CameraAxis::Horizontal, false));
        assert_eq!(send(pb::CROSS), Wait);
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::RIGHT), SetCameraAxis(CameraAxis::Vertical, true));
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::RIGHT), Wait);
        assert_eq!(send(pb::CROSS), ResetControls);
    }

    #[test]
    fn uc1_fresh_play_is_a_distinct_first_action_when_supported() {
        let pad = |pressed| pb::Pad { pressed, ..Default::default() };
        let mut menu = Menu::new(true);
        assert_eq!(menu.input(pad(pb::START)), Outcome::Changed);
        // 635CD8 scans from zero and selects the first accepting widget.
        assert_eq!(menu.selected, 0);
        assert_eq!(menu.rows()[menu.selected].label, FRESH_PLAY);
        assert_eq!(menu.input(pad(pb::CROSS)), Outcome::FreshPlay);
        assert!(!menu.rows().iter().any(|row| matches!(row.label, 0x16dc_f41e | 0x1e87_d7b1)),
            "fresh Chapter Select and Bonuses create no blank focus slots");
        assert_eq!(menu.input(pad(pb::DOWN)), Outcome::Changed);
        assert_eq!(menu.input(pad(pb::CROSS)), Outcome::Changed);
        assert_eq!(menu.page, Page::Options);
        assert_eq!(menu.input(pad(pb::CIRCLE)), Outcome::Changed);
        assert_eq!(menu.selected, 1);
        let mut old_profile = Menu::new(false);
        assert_eq!(old_profile.input(pad(pb::START)), Outcome::Changed);
        assert!(!old_profile.rows().iter().any(|row| row.label == FRESH_PLAY));
    }

    #[test]
    fn uc1_fresh_new_game_skips_the_locked_crushing_provider() {
        let mut menu = Menu { page: Page::Difficulty, selected: 2, ..Menu::new(true) };
        assert_eq!(menu.rows().iter().map(|row| row.label).collect::<Vec<_>>(),
            [0x4617_48d6, 0xed7f_c910, 0xb0a0_9a11]);
        assert_eq!(menu.input(pb::Pad { pressed: pb::DOWN, ..Default::default() }), Outcome::Changed);
        assert_eq!(menu.selected, 0, "the unavailable widget must not steal focus");
        assert_eq!(menu.input(pb::Pad { pressed: pb::CROSS, ..Default::default() }), Outcome::NewGame(0));
        // Keep the raw label table for actual non-fresh 3 values.
        assert_eq!(difficulty_label(3), Some(0x36c8_ca98));
    }

    #[test]
    fn uc1_title_navigation_uses_retail_labels_and_raw_difficulty() {
        let mut menu = Menu::default();
        let mut send = |pressed| menu.input(pb::Pad { pressed, ..Default::default() });
        use Outcome::*;
        assert_eq!(send(pb::CROSS), Wait);
        assert_eq!(send(pb::START), Changed);
        assert_eq!(send(pb::CROSS), Changed); // Options.
        assert_eq!(send(pb::CROSS), Changed); // Game.
        assert_eq!(send(pb::DOWN), Changed); // Subtitles.
        assert_eq!(send(pb::CROSS), Wait);
        assert_eq!(send(pb::RIGHT), SetMovieSubtitles(true));
        assert_eq!(send(pb::LEFT), SetMovieSubtitles(false));
        assert_eq!(send(pb::DOWN), Changed); // Game Hints.
        assert_eq!(send(pb::CROSS), Wait);
        assert_eq!(send(pb::LEFT), SetGameHints(false));
        assert_eq!(send(pb::RIGHT), SetGameHints(true));
        assert_eq!(send(pb::CIRCLE), Changed); // Options.
        assert_eq!(send(pb::CIRCLE), Changed);
        for _ in 0..3 {
            assert_eq!(send(pb::DOWN), Changed);
        }
        assert_eq!(send(pb::CROSS), Changed); // New Game.
        assert_eq!(send(pb::CROSS), NewGame(1));
        assert_eq!(send(pb::UP), Changed);
        assert_eq!(send(pb::CROSS), NewGame(0));
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::CROSS), NewGame(2));
        assert_eq!(send(pb::DOWN), Changed);
        assert_eq!(send(pb::CROSS), Wait); // No fake Crushing unlock.
        assert_eq!(send(pb::CIRCLE), Changed);
        assert_eq!(menu.page, Page::Main);
        assert_eq!(menu.rows()[menu.selected].label, 0xb9ee_4f87);
    }
}
