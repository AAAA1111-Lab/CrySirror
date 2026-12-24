// SPDX-License-Identifier: MPL-2.0
//! Bounded single-track AVI 1.0 recording. DIB stores bottom-up BGRA,
//! MJPEG and WMV3 store independent pictures. All preserve sparse frame
//! positions using empty chunks and index offsets relative to `movi`.
use crate::wmv_writer::IntraEncoder;
use anyhow::{Result, ensure};
use crysirror_image::ImageSurface;

#[derive(Clone, Copy, Debug)]
enum Format {
    Dib,
    Mjpeg(u8),
    Wmv3(IntraEncoder, u8),
}

/// Maximum size including headers, chunk padding and the index.
pub const MAX_BYTES: usize = 256 * 1024 * 1024;

/// Original name for callers recording uncompressed bitmaps.
pub type DibAviWriter = AviWriter;

#[derive(Clone, Debug)]
pub struct AviWriter {
    width: u32,
    height: u32,
    rate: u32,
    name: Option<String>,
    format: Format,
    frames: Vec<(u32, Vec<u8>)>,
    /// Fixed header and stored packet bytes including word padding.
    bytes: usize,
}

impl AviWriter {
    /// Uncompressed 32-bit DIB, one frame per tick at the specified rate.
    pub fn new(width: u32, height: u32, rate: u32, name: Option<String>) -> Result<Self> {
        ensure!(
            width > 0 && height > 0 && width <= 16384 && height <= 16384,
            "AVI frame size"
        );
        ensure!(rate > 0 && rate <= 1_000_000, "AVI frame rate");
        ensure!(
            name.as_ref().is_none_or(|s| s.len() <= 65535),
            "AVI stream name size"
        );
        // RIFF, hdrl (avih + strl), movi and idx1, before any samples.
        let bytes = 232
            + name
                .as_ref()
                .map_or(0, |s| 8 + (s.len() + 1).next_multiple_of(2));
        Ok(Self {
            width,
            height,
            rate,
            name,
            format: Format::Dib,
            frames: Vec::new(),
            bytes,
        })
    }
    /// Compressed Motion JPEG. Quality is in 1..=100.
    pub fn mjpeg(
        width: u32,
        height: u32,
        rate: u32,
        name: Option<String>,
        quality: u8,
    ) -> Result<Self> {
        ensure!((1..=100).contains(&quality), "AVI JPEG quality");
        crysirror_image::rgba_len(width, height)?;
        let mut w = Self::new(width, height, rate, name)?;
        w.format = Format::Mjpeg(quality);
        Ok(w)
    }
    /// Independently decodable VC-1 Main pictures with a WMV3 format header.
    pub fn wmv3(
        width: u32,
        height: u32,
        rate: u32,
        name: Option<String>,
        quality: u8,
    ) -> Result<Self> {
        let mut w = Self::new(width, height, rate, name)?;
        let encoder = IntraEncoder::wmv3([width, height], quality.into())?;
        w.format = Format::Wmv3(encoder, quality);
        w.bytes += 4; // sequence header in strf
        Ok(w)
    }
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }
    pub fn is_compressed(&self) -> bool {
        !matches!(self.format, Format::Dib)
    }
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
    /// Reject impossible sparse positions before scheduling compression.
    pub fn check_position(&self, position: u32) -> Result<()> {
        ensure!(
            self.frames.last().is_none_or(|(p, _)| *p < position),
            "AVI positions must increase"
        );
        let minimum = if self.is_compressed() {
            0
        } else {
            (self.width * self.height * 4) as usize
        };
        self.check_budget(position, minimum)
    }
    fn check_budget(&self, position: u32, packet: usize) -> Result<()> {
        let cost = self.bytes as u64 + packet as u64 + (u64::from(position) + 1) * 24;
        ensure!(
            cost <= MAX_BYTES as u64,
            "AVI recording exceeds its {MAX_BYTES}-byte budget"
        );
        Ok(())
    }
    /// Accept a bottom-up 32-bit BGRA bitmap.
    pub fn push(&mut self, position: u32, bgra: Vec<u8>) -> Result<()> {
        self.input(position, bgra, false)
    }
    /// Accept a top-down RGBA image within the shared image budget. Compressed formats drop alpha.
    pub fn push_rgba(&mut self, position: u32, rgba: Vec<u8>) -> Result<()> {
        self.input(position, rgba, true)
    }
    fn input(&mut self, position: u32, pixels: Vec<u8>, top_down: bool) -> Result<()> {
        self.check_position(position)?;
        ensure!(
            pixels.len() == (self.width * self.height * 4) as usize,
            "AVI frame data size"
        );
        let mut surface = ImageSurface {
            width: self.width,
            height: self.height,
            rgba: pixels,
        };
        if top_down != self.is_compressed() {
            surface.flip_rows()?;
            crysirror_image::swap_red_blue(&mut surface.rgba)?;
        }
        let data = match self.format {
            Format::Mjpeg(q) => crysirror_image::encode_jpeg(&surface, q)?,
            Format::Wmv3(encoder, _) => encoder.encode(&surface.rgba, position.into())?,
            Format::Dib => surface.rgba,
        };
        let padded = data.len().next_multiple_of(2);
        self.check_budget(position, padded)?;
        self.bytes += padded;
        self.frames.push((position, data));
        Ok(())
    }

    /// The complete file.
    pub fn finish(&self) -> Vec<u8> {
        let largest = self
            .frames
            .iter()
            .map(|(_, d)| d.len() as u32)
            .max()
            .unwrap_or(0);
        let (handler, chunk, bits, frame_bytes, quality, extra) = match self.format {
            Format::Dib => (
                b"DIB ",
                b"00db",
                32u16,
                self.width * self.height * 4,
                u32::MAX,
                None,
            ),
            Format::Mjpeg(q) => (b"MJPG", b"00dc", 24u16, largest, u32::from(q) * 100, None),
            Format::Wmv3(encoder, q) => (
                b"WMV3",
                b"00dc",
                24u16,
                largest,
                u32::from(q) * 100,
                Some(encoder.extra(self.rate, 0)),
            ),
        };
        let length = self.frames.last().map_or(0, |(p, _)| p + 1);
        let fourcc = |out: &mut Vec<u8>, f: &[u8; 4]| out.extend_from_slice(f);
        let u32le = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        let mut strl = Vec::new();
        fourcc(&mut strl, b"strl");
        // strh
        fourcc(&mut strl, b"strh");
        u32le(&mut strl, 56);
        fourcc(&mut strl, b"vids");
        fourcc(&mut strl, handler);
        for v in [0u32, 0, 0, 1, self.rate, 0, length, frame_bytes, quality, 0] {
            u32le(&mut strl, v);
        }
        for v in [0i16, 0, self.width as i16, self.height as i16] {
            strl.extend_from_slice(&v.to_le_bytes());
        }
        // strf: BITMAPINFOHEADER. BI_RGB uses zero compression and image size.
        fourcc(&mut strl, b"strf");
        let format_size = if extra.is_some() { 44 } else { 40 };
        u32le(&mut strl, format_size);
        for v in [format_size, self.width, self.height] {
            u32le(&mut strl, v);
        }
        strl.extend_from_slice(&1u16.to_le_bytes());
        strl.extend_from_slice(&bits.to_le_bytes());
        if self.is_compressed() {
            fourcc(&mut strl, handler);
            u32le(&mut strl, frame_bytes);
        } else {
            strl.extend([0; 8]);
        }
        for _ in 0..4 {
            u32le(&mut strl, 0);
        }
        if let Some(header) = extra {
            strl.extend(header);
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
        for v in [
            usec,
            bps,
            0,
            0x10,
            length,
            0,
            1,
            frame_bytes,
            self.width,
            self.height,
            0,
            0,
            0,
            0,
        ] {
            u32le(&mut hdrl, v);
        }
        fourcc(&mut hdrl, b"LIST");
        u32le(&mut hdrl, strl.len() as u32);
        hdrl.extend_from_slice(&strl);

        // Emit the index in a second pass without copying the movie data
        // into intermediate RIFF and movi buffers.
        let total = self.bytes + length as usize * 24;
        let mut out = Vec::with_capacity(total);
        fourcc(&mut out, b"RIFF");
        u32le(&mut out, (total - 8) as u32);
        fourcc(&mut out, b"AVI ");
        fourcc(&mut out, b"LIST");
        u32le(&mut out, hdrl.len() as u32);
        out.extend(hdrl);
        fourcc(&mut out, b"LIST");
        let movi_size = total - out.len() - 4 - (8 + length as usize * 16);
        u32le(&mut out, movi_size as u32);
        fourcc(&mut out, b"movi");
        for index in [false, true] {
            if index {
                fourcc(&mut out, b"idx1");
                u32le(&mut out, length * 16);
            }
            let mut offset = 4;
            let mut frames = self.frames.iter().peekable();
            for position in 0..length {
                let data = frames
                    .next_if(|(p, _)| *p == position)
                    .map_or(&[][..], |(_, d)| d.as_slice());
                fourcc(&mut out, chunk);
                if index {
                    u32le(&mut out, if data.is_empty() { 0 } else { 0x10 });
                    u32le(&mut out, offset);
                }
                u32le(&mut out, data.len() as u32);
                if !index {
                    out.extend_from_slice(data);
                    if data.len() % 2 != 0 {
                        out.push(0);
                    }
                }
                offset += 8 + data.len().next_multiple_of(2) as u32;
            }
            debug_assert_eq!(offset, movi_size as u32);
        }
        debug_assert_eq!(out.len(), total);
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
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
        let movie = crate::avi::AviMovie::parse(&bytes).unwrap();
        assert_eq!(movie.video_codec, None, "BI_RGB has no compression FOURCC");
        assert_eq!(movie.video_frames.len(), 3);
        assert_eq!(movie.video_frames[0], vec![1; 16]);
        assert!(movie.video_frames[1].is_empty());
        assert_eq!(movie.micro_sec_per_frame, 33333);
    }

    #[test]
    fn compressed_tracks_roundtrip_sparse_frames_and_index_offsets() -> Result<()> {
        fn word(bytes: &[u8], at: usize) -> usize {
            u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
        }
        for (mut writer, tag) in [
            (
                AviWriter::mjpeg(18, 20, 25, Some("KIRIKIRI".into()), 92)?,
                *b"MJPG",
            ),
            (AviWriter::wmv3(18, 20, 25, None, 85)?, *b"WMV3"),
        ] {
            assert!(writer.check_position(u32::MAX).is_err());
            assert!(writer.push_rgba(0, vec![0; 8]).is_err());
            let mut rgba = [255, 0, 0, 255].repeat(18 * 10);
            rgba.extend([0, 0, 255, 255].repeat(18 * 10));
            writer.push_rgba(0, rgba)?;
            writer.push(2, [0, 255, 0, 255].repeat(18 * 20))?;
            let bytes = writer.finish();
            assert_eq!(word(&bytes, 4) + 8, bytes.len());
            let movie = crate::avi::AviMovie::parse(&bytes)?;
            assert_eq!(movie.video_codec, Some(tag));
            assert_eq!(movie.video_frames.len(), 3);
            let movi = bytes.windows(4).position(|v| v == b"movi").unwrap();
            let idx = movi + word(&bytes, movi - 4);
            assert_eq!(&bytes[idx..idx + 4], b"idx1");
            assert_eq!(word(&bytes, idx + 4), 48);
            let mut offset = 4;
            for (i, packet) in movie.video_frames.iter().enumerate() {
                let entry = idx + 8 + i * 16;
                assert_eq!(&bytes[entry..entry + 4], b"00dc");
                assert_eq!(word(&bytes, entry + 4), if i == 1 { 0 } else { 16 });
                assert_eq!(word(&bytes, entry + 8), offset);
                assert_eq!(word(&bytes, entry + 12), packet.len());
                let at = movi + offset;
                assert_eq!(&bytes[at..at + 4], b"00dc");
                assert_eq!(word(&bytes, at + 4), packet.len());
                assert_eq!(&bytes[at + 8..at + 8 + packet.len()], packet.as_slice());
                offset += 8 + packet.len().next_multiple_of(2);
            }
            assert_eq!(movi + offset, idx);
            let mut stream = crate::open(bytes)?;
            let first = stream.next_frame()?.unwrap();
            assert_eq!(first.pts_ms, 0);
            assert!(first.rgba[0] > 225 && first.rgba[2] < 30);
            assert!(first.rgba[19 * 18 * 4 + 2] > 225);
            let second = stream.next_frame()?.unwrap();
            assert_eq!(second.pts_ms, 80);
            assert!(second.rgba[1] > 225);
            assert!(stream.next_frame()?.is_none());
        }
        Ok(())
    }

    #[test]
    fn compression_settings_enforce_codec_limits() {
        assert!(AviWriter::mjpeg(7, 5, 30, None, 90).is_ok());
        assert!(AviWriter::mjpeg(8, 6, 30, None, 0).is_err());
        assert!(AviWriter::wmv3(7, 5, 30, None, 90).is_err());
        assert!(AviWriter::wmv3(8, 6, 30, None, 101).is_err());
    }
}
