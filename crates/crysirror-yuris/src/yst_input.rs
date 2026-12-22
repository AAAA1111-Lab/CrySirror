// SPDX-License-Identifier: MPL-2.0
//! Owner-admitted live input for standalone YST system variables.
use crysirror_core::service::{
    ControllerAxis, ControllerButton, InputFrame, InputSourcesFrame, buttons, extended_keys,
};

const KEY_MASKS: [u64; 8] = [
    buttons::ENTER,
    buttons::SPACE,
    buttons::KEY_Z,
    buttons::UP,
    buttons::DOWN,
    buttons::LEFT,
    buttons::RIGHT,
    buttons::CTRL,
];
const KEY_X: usize = KEY_MASKS.len();

#[derive(Clone, Copy, Default)]
struct Counter {
    held: bool,
    pressed: bool,
    value: i32,
}
impl Counter {
    fn observe(&mut self, held: bool, edge: bool) {
        self.pressed |= edge || (held && !self.held);
        self.held = held;
    }
    fn advance(&mut self) {
        self.value = if self.pressed {
            1
        } else if self.held {
            self.value.max(0).saturating_add(1)
        } else if self.value > 0 {
            -1
        } else {
            // Official YST input counters count negative frame age while up.
            // A neutral tick is negative even before the first physical press.
            self.value.saturating_sub(1)
        };
        self.pressed = false;
    }
}

#[derive(Default)]
pub(super) struct Controls {
    keys: [Counter; 9],
    /// `_INP(code)` counters by Windows virtual-key code (mouse 1, 2, 4).
    codes: Vec<Counter>,
    pads: Vec<(u32, [Counter; 21])>,
    last_key: i32,
    available: bool,
}

impl Controls {
    pub fn observe(
        &mut self,
        fallback: InputFrame,
        source: Option<&InputSourcesFrame>,
        keyboard: bool,
        controller: bool,
        consumed: bool,
    ) {
        let (keys, extra) = source.map_or((fallback, 0), |s| (s.keyboard_pointer, s.extended_keys));
        let keyboard = keyboard && !consumed;
        if keyboard && keys.buttons_pressed != 0 {
            // This boxed profile receives owner-admitted normalized keys, not
            // an ambient system key logger. Preserve the represented VK code.
            if let Some(code) = (8..=0x7b).find(|&code| {
                buttons::windows_virtual_key(code)
                    .is_some_and(|mask| keys.buttons_pressed & mask != 0)
            }) {
                self.last_key = code as i32;
            }
        }
        for (i, mask) in KEY_MASKS.into_iter().enumerate() {
            self.keys[i].observe(
                keyboard && keys.buttons_down & mask != 0,
                keyboard && keys.buttons_pressed & mask != 0,
            );
        }
        self.keys[KEY_X].observe(keyboard && extra & extended_keys::KEY_X != 0, false);
        if self.codes.is_empty() {
            self.codes = vec![Counter::default(); 256];
        }
        for (code, counter) in self.codes.iter_mut().enumerate() {
            let held = match buttons::windows_virtual_key(code as u32) {
                Some(mask) => keyboard && keys.buttons_down & mask != 0,
                None => code == 0x58 && keyboard && extra & extended_keys::KEY_X != 0,
            };
            let edge = buttons::windows_virtual_key(code as u32)
                .is_some_and(|mask| keyboard && keys.buttons_pressed & mask != 0);
            counter.observe(held, edge);
        }
        if consumed {
            self.keys.iter_mut().for_each(|k| k.pressed = false);
            self.codes.iter_mut().for_each(|k| k.pressed = false);
        }
        self.available = source.is_some();
        let Some(s) = source else {
            self.pads.clear();
            return;
        };
        let mut next = Vec::with_capacity(s.controllers.len());
        for device in &s.controllers {
            let mut counters = self
                .pads
                .iter()
                .find(|p| p.0 == device.id)
                .map_or([Counter::default(); 21], |p| p.1);
            let axis = &device.axes;
            let buttons = &device.buttons;
            let mut down = [false; 21];
            for (i, pressure) in buttons.iter().enumerate() {
                down[i] = *pressure >= 0.5;
            }
            down[17] = down[ControllerButton::DpadUp as usize]
                || axis[ControllerAxis::LeftY as usize] > 0.5;
            down[18] = down[ControllerButton::DpadDown as usize]
                || axis[ControllerAxis::LeftY as usize] < -0.5;
            down[19] = down[ControllerButton::DpadLeft as usize]
                || axis[ControllerAxis::LeftX as usize] < -0.5;
            down[20] = down[ControllerButton::DpadRight as usize]
                || axis[ControllerAxis::LeftX as usize] > 0.5;
            for (c, down) in counters.iter_mut().zip(down) {
                c.observe(controller && !consumed && down, false);
                if consumed {
                    c.pressed = false;
                }
            }
            next.push((device.id, counters));
        }
        self.pads = next;
    }

    pub fn advance(&mut self) {
        self.keys.iter_mut().for_each(Counter::advance);
        self.codes.iter_mut().for_each(Counter::advance);
        for (_, counters) in &mut self.pads {
            counters.iter_mut().for_each(Counter::advance);
        }
    }

    pub fn last_key(&self) -> i32 {
        self.last_key
    }
    /// `_INP(code)`: the same press counter as `_KEY_*`, by key code.
    pub fn code(&self, code: i64) -> Option<i32> {
        let code = usize::try_from(code).ok().filter(|c| *c < 256)?;
        Some(self.codes.get(code).map_or(0, |c| c.value))
    }
    pub fn key(&self, name: &str) -> Option<i32> {
        let i = match name {
            "_KEY_ENTER" => 0,
            "_KEY_SPACE" => 1,
            "_KEY_Z" => 2,
            "_KEY_UP" => 3,
            "_KEY_DOWN" => 4,
            "_KEY_LEFT" => 5,
            "_KEY_RIGHT" => 6,
            "_KEY_CTRL" => 7,
            "_KEY_X" => KEY_X,
            _ => return None,
        };
        Some(self.keys[i].value)
    }

    /// YST's numbered pad selector uses admitted device order. Button slots
    /// use CrySirror's normalized physical-controller order, not a guessed
    /// historic DirectInput driver-specific remapping.
    pub fn pad(&self, device: i64, slot: usize) -> Option<i32> {
        if !self.available || !(0..16).contains(&device) || slot >= 21 {
            return None;
        }
        Some(
            self.pads
                .get(device as usize)
                .map_or(0, |p| p.1[slot].value),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_edge_between_script_frames_is_consumed_only_once() {
        let mut c = Controls::default();
        c.advance();
        assert_eq!(c.key("_KEY_Z"), Some(-1));
        c.observe(
            InputFrame {
                buttons_pressed: buttons::KEY_Z,
                ..Default::default()
            },
            None,
            true,
            false,
            false,
        );
        c.observe(InputFrame::default(), None, true, false, false);
        c.advance();
        assert_eq!(c.key("_KEY_Z"), Some(1));
        c.advance();
        assert_eq!(c.key("_KEY_Z"), Some(-1));
        c.advance();
        assert_eq!(c.key("_KEY_Z"), Some(-2));
    }
}
