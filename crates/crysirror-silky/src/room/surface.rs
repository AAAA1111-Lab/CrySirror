//! Surface 6 and the first free native task group used by the room library.
use super::{CANVAS, ClientStorage, Result, Value, read};
use anyhow::{bail, ensure};
use crysirror_core::{
    image_processing::RgbaImage,
    path::{Mount, VfsPath},
    state::ClientId,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RuleTween {
    pub rule: u8,
    steps: u32,
    step: u32,
    phase: f32,
}

impl RuleTween {
    fn new(rule: u8, steps: u32) -> Self {
        Self {
            rule,
            steps,
            step: 0,
            phase: 0.0,
        }
    }

    pub fn advance(&mut self, skip: bool) {
        if skip {
            self.step = self.steps;
            self.phase = 512.0;
        } else if self.step < self.steps {
            self.step += 1;
            // Native 0x4ccf40 accumulates the floating increment. The blitter
            // truncates once per draw, before subtracting the encoded rule byte.
            self.phase += 512.0 / (self.steps - 1) as f32;
        }
    }

    pub fn offset(self) -> u32 {
        self.phase.trunc().min(512.0) as u32
    }
    pub fn done(self) -> bool {
        self.step == self.steps
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub(super) enum SurfaceTask {
    #[default]
    Empty,
    Editing,
    Visible,
    Rule(u8),
    Timed(RuleTween),
    Allocated(RuleTween),
    Attached(RuleTween),
    Running(RuleTween),
    Released,
}

impl SurfaceTask {
    pub(super) fn command(&mut self, args: &[Value]) -> Result<Option<Value>> {
        use SurfaceTask::*;
        use Value::Int;
        let mut result = None;
        *self = match (*self, args) {
            (Empty, [Int(6), Int(16)]) => Editing,
            (Editing, [Int(1), Int(6), Int(18)]) => Visible,
            (Visible, [Int(0), Int(1), Int(n @ 0..=99), Int(6), Int(24)]) => Rule(*n as u8),
            (Rule(n), [Int(steps), Int(6), Int(17)]) if *steps >= 2 => {
                Timed(RuleTween::new(n, *steps as u32))
            }
            (Timed(t), [Int(25)]) => {
                result = Some(Int(0));
                Allocated(t)
            }
            (Allocated(t), [Int(6), Int(0), Int(26)]) => Attached(t),
            (Attached(t), [Int(1), Int(0), Int(27)]) => Running(t),
            (Running(t), [Int(0), Int(28)]) if t.done() => Released,
            (Released, [Int(6), Int(11)]) => Empty,
            _ => bail!("unsupported surface task {self:?} with arguments {args:?}"),
        };
        Ok(result)
    }
}

pub(crate) fn read_rule(
    storage: &dyn ClientStorage,
    client: ClientId,
    rule: u8,
    incoming: &str,
) -> Result<Arc<RgbaImage>> {
    // Replacing alpha with the rule agrees with the native upper bound only
    // for an opaque source. Both pans use full-canvas, three-channel AKBs.
    let source = storage.open_asset(&VfsPath::new(Mount::Asset, incoming)?)?;
    let mut head = [0u8; 32];
    crysirror_resource::read_exact_at(source.as_ref(), 0, &mut head)?;
    let [width, height] = CANVAS;
    ensure!(
        &head[..4] == b"AKB "
            && head[11] & 0x40 != 0
            && u16::from_le_bytes([head[4], head[5]]) as u32 == width
            && u16::from_le_bytes([head[6], head[7]]) as u32 == height
            && head[16..24] == [0; 8]
            && head[24..28] == width.to_le_bytes()
            && head[28..32] == height.to_le_bytes(),
        "unsupported non-opaque or partial surface {incoming}"
    );
    let count = CANVAS[0] * CANVAS[1];
    let path = format!("silky/data/{rule:02}.BIN");
    let bytes = read(storage, &path, u64::from(count))?;
    ensure!(
        bytes.len() == count as usize,
        "invalid dimensions for surface rule {path}"
    );
    let mut rgba = Vec::with_capacity(bytes.len() * 4);
    for byte in bytes {
        rgba.extend_from_slice(&[byte, byte, byte, 255]);
    }
    Ok(Arc::new(RgbaImage::new(client, CANVAS, rgba.into())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_wait_advances_the_native_byte_threshold() {
        let mut t = RuleTween::new(19, 16);
        for expected in [
            34, 68, 102, 136, 170, 204, 238, 273, 307, 341, 375, 409, 443, 477, 512, 512,
        ] {
            t.advance(false);
            assert_eq!(t.offset(), expected);
        }
        assert!(t.done());
        let mut skipped = RuleTween::new(19, 16);
        skipped.advance(true);
        assert!(skipped.done());
        assert_eq!(skipped.offset(), t.offset());
    }
}
