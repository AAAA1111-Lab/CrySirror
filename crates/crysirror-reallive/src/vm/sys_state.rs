// SPDX-License-Identifier: MPL-2.0
//! The VM-state part of the original `System` (settings, system commands,
//! RNG, default image names, DLL slots). Images, text, sound and windows are
//! engine services driven by the adapter, not fields here.
use crate::vm::gameexe::Gameexe;
use crate::vm::settings::{Settings, Syscom};

#[derive(Debug, Clone)]
pub struct Sys {
    pub settings: Settings,
    pub defaults: Settings,
    pub syscom: Syscom,
    pub rng: u64,
    pub default_grp: String,
    pub default_bgr: String,
    /// Set when a volume or mute setting changed; the adapter applies it.
    pub volumes_changed: bool,
    pub dlls: crysirror_reallive_dll::Dlls,
    /// Retained objects (state only; the adapter projects them to layers).
    pub gfx: crate::vm::graphics::Gfx,
    /// Engine clock in ms, set by the adapter before each step.
    pub clock_ms: u64,
    /// Skip / fast-forward in effect (Ctrl, skip mode).
    pub fast_forward: bool,
    pub input: Input,
    owner_text_start: Option<u64>,
    owner_text_count: u32,
    pub frames: crate::vm::clock::FrameCounters,
    pub backlog_enabled: bool,
    pub read_jump_cancel: bool,
    pub ctrl_key_skip: bool,
    pub key_cursor: i32,
    pub mouse_cursor: i32,
    pub misc_flags: Vec<i32>,
    pub system_menu_animation: bool,
    /// Original `System::remembered`: switches and values scripts set and
    /// read back (adopted RealLiveMax `sys_max` tables).
    pub remembered: std::collections::BTreeMap<u16, i32>,
    /// Script-visible sound state (volumes, names, fades); playback is the
    /// engine's.
    pub sound: crate::vm::sound_state::SoundState,
    /// `#CGTABLE_FILENAME`, decoded by the shared resource catalogue.
    pub cg_table: Option<std::rc::Rc<crysirror_resource::cg_catalog::CgCatalog>>,
    pub cg_table_enabled: bool,
    /// `SET_MOUSEAREA`: the pointer is confined to `(x1, y1, x2, y2)`.
    pub mouse_area: Option<(i32, i32, i32, i32)>,
    /// `SetCursorPos`: a pointer warp the host is asked to perform.
    pub warp_cursor: Option<(i32, i32)>,
    /// Interface sounds (`#SE.nnn`) the VM asked for; the adapter plays them.
    pub se_requests: Vec<i32>,
    /// `select_btnobjstart`: the polled button-object selection.
    pub polled_buttons: Option<crate::vm::select::PolledButtons>,
}

/// A mouse button of the original input events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// Keys VM waits react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Escape,
    Enter,
    Space,
}

/// Original `input::InputEvent`s of one frame, filled by the adapter from
/// the shared input frame's edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    Press(Button),
    Release(Button),
    KeyDown(Key),
}

/// Clicks the adapter received and VM waits may consume.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub clicks: Vec<(i32, i32)>,
    /// This frame's button/key edges, consumed by VM selections.
    pub events: Vec<InputEvent>,
    /// Pointer position at the start of the frame.
    pub mouse: (i32, i32),
    /// Accumulated wheel notches since `MOUSEWHEELCLEAR` (-up, +down).
    pub wheel: i32,
    /// Original double-click records (left, right) since `DBLCLKCLEAR`.
    pub double_clicks: [Option<(i32, i32)>; 2],
    /// Key codes pressed since `CLEAR_KEYTABLE` and those held now.
    pub keys_pressed: std::collections::BTreeSet<i32>,
    pub keys_held: std::collections::BTreeSet<i32>,
    pub key_mouse: bool,
    pub ctrl: bool,
    pub shift: bool,
}

impl Input {
    pub(crate) fn take_wait_trigger(&mut self) -> Option<i32> {
        let at = self
            .events
            .iter()
            .position(|event| matches!(event, InputEvent::Press(_) | InputEvent::KeyDown(_)))?;
        let event = self.events.remove(at);
        Some(match event {
            InputEvent::Press(Button::Right) | InputEvent::KeyDown(Key::Escape) => -1,
            _ => 1,
        })
    }

