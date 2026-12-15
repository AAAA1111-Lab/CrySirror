//! First-menu entry and idle controller (preferred VA 0x493940..0x493d40).
use super::{profile::FACE_ATLAS, put};
use serde_json::{Value, json};
use std::sync::OnceLock;

const FRAME_MS: u64 = 16;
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
