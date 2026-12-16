// SPDX-License-Identifier: MPL-2.0
//! Source-aware input for the adopted Naughty Dog adapter on Switch. The
//! other console players keep the existing keyboard/navigation translation.
use crysirror_core::service::{ControllerAxis as Axis, ControllerButton as Button, ControllerInputSample};

/// libnx's HidNpadButton_Plus and JOYSTICK_MIN/MAX, respectively. No
/// synthetic D-pad state, axis rescaling to diagonals, or guessed deadzone.
pub(crate) const PLUS: u64 = 1 << 10;
const LIMIT: i32 = 0x7fff;

pub(crate) fn sample(connected: bool, raw_buttons: u64, sticks: [i32; 4]) -> Option<ControllerInputSample> {
    if !connected {
        return None;
    }
    let mut pad = ControllerInputSample::default();
    pad.buttons[Button::Start as usize] = if raw_buttons & PLUS != 0 { 1.0 } else { 0.0 };
    for (axis, value) in [Axis::LeftX, Axis::LeftY, Axis::RightX, Axis::RightY].into_iter().zip(sticks) {
        pad.axes[axis as usize] = value.clamp(-LIMIT, LIMIT) as f32 / LIMIT as f32;
    }
    Some(pad)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plus_is_start_and_releases_while_other_buttons_keep_their_legacy_path() {
        let first = sample(true, PLUS | 3, [0; 4]).unwrap();
        assert_eq!(first.buttons[Button::Start as usize], 1.0);
        assert_eq!(first.buttons.iter().filter(|&&v| v != 0.0).count(), 1);
        assert_eq!(sample(true, PLUS, [0; 4]).unwrap(), first);
        assert_eq!(sample(true, 3, [0; 4]).unwrap().buttons, [0.0; 17]);
    }
    #[test]
    fn both_raw_sticks_remain_independent_and_disconnect_clears_sample() {
        let sample0 = sample(true, 0, [-32767, 16384, 8192, -4096]).unwrap();
        assert_eq!(sample0.axes[Axis::LeftX as usize], -1.0);
        assert_eq!(sample0.axes[Axis::LeftY as usize], 16384.0 / 32767.0);
        assert_eq!(sample0.axes[Axis::RightX as usize], 8192.0 / 32767.0);
        assert_eq!(sample0.axes[Axis::RightY as usize], -4096.0 / 32767.0);
        assert_eq!(&sample0.axes[4..], &[0.0; 4]);
        assert_eq!(&sample(true, 0, [i32::MAX, i32::MIN, 0, 0]).unwrap().axes[..2], &[1.0, -1.0]);
        assert!(sample(false, PLUS, [16384; 4]).is_none());
    }
}
