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
    pub continue_auto: bool,
    pub continue_skip: bool,
    pub choice_save: bool,
    pub help: bool,
    pub window_locked: bool,
    pub window_color: [u8; 4],
    pub effects: u8,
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
            continue_auto: true,
            continue_skip: true,
            choice_save: true,
            help: true,
            window_locked: true,
            window_color: [0, 0, 0, 40],
            effects: 0,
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
        let gain = |i: usize| {
            if self.audible[i] {
                f32::from(self.volume[i]) / 100.
            } else {
                0.
            }
        };
        gain(0)
            * match channel {
                0 => gain(1),
                1 => gain(3) * gain(4 + actor.min(5)),
                _ => gain(2),
            }
    }
    pub fn effect_time(&self, elapsed: u64) -> u64 {
        match self.effects {
            1 => elapsed.saturating_mul(2),
            2 => u64::MAX,
            _ => elapsed,
        }
    }
    pub fn visible(&self, text: &str, elapsed: u64) -> usize {
        if !self.progressive {
            return text.chars().count();
        }
        let interval = 1 + u64::from(100 - self.speed) / 2;
        let mut next = 0;
        let mut count = 0;
        for c in text.chars() {
            if next > elapsed {
                break;
            }
            count += 1;
            next += interval;
            if self.punctuation && matches!(c, '、' | '。' | '！' | '？' | '，' | '!' | '?') {
                next += interval * 4;
            }
        }
        count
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
