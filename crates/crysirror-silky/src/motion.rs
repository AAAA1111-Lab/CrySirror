//! First-menu entry and idle controller (preferred VA 0x493940..0x493d40).
use super::{profile::FACE_ATLAS, put};
use serde_json::{Value, json};
use std::sync::OnceLock;

const FRAME_MS: u64 = 16;

/// Silky's cover and E-mote opacity tasks count discrete effect updates.
/// On the original desktop player, 128 cover updates take about 2.13 seconds.
#[derive(Default)]
pub(crate) struct EffectClock {
    origin: Option<(u64, u32)>,
}

impl EffectClock {
    pub(crate) fn advance(&mut self, now: u64, step: u32, total: u32, skip: bool) -> u32 {
        if skip {
            self.origin = None;
            return total;
        }
        if step == 0 {
            self.origin = Some((now, 1));
        }
        let (start, first) = *self.origin.get_or_insert((now, step));
        if now < start {
            self.origin = Some((now, step));
            return step;
        }
        let elapsed_steps = now.saturating_sub(start).saturating_mul(60) / 1000;
        (u64::from(first).saturating_add(elapsed_steps).min(u64::from(total)) as u32).max(step)
    }
}

#[cfg(test)]
mod effect_clock_tests {
    use super::EffectClock;

    #[test]
    fn chapter_four_card_wipes_keep_their_duration_before_each_script_hold() {
        for hz in [60_u64, 144, 240] {
            let mut clock = EffectClock::default();
            let mut now = 0;
            for duration in std::iter::once(192).chain([128; 8]) {
                let start = now;
                let mut step = clock.advance(start, 0, duration, false);
                for draw in 1.. {
                    now = start + draw * 1000 / hz;
                    step = clock.advance(now, step, duration, false);
                    if step == duration { break; }
                }
                let elapsed = now - start;
                let expected = (u64::from(duration) - 1) * 1000 / 60;
                assert!((expected..=expected + 17).contains(&elapsed));
                now += 2300;
            }
            assert!((40800..41100).contains(&now));
        }
    }

    #[test]
    fn cover_and_model_opacity_follow_effect_time_across_redraw_schedules() {
        for hz in [30, 60, 120, 240] {
            let mut clock = EffectClock::default();
            let mut step = clock.advance(100, 0, 128, false);
            assert_eq!(step, 1);
            for i in 1..=hz {
                let now = 100 + i * 1000 / hz;
                step = clock.advance(now, step, 128, false);
                assert_eq!(clock.advance(now, step, 128, false), step);
            }
            assert_eq!(step, 61);
            assert_eq!(clock.advance(2100, step, 128, false), 121);
            assert_eq!(clock.advance(2217, 121, 128, false), 128);
            assert_eq!(clock.advance(9000, 0, 32, false), 1);
            assert_eq!(clock.advance(9000, 1, 32, true), 32);
            // A restored or resumed task starts sampling at its saved step.
            assert_eq!(clock.advance(30000, 12, 32, false), 12);
            assert_eq!(clock.advance(30100, 12, 32, false), 18);
        }
    }
}
const HOLD_MS: u64 = 5000;
const FACE_RECT: [u32; 4] = [602, 13, 447, 341];

pub fn button_y(elapsed: u64, id: usize) -> u32 {
    // All six layers have the same native motion, staggered by 100 ms.
    static POSITIONS: OnceLock<Vec<u32>> = OnceLock::new();
    let heights = POSITIONS.get_or_init(|| {
        let (mut y, mut v) = (720f32, -16f32);
        let mut heights = vec![720];
        loop {
            v += 0.98;
            y += v;
            if v > 0. && y >= 652. {
                y = 652.;
                v *= -0.5;
                if (v as i32) == 0 {
                    break;
                }
            }
            heights.push(y as u32);
        }
        heights
    });
    let step = elapsed.saturating_sub(100 * id as u64) / FRAME_MS;
    heights
        .get(step.min(heights.len() as u64) as usize)
        .copied()
        .unwrap_or(652)
}

