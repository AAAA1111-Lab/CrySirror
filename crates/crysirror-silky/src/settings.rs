use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub speed: u8,
    pub progressive: bool,
    pub punctuation: bool,
    pub read_only_skip: bool,
    pub skip_speed: u8,
    pub auto: bool,
    pub auto_speed: u8,
    pub auto_voice_wait: bool,
    pub continue_auto: bool,
    pub continue_skip: bool,
    pub choice_save: bool,
    pub help: bool,
    pub window_locked: bool,
    pub window_color: [u8; 4],
    pub effects: u8,
    pub movies: bool,
    pub stand_animation: bool,
    pub cg_animation: bool,
    pub confirm: [bool; 9],
    pub right_click: u8,
    pub volume: [u8; 10],
    pub audible: [bool; 10],
    pub stop_voice: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: 50,
            progressive: true,
            punctuation: true,
            read_only_skip: false,
            skip_speed: 50,
            auto: false,
            auto_speed: 50,
            auto_voice_wait: true,
            continue_auto: true,
            continue_skip: true,
            choice_save: true,
            help: true,
            window_locked: true,
            window_color: [0, 0, 0, 40],
            effects: 0,
            movies: true,
            stand_animation: true,
            cg_animation: true,
            confirm: [true; 9],
            right_click: 0,
            volume: [100, 65, 85, 100, 90, 85, 90, 85, 85, 90],
            audible: [true; 10],
            stop_voice: false,
        }
    }
}
/// Silky registers the message presenter as a 15 ms application task. The
/// scheduler samples its millisecond clock again after each callback and only
/// dispatches when that timestamp plus the interval is strictly in the past.
#[derive(Default)]
pub(crate) struct MessageClock {
    last_poll: Option<u64>,
    next_glyph: u64,
    pending_advance: Option<(u64, u64)>,
    live: Option<LiveMessageTasks>,
}

struct LiveMessageTasks {
    emote_finished: u64,
    next_tick_ms: u64,
    task_redraw: bool,
    redraw: bool,
}

impl MessageClock {
    /// Silky serially visits the 15 ms presenter/sprite tasks and the 16 ms
    /// E-mote task, then draws if a task changed the scene. The first
    /// eligible integer millisecond is one past each registered interval.
    pub(super) fn begin_live_tasks(
        &mut self, now: u64, active: bool, emote: bool, animated_speaker: bool,
    ) -> Option<bool> {
        if !active {
            self.live = None;
            return None;
        }
        let first = self.live.as_ref().is_none_or(|tasks| now < tasks.emote_finished);
        if first {
            self.last_poll = Some(now);
        }
        let message_due = self.polling(now);
        let message_finished = self.last_poll.unwrap_or(now);
        let tasks = self.live.get_or_insert(LiveMessageTasks {
            emote_finished: now, next_tick_ms: now, task_redraw: true, redraw: true,
        });
        let emote_due = emote && (first || now.saturating_sub(tasks.emote_finished) > 16);
        if emote_due {
            tasks.emote_finished = now;
        }
        tasks.next_tick_ms = message_finished.saturating_add(16);
        if emote {
            tasks.next_tick_ms = tasks.next_tick_ms.min(tasks.emote_finished.saturating_add(17));
        }
        tasks.task_redraw = first || emote_due || message_due && animated_speaker;
        // Retain presentation while frame/resource preparation is unfinished.
        tasks.redraw = true;
        emote.then_some(emote_due)
    }

    pub(super) fn finish_live_tasks(&mut self, scene_changed: bool) {
        if let Some(tasks) = &mut self.live {
            tasks.redraw = tasks.task_redraw || scene_changed;
        }
    }

    pub(super) fn frame_schedule(&self) -> Option<crysirror_core::vm::FrameSchedule> {
        self.live.as_ref().map(|tasks| crysirror_core::vm::FrameSchedule {
            next_tick_ms: tasks.next_tick_ms, redraw: tasks.redraw,
        })
    }

