// SPDX-License-Identifier: MPL-2.0
//! RIFF/AVI 1.0 writer for one uncompressed 32-bit DIB video stream, laid
//! out as Video for Windows' AVIFile writes a `comptypeDIB` stream: `hdrl`
//! (`avih`, one `strl` with `strh`, `strf` and an optional `strn`), the
//! `movi` list of `00db` chunks and an `idx1` index. Frame numbers are the
//! stream positions; skipped positions are recorded as empty chunks.
use anyhow::{Result, ensure};

/// Maximum bytes held before the file is written in one piece.
pub const MAX_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct DibAviWriter {
    width: u32,
    height: u32,
    rate: u32,
    name: Option<String>,
    /// (position, bottom-up BGRA rows) of each recorded frame.
    frames: Vec<(u32, Vec<u8>)>,
    bytes: usize,
}

impl DibAviWriter {
    /// A stream of `width`x`height` frames at `rate` frames per second
    /// (`dwScale` 1, `dwRate` rate).
    pub fn new(width: u32, height: u32, rate: u32, name: Option<String>) -> Result<Self> {
        ensure!(width > 0 && height > 0 && width <= 16384 && height <= 16384, "AVI frame size");
        ensure!(rate > 0 && rate <= 1_000_000, "AVI frame rate");
        Ok(Self { width, height, rate, name, frames: Vec::new(), bytes: 0 })
    }
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }
    /// Store the frame at stream `position`; `bgra` is bottom-up.
    pub fn push(&mut self, position: u32, bgra: Vec<u8>) -> Result<()> {
        ensure!(bgra.len() == (self.width * self.height * 4) as usize, "AVI frame data size");
        ensure!(self.frames.last().is_none_or(|(p, _)| *p < position), "AVI positions must increase");
        // Each skipped position still occupies a chunk header and an idx1
        // entry. Reject huge sparse positions before iterating or allocating.
        let file_cost = self.bytes as u64 + bgra.len() as u64
            + (u64::from(position) + 1) * 24;
        ensure!(file_cost <= MAX_BYTES as u64, "AVI recording exceeds its {MAX_BYTES}-byte budget");
        self.bytes += bgra.len();
        self.frames.push((position, bgra));
        Ok(())
    }
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// The complete file.
    pub fn finish(&self) -> Vec<u8> {
        let frame_bytes = self.width * self.height * 4;
        let length = self.frames.last().map_or(0, |(p, _)| p + 1);
        let fourcc = |out: &mut Vec<u8>, f: &[u8; 4]| out.extend_from_slice(f);
        let u32le = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        let mut strl = Vec::new();
        fourcc(&mut strl, b"strl");
        // strh
        fourcc(&mut strl, b"strh");
        u32le(&mut strl, 56);
        fourcc(&mut strl, b"vids");
        fourcc(&mut strl, b"DIB ");
        for v in [0u32, 0, 0, 1, self.rate, 0, length, frame_bytes, u32::MAX, 0] {
            u32le(&mut strl, v);
        }
        for v in [0i16, 0, self.width as i16, self.height as i16] {
            strl.extend_from_slice(&v.to_le_bytes());
        }
        // strf: BITMAPINFOHEADER, 32-bit BI_RGB, biSizeImage 0.
        fourcc(&mut strl, b"strf");
        u32le(&mut strl, 40);
        for v in [40u32, self.width, self.height] {
            u32le(&mut strl, v);
        }
        strl.extend_from_slice(&1u16.to_le_bytes());
        strl.extend_from_slice(&32u16.to_le_bytes());
        for _ in 0..6 {
            u32le(&mut strl, 0);
        }
        if let Some(name) = &self.name {
            let mut text = name.as_bytes().to_vec();
            text.push(0);
            if text.len() % 2 == 1 {
                text.push(0);
            }
            fourcc(&mut strl, b"strn");
            u32le(&mut strl, text.len() as u32);
            strl.extend_from_slice(&text);
        }
        let mut hdrl = Vec::new();
        fourcc(&mut hdrl, b"hdrl");
        fourcc(&mut hdrl, b"avih");
        u32le(&mut hdrl, 56);
        let usec = (1_000_000u64 / u64::from(self.rate.max(1))) as u32;
        let bps = frame_bytes.saturating_mul(self.rate);
        // AVIF_HASINDEX
        for v in [usec, bps, 0, 0x10, length, 0, 1, frame_bytes, self.width, self.height, 0, 0, 0, 0] {
            u32le(&mut hdrl, v);
        }
        fourcc(&mut hdrl, b"LIST");
        u32le(&mut hdrl, strl.len() as u32);
        hdrl.extend_from_slice(&strl);

        let mut movi = Vec::new();
        let mut index = Vec::new();
        fourcc(&mut movi, b"movi");
        let mut frames = self.frames.iter().peekable();
        for position in 0..length {
            let data: &[u8] = match frames.peek() {
                Some((p, data)) if *p == position => {
                    frames.next();
                    data
                }
                _ => &[],
            };
            fourcc(&mut index, b"00db");
            u32le(&mut index, if data.is_empty() { 0 } else { 0x10 });
            // Offsets count from the `movi` FOURCC.
            u32le(&mut index, movi.len() as u32);
            u32le(&mut index, data.len() as u32);
            fourcc(&mut movi, b"00db");
            u32le(&mut movi, data.len() as u32);
            movi.extend_from_slice(data);
        }
        let mut riff = Vec::with_capacity(movi.len() + hdrl.len() + index.len() + 64);
        fourcc(&mut riff, b"AVI ");
        fourcc(&mut riff, b"LIST");
        u32le(&mut riff, hdrl.len() as u32);
        riff.extend_from_slice(&hdrl);
        fourcc(&mut riff, b"LIST");
        u32le(&mut riff, movi.len() as u32);
        riff.extend_from_slice(&movi);
        fourcc(&mut riff, b"idx1");
        u32le(&mut riff, index.len() as u32);
        riff.extend_from_slice(&index);
        let mut out = Vec::with_capacity(riff.len() + 8);
        fourcc(&mut out, b"RIFF");
        u32le(&mut out, riff.len() as u32);
        out.extend_from_slice(&riff);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_a_parseable_dib_stream_with_gaps_as_empty_chunks() {
        let mut w = DibAviWriter::new(2, 2, 30, Some("KIRIKIRI".into())).unwrap();
        assert!(DibAviWriter::new(2, 2, 0, None).is_err());
        assert!(w.push(u32::MAX, vec![1; 16]).is_err());
        w.push(0, vec![1; 16]).unwrap();
        w.push(2, vec![2; 16]).unwrap();
        assert!(w.push(2, vec![3; 16]).is_err());
        let bytes = w.finish();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize, bytes.len() - 8);
        let movie = crate::avi::AviMovie::parse(&bytes).unwrap();
        assert_eq!(movie.video_codec, None, "BI_RGB has no compression FOURCC");
        assert_eq!(movie.video_frames.len(), 3);
        assert_eq!(movie.video_frames[0], vec![1; 16]);
        assert!(movie.video_frames[1].is_empty());
        assert_eq!(movie.micro_sec_per_frame, 33333);
    }
}
