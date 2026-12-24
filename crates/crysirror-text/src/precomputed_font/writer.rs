// SPDX-License-Identifier: MPL-2.0
//! TFT v1 writer following wamsoft/tftSave 124c0c0862e1a0936532b701acd4851c74182a31.
use anyhow::{Result, ensure};

/// Streaming glyph payloads keep the uncompressed working set to one glyph.
pub struct Writer {
    data: Vec<u8>,
    index: Vec<(u16, u32, [u16; 2], [i16; 5])>,
    decoded: usize,
}
impl Default for Writer {
    fn default() -> Self {
        let mut data = b"TVP pre-rendered font\x1a\x01\x02".to_vec();
        data.resize(36, 0);
        Self {
            data,
            index: Vec::new(),
            decoded: 0,
        }
    }
}
impl Writer {
    /// Ascending BMP scalar, bitmap size, native X/Y origin, X/Y advance,
    /// logical advance, and row-major 0..=64 coverage.
    pub fn push(
        &mut self,
        code: u16,
        size: [u16; 2],
        metrics: [i16; 5],
        coverage: &[u8],
    ) -> Result<()> {
        ensure!(
            char::from_u32(code.into()).is_some() && self.index.last().is_none_or(|g| g.0 < code),
            "TFT scalar order"
        );
        ensure!(
            coverage.len() == usize::from(size[0]) * usize::from(size[1])
                && coverage.len() <= 4 * 1024 * 1024
                && self.decoded + coverage.len() <= super::MAX_PRECOMPUTED_COVERAGE,
            "TFT coverage limit"
        );
        ensure!(coverage.iter().all(|&v| v <= 64), "TFT alpha outside 0..64");
        let pos = self.data.len();
        for run in coverage.chunk_by(|a, b| a == b) {
            self.data.push(run[0]);
            let mut n = run.len() - 1;
            if n == 1 {
                self.data.push(run[0]);
            } else {
                while n > 0 {
                    let chunk = n.min(190);
                    self.data.push(64 + chunk as u8);
                    n -= chunk;
                }
            }
        }
        if self.data.len() > 32 * 1024 * 1024 {
            self.data.truncate(pos);
            anyhow::bail!("TFT byte limit");
        }
        self.index.push((code, pos as u32, size, metrics));
        self.decoded += coverage.len();
        Ok(())
    }
    /// Emit character and glyph indexes after the compressed data.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        ensure!(!self.index.is_empty(), "empty TFT");
        let buf = &mut self.data;
        buf[24..28].copy_from_slice(&(self.index.len() as u32).to_le_bytes());
        fn align(buf: &mut Vec<u8>, at: usize) {
            buf.resize(buf.len() + 4 - buf.len() % 4, 0);
            let start = buf.len() as u32;
            buf[at..at + 4].copy_from_slice(&start.to_le_bytes());
        }
        align(buf, 28);
        for g in &self.index {
            buf.extend(g.0.to_le_bytes());
        }
        align(buf, 32);
        ensure!(
            buf.len() + self.index.len() * 20 <= 32 * 1024 * 1024,
            "TFT byte limit"
        );
        for (_, pos, size, metrics) in self.index {
            buf.extend(pos.to_le_bytes());
            for n in size {
                buf.extend(n.to_le_bytes());
            }
            for n in metrics {
                buf.extend(n.to_le_bytes());
            }
            buf.extend([0, 0]);
        }
        Ok(self.data)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tft_long_runs_and_empty_glyphs() -> Result<()> {
        let mut w = Writer::default();
        w.push(32, [0, 0], [0, 0, 5, 0, 5], &[])?;
        assert!(w.push(32, [1, 1], [0; 5], &[64]).is_err());
        assert!(w.push(65, [1, 1], [0; 5], &[65]).is_err());
        let mut alpha = vec![64; 382];
        alpha.extend([0, 0]);
        w.push(65, [16, 24], [-1, 17, 16, 0, 15], &alpha)?;
        let font =
            crate::precomputed_font::PrecomputedFont::from_tft(&w.finish()?, 16, &|| Ok(()))?;
        assert_eq!(font.glyph(2)?.bearing, [-1, -17]);
        assert_eq!(font.coverage(2)?, alpha);
        assert!(font.coverage(1)?.is_empty());
        Ok(())
    }
}