fn face(id: u32, pose: u32, atlas: [u32; 2]) -> Value {
    let [_, _, w, h] = FACE_RECT;
    let (x, y) = (pose % 3 * w, pose / 3 * h);
    put(
        id,
        FACE_RECT,
        json!({"kind":"image","asset":FACE_ATLAS}),
        Some([
            x as f32 / atlas[0] as f32,
            y as f32 / atlas[1] as f32,
            (x + w) as f32 / atlas[0] as f32,
            (y + h) as f32 / atlas[1] as f32,
        ]),
    )
}

#[derive(Default)]
pub struct Expressions {
    pub current: u32,
    held_since: u64,
    transition: Option<(u32, u64, u8)>,
}
impl Expressions {
    pub fn retire(&mut self, layers: &mut Vec<Value>) {
        // The initial face is baked into the title background. Layer 8 is
        // created only after the first crossfade, layer 9 only during one.
        if self.held_since != 0 {
            layers.push(json!({"op":"remove","id":8}));
        }
        if self.transition.is_some() {
            layers.push(json!({"op":"remove","id":9}));
        }
        *self = Self::default();
    }

    pub fn sample(&mut self, elapsed: u64, atlas: [u32; 2], layers: &mut Vec<Value>) {
        if let Some((pose, start, last)) = self.transition {
            let alpha = ((elapsed.saturating_sub(start) / FRAME_MS).min(16) * 16).min(255) as u8;
            if alpha == 255 {
                layers.push(face(8, pose, atlas));
                layers.push(json!({"op":"remove","id":9}));
                self.current = pose;
                self.held_since = elapsed;
                self.transition = None;
            } else if alpha != last {
                layers.push(json!({"op":"set_opacity","id":9,"opacity":alpha}));
                self.transition = Some((pose, start, alpha));
            }
        } else if elapsed.saturating_sub(self.held_since) >= HOLD_MS {
            // Original draw chooses among 0,1,2,4, excluding the displayed cell.
            let pose = [0, 1, 2, 4]
                .into_iter()
                .filter(|&p| p != self.current)
                .nth(fastrand::usize(..3))
                .expect("three alternative title poses");
            layers.push(face(9, pose, atlas));
            layers.push(json!({"op":"set_opacity","id":9,"opacity":0}));
            self.transition = Some((pose, elapsed, 0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_return_removes_only_live_expression_layers() {
        for (times, expected) in [
            (vec![], vec![]),
            (vec![5000], vec![9]),
            (vec![5000, 5256], vec![8]),
            (vec![5000, 5256, 10256], vec![8, 9]),
        ] {
            let mut idle = Expressions::default();
            for time in times {
                idle.sample(time, [1480, 920], &mut Vec::new());
            }
            let mut ops = Vec::new();
            idle.retire(&mut ops);
            idle.retire(&mut ops);
            assert_eq!(ops, expected.into_iter().map(|id| json!({"op":"remove","id":id})).collect::<Vec<_>>());
        }
    }

    #[test]
    fn six_entries_settle_and_idle_changes_only_after_hold() {
        assert_eq!(button_y(0, 0), 720);
        assert!(button_y(48, 0) < 720);
        assert_eq!(button_y(48, 1), 720);
        assert!((0..6).all(|id| button_y(2500, id) == 652));
        let mut idle = Expressions::default();
        let mut layers = Vec::new();
        idle.sample(4999, [1480, 920], &mut layers);
        assert!(layers.is_empty());
        idle.sample(5000, [1480, 920], &mut layers);
        assert_eq!(layers.len(), 2);
        layers.clear();
        idle.sample(5128, [1480, 920], &mut layers);
        assert_eq!(layers[0]["opacity"], 128);
        idle.sample(5256, [1480, 920], &mut layers);
        assert!([1, 2, 4].contains(&idle.current));
        assert_eq!(layers.last().unwrap()["op"], "remove");
    }
}