    pub fn take_click(&mut self) -> Option<(i32, i32)> {
        (!self.clicks.is_empty()).then(|| self.clicks.remove(0))
    }
}

impl Sys {
    pub fn new(gameexe: &Gameexe) -> Self {
        let settings = Settings::from_gameexe(gameexe);
        Self {
            defaults: settings.clone(),
            settings,
            syscom: Syscom::from_gameexe(gameexe),
            // Upstream's deterministic (virtual clock) seed; the adapter runs
            // on the engine clock, so replays stay reproducible.
            rng: 0x853c_49e6_748f_ea9b,
            default_grp: String::new(),
            default_bgr: String::new(),
            volumes_changed: false,
            dlls: Default::default(),
            gfx: Default::default(),
            clock_ms: 0,
            fast_forward: false,
            input: Input::default(),
            owner_text_start: None,
            owner_text_count: 0,
            frames: Default::default(),
            backlog_enabled: true,
            read_jump_cancel: false,
            ctrl_key_skip: true,
            key_cursor: 0,
            mouse_cursor: 0,
            misc_flags: Vec::new(),
            system_menu_animation: true,
            remembered: Default::default(),
            sound: crate::vm::sound_state::SoundState::new(),
            cg_table: None,
            cg_table_enabled: true,
            mouse_area: None,
            warp_cursor: None,
            se_requests: Vec::new(),
            polled_buttons: None,
        }
    }

    pub(crate) fn record_owner_text(&mut self, glyphs: usize) {
        if glyphs != 0 {
            self.owner_text_start.get_or_insert(self.clock_ms);
            self.owner_text_count = self
                .owner_text_count
                .saturating_add(glyphs.min(u32::MAX as usize) as u32);
        }
    }

    pub(crate) fn reset_owner_text(&mut self) {
        self.owner_text_start = None;
        self.owner_text_count = 0;
    }

    /// 0288930 (5143B0): one or more glyphs incur at least seven glyphs'
    /// time; elapsed reveal reduces the character delay but never the minimum.
    pub(crate) fn take_owner_delay(&mut self) -> u64 {
        let per_char = self.remembered.get(&191).copied().unwrap_or(70) as u64;
        let min = self.remembered.get(&192).copied().unwrap_or(300) as u64;
        let count = self.owner_text_count;
        let count = if count == 0 { 0 } else { count.max(7) };
        let elapsed = self
            .clock_ms
            .saturating_sub(self.owner_text_start.unwrap_or(self.clock_ms));
        self.reset_owner_text();
        (u64::from(count) * per_char)
            .saturating_sub(elapsed)
            .saturating_add(min)
            .clamp(1, i32::MAX as u64)
    }

    pub(crate) fn return_deadline(&self) -> Option<u64> {
        let time = self.remembered.get(&341).copied().unwrap_or(0);
        ((1..60_000).contains(&time) && self.remembered.get(&343) == Some(&1))
            .then(|| self.clock_ms.saturating_add(time as u64))
    }

    pub(crate) fn return_ready(&self, deadline: Option<u64>) -> bool {
        self.remembered.get(&343) == Some(&1)
            && self.remembered.get(&341).is_some_and(|time| *time != 0)
            && deadline.is_some_and(|deadline| self.clock_ms >= deadline)
    }

    /// Original `System::play_se`: an interface sound by `#SE` number.
    pub fn play_se(&mut self, number: i32) {
        if !self.fast_forward {
            self.se_requests.push(number);
        }
    }

    pub fn now(&self) -> u64 {
        self.clock_ms
    }

    pub fn should_fast_forward(&self) -> bool {
        self.fast_forward
    }

    // Copied from siglus_rs `System::random` (5f358ef).
    pub fn random(&mut self, min: i32, max: i32) -> i32 {
        let (low, high) = if min <= max { (min, max) } else { (max, min) };
        // splitmix64
        self.rng = self.rng.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let span = (i64::from(high) - i64::from(low) + 1) as u64;
        (i64::from(low) + (z % span) as i64) as i32
    }
}