    fn polling(&mut self, now: u64) -> bool {
        if self.last_poll.is_none_or(|last| now.saturating_sub(last) > 15) {
            self.last_poll = Some(now);
        }
        self.last_poll == Some(now)
    }

    pub(crate) fn reveal(&mut self, settings: &Settings, text: &str, shown: usize, now: u64) -> usize {
        if self.polling(now) || shown == 0 || !settings.progressive || settings.speed == 100 {
            settings.reveal(text, shown, now, &mut self.next_glyph)
        } else {
            shown
        }
    }

    pub(crate) fn cancel_advance(&mut self) {
        self.pending_advance = None;
    }

    pub(crate) fn advance(&mut self, entered: u64, now: u64, ready: bool) -> bool {
        if !ready {
            self.cancel_advance();
            return false;
        }
        if !self.polling(now) {
            return false;
        }
        // Completing the native presenter wakes the script. Its next message
        // is entered on a subsequent update even if the read deadline has passed.
        if let Some((page, first)) = self.pending_advance
            && page == entered && now > first
        {
            self.cancel_advance();
            return true;
        }
        self.pending_advance = Some((entered, now));
        false
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        self.effects < 3
            && self.right_click < 6
            && [self.speed, self.skip_speed, self.auto_speed]
                .into_iter()
                .chain(self.window_color)
                .chain(self.volume)
                .all(|v| v <= 100)
    }
    pub fn gain(&self, channel: usize, actor: usize) -> f32 {
        let bus = match channel {
            0 => 1,
            1 => 3,
            _ => 2,
        };
        // A mixed recording uses the voice bus, with no seventh actor slider.
        let speaker = (channel == 1 && actor < 6).then(|| 4 + actor);
        if !self.audible[0] || !self.audible[bus] || speaker.is_some_and(|i| !self.audible[i]) {
            return 0.;
        }
        // Silky multiplies the enabled controls before converting to DirectSound
        // hundredths of a decibel. An enabled slider at zero still has a -50 dB floor.
        let fraction = |index: usize| f32::from(self.volume[index]) / 100.;
        let mut level = 5000. * fraction(0) * fraction(bus);
        if let Some(speaker) = speaker {
            level *= fraction(speaker);
        }
        let hundredths_db = level.trunc() - 5000.;
        10_f32.powf(hundredths_db / 2000.)
    }
    pub fn effect_time(&self, elapsed: u64) -> u64 {
        match self.effects {
            1 => elapsed.saturating_mul(2),
            2 => u64::MAX,
            _ => elapsed,
        }
    }
    /// A voiced message is notified by its voice channel, independently of
    /// progressive text. AutoVoiceWait also applies the CP932 read deadline.
    /// An unvoiced message waits for its presenter and that deadline.
    pub(crate) fn auto_message_ready(
        &self, text: &str, elapsed_ms: u64, fully_visible: bool, page_voice_busy: Option<bool>,
    ) -> bool {
        match page_voice_busy {
            Some(true) => false,
            Some(false) => !self.auto_voice_wait || self.auto_read_due(text, elapsed_ms),
            None => fully_visible && self.auto_read_due(text, elapsed_ms),
        }
    }

    fn auto_read_due(&self, text: &str, elapsed_ms: u64) -> bool {
        // MES stores the message as CP932. A native line break occupies two
        // bytes and the timer counts pairs across the entire message buffer.
        let encoded = encoding_rs::SHIFT_JIS.encode(text).0;
        let units = (encoded.len() + text.bytes().filter(|&b| b == b'\n').count()) / 2;
        let speed = f32::from(self.auto_speed) / 100.;
        let ms_per_unit = ((1. - f64::from(speed)) * 250.) as u64;
        elapsed_ms > 500 + units as u64 * ms_per_unit
    }

    pub(crate) fn reveal(&self, text: &str, shown: usize, now: u64, next_glyph: &mut u64) -> usize {
        if !self.progressive || self.speed == 100 {
            return text.chars().count();
        }
        if shown != 0 && now < *next_glyph {
            return shown;
        }
        let Some(c) = text.chars().nth(shown) else { return shown };
        let interval = ((1. - f32::from(self.speed) / 100.) * 150.) as u64;
        let punctuation = self.punctuation && matches!(c, '。' | '、' | '・' | '　');
        // The native presenter rearms after publishing the character. A late
        // update does not spend its overshoot on the next character.
        *next_glyph = now.saturating_add(interval + if punctuation { 300 } else { 0 });
        shown + 1
    }
    pub fn change(&mut self, sound: bool, id: u32, percent: u8, pressed: bool) {
        let g = (id >> 8) as usize;
        let i = (id & 255) as usize;
        if sound {
            match (g, i) {
                (0..=3, 0) if pressed => self.audible[g] = !self.audible[g],
                (0..=3, 1) => self.volume[g] = percent,
                (4, 0..6) if pressed => self.audible[4 + i] = !self.audible[4 + i],
                (5, 0..6) => self.volume[4 + i] = percent,
                (7, 0) if pressed => self.stop_voice = !self.stop_voice,
                _ => {}
            }
            return;
        }
        match (g, i) {
            (0, 1) => self.speed = percent,
            (2, 1) => self.skip_speed = percent,
            (3, 1) => self.auto_speed = percent,
            (9, 0..4) => self.window_color[i] = percent,
            _ if !pressed => {}
            (0, 0) => self.progressive = !self.progressive,
            (1, 0) => self.punctuation = !self.punctuation,
            (2, 0) => {
                self.read_only_skip = !self.read_only_skip;
                if self.read_only_skip {
                    self.auto = false;
                }
            }
            (3, 0) => {
                self.auto = !self.auto;
                if self.auto {
                    self.read_only_skip = false;
                }
            }
            (4, 0) => self.continue_auto = !self.continue_auto,
            (5, 0) => self.continue_skip = !self.continue_skip,
            (6, 0) => self.choice_save = !self.choice_save,
            (7, 0) => self.help = !self.help,
            (8, 0) => self.window_locked = !self.window_locked,
            (10, 0..3) => self.effects = i as u8,
            (11, 0..9) => self.confirm[i] = !self.confirm[i],
            (12, 0..6) => self.right_click = i as u8,
            (13, 0) => self.stand_animation = !self.stand_animation,
            (14, 0) => self.cg_animation = !self.cg_animation,
            _ => {}
        }
    }
    pub fn reset_tab(&mut self, sound: bool) {
        let d = Self::default();
        if sound {
            self.volume = d.volume;
            self.audible = d.audible;
            self.stop_voice = d.stop_voice;
        } else {
            *self = Self {
                volume: self.volume,
                audible: self.audible,
                stop_voice: self.stop_voice,
                ..d
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_volume_sliders_compose_before_the_directsound_attenuation() {
        let mut s = Settings { volume: [100; 10], ..Settings::default() };
        for (level, expected) in [(0, 0.00316228), (25, 0.01333521), (50, 0.05623413),
            (75, 0.23713737), (100, 1.)] {
            s.volume[3] = level;
            assert!((s.gain(1, 0) - expected).abs() < 0.000001, "voice level {level}");
        }
        s.volume[0] = 50;
        s.volume[3] = 50;
        assert!((s.gain(1, 0) - 0.01333521).abs() < 0.000001);
        s.volume[4] = 50;
        // 12.5 percent of the native 5000 hundredth-dB range.
        assert!((s.gain(1, 0) - 10_f32.powf(-4375. / 2000.)).abs() < 0.000001);
        s.audible[4] = false;
        assert_eq!(s.gain(1, 0), 0.);
        assert!((s.gain(2, 0) - 0.05623413).abs() < 0.000001);
        s.audible[0] = false;
        assert_eq!(s.gain(0, 0), 0.);
        assert_eq!(s.gain(2, 0), 0.);
    }

    #[test]
    fn automatic_message_deadline_counts_encoded_pairs_independently_of_text_reveal() {
        let mut s = Settings::default();
        let message = "一二\n三ABｱ";
        // 6 double-byte / line-break bytes plus 三 (2), ASCII (2) and ｱ (1).
        // The native integer division drops the final unpaired byte.
        assert!(!s.auto_read_due(message, 1125));
        assert!(s.auto_read_due(message, 1126));
        s.speed = 100;
        s.progressive = false;
        assert!(!s.auto_read_due(message, 1125));
        s.auto_speed = 100;
        assert!(!s.auto_read_due(message, 500));
        assert!(s.auto_read_due(message, 501));
        s.auto_speed = 0;
        assert!(!s.auto_read_due("一二", 1000));
        assert!(s.auto_read_due("一二", 1001));
    }

    #[test]
    fn auto_read_routes_voiced_pages_to_sound_and_unvoiced_pages_to_the_presenter() {
        let mut settings = Settings { auto_speed: 0, ..Settings::default() };
        let text = "一二";
        assert!(!settings.auto_message_ready(text, 1000, true, Some(false)));
        assert!(settings.auto_message_ready(text, 1001, false, Some(false)));
        assert!(!settings.auto_message_ready(text, 1001, false, None));
        assert!(settings.auto_message_ready(text, 1001, true, None));
        settings.auto_voice_wait = false;
        assert!(settings.auto_message_ready(text, 100, false, Some(false)));
        assert!(!settings.auto_message_ready(text, 1001, true, Some(true)));
        assert!(!settings.auto_message_ready(text, 100, true, None));
    }

    #[test]
    fn message_reveal_uses_native_speed_and_punctuation_intervals() {
        let mut s = Settings::default();
        let two_updates = |settings: &Settings, text: &str, elapsed| {
            let mut next = 0;
            let shown = settings.reveal(text, 0, 0, &mut next);
            settings.reveal(text, shown, elapsed, &mut next)
        };
        for mark in ['。', '、', '・', '　'] {
            let line = format!("{mark}字");
            assert_eq!(two_updates(&s, &line, 374), 1);
            assert_eq!(two_updates(&s, &line, 375), 2);
        }
        assert_eq!(two_updates(&s, "！字", 74), 1);
        assert_eq!(two_updates(&s, "！字", 75), 2);
        s.punctuation = false;
        assert_eq!(two_updates(&s, "。字", 75), 2);
        s.speed = 100;
        assert_eq!(two_updates(&s, "。字", 0), 2);
    }

    #[test]
    fn a_late_message_update_rearms_from_the_actual_glyph_time() {
        let s = Settings::default();
        let mut next = 0;
        let mut shown = 0;
        for (now, expected) in [(0, 1), (400, 2), (401, 2), (474, 2), (475, 3)] {
            shown = s.reveal("あいうえ", shown, now, &mut next);
            assert_eq!(shown, expected);
        }
        assert_eq!(s.reveal("次頁", 0, 480, &mut next), 1);
        assert_eq!(next, 555);
    }

    #[test]
    fn message_completion_is_delivered_once_on_a_later_poll() {
        let mut clock = MessageClock::default();
        assert!(!clock.advance(5, 113, true));
        assert!(!clock.advance(5, 128, true));
        assert!(clock.advance(5, 129, true));
        assert!(!clock.advance(129, 145, true));
        assert!(!clock.advance(129, 153, false));
        assert!(!clock.advance(129, 162, true));
        clock.cancel_advance();
        assert!(!clock.advance(129, 180, true));
        assert!(!clock.advance(180, 196, true));
        assert!(clock.advance(180, 212, true));
    }

    #[test]
    fn message_task_rearms_from_its_last_poll_and_coalesces_late_calls() {
        let mut clock = MessageClock::default();
        let settings = Settings { speed: 99, ..Settings::default() };
        let mut shown = 0;
        // Crossing an absolute frame boundary does not make the task ready.
        // Both 16 and 17 ms host updates can deliver a character.
        for (now, expected) in [
            (7, 1), (17, 1), (22, 1), (23, 2), (39, 3), (56, 4),
            (400, 5), (401, 5), (415, 5), (416, 6),
        ] {
            shown = clock.reveal(&settings, "あいうえおかき", shown, now);
            assert_eq!(shown, expected);
        }
    }

    #[test]
    fn slow_text_uses_each_task_opportunity_without_accumulating_glyph_credit() {
        let mut clock = MessageClock::default();
        let settings = Settings { speed: 25, ..Settings::default() };
        let mut shown = 0;
        let mut published = Vec::new();
        // Millisecond offsets from a single native message task, replayed with synthetic text.
        for now in [0, 85, 116, 132, 148, 164, 180, 197, 213, 230, 246, 263, 279, 295, 314, 331, 347] {
            let count = clock.reveal(&settings, "abcd", shown, now);
            if count > shown {
                published.push(now);
            }
            shown = count;
        }
        assert_eq!(published, [0, 116, 230, 347]);
    }

    #[test]
    fn live_message_and_emote_tasks_rearm_independently_and_publish_on_change() {
        let mut clock = MessageClock::default();
        assert_eq!(clock.begin_live_tasks(100, true, true, false), Some(true));
        clock.finish_live_tasks(false);
        assert_eq!(clock.frame_schedule().unwrap().next_tick_ms, 116);
        assert!(clock.frame_schedule().unwrap().redraw);

        assert_eq!(clock.begin_live_tasks(116, true, true, false), Some(false));
        clock.finish_live_tasks(false);
        let next = clock.frame_schedule().unwrap();
        assert_eq!(next.next_tick_ms, 117);
        assert!(!next.redraw);
        clock.finish_live_tasks(true);
        assert!(clock.frame_schedule().unwrap().redraw);

        assert_eq!(clock.begin_live_tasks(117, true, true, false), Some(true));
        clock.finish_live_tasks(false);
        assert_eq!(clock.frame_schedule().unwrap().next_tick_ms, 132);
        assert!(clock.frame_schedule().unwrap().redraw);
        assert_eq!(clock.begin_live_tasks(132, true, true, true), Some(false));
        clock.finish_live_tasks(false);
        assert!(clock.frame_schedule().unwrap().redraw);

        // A long frame runs each due callback once. Returning from a panel
        // or restoring an earlier logical time reinitializes the live tasks.
        assert_eq!(clock.begin_live_tasks(970, true, true, false), Some(true));
        assert_eq!(clock.frame_schedule().unwrap().next_tick_ms, 986);
        assert_eq!(clock.begin_live_tasks(50, true, true, false), Some(true));
        assert_eq!(clock.frame_schedule().unwrap().next_tick_ms, 66);
        assert_eq!(clock.begin_live_tasks(51, false, true, false), None);
        assert!(clock.frame_schedule().is_none());
        assert_eq!(clock.begin_live_tasks(1000, true, false, false), None);
        assert_eq!(clock.begin_live_tasks(1016, true, false, false), None);
        clock.finish_live_tasks(false);
        let text_only = clock.frame_schedule().unwrap();
        assert_eq!(text_only.next_tick_ms, 1032);
        assert!(!text_only.redraw);
    }

    #[test]
    fn migrate_reading_settings() {
        let s: Settings =
            serde_json::from_str(r#"{"speed":75,"progressive":false,"read_only_skip":true}"#)
                .unwrap();
        assert!(s.valid() && s.stand_animation && s.confirm[8]);
        assert_eq!(s.speed, 75);
    }
    #[test]
    fn tabs_and_character_gain() {
        let mut s = Settings::default();
        s.change(true, 0x404, 0, true);
        assert_eq!(s.gain(1, 4), 0.);
        s.change(false, 0xd00, 0, true);
        s.reset_tab(true);
        assert!(!s.stand_animation && s.gain(1, 4) > 0.);
    }
}
