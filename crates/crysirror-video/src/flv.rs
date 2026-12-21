// SPDX-License-Identifier: MPL-2.0
//! Shared FLV v1 input. Only one tag is buffered; no HTTP, file paths, or devices.
use crate::{Container, Frame, VideoInfo, VideoMetadata, VideoStream};
use anyhow::{Context, Result, ensure};
pub use crysirror_io::flv::is_input;
use crysirror_io::flv::{Demux, Packet};
use h263_rs::{DecoderOption, H263State, PictureTypeCode, parser::H263Reader};
use std::io::{Read, Seek};

pub struct FlvStream<R> {
    demux: Demux<R>,
    codec: H263State,
    pending: Option<Packet>,
    info: VideoInfo,
    last: Option<u32>,
    failed: bool,
}

fn picture(packet: &Packet) -> Result<&[u8]> {
    ensure!(
        packet.data[0] & 15 == 2,
        "unsupported FLV video codec {}",
        packet.data[0] & 15
    );
    ensure!(
        (1..=3).contains(&(packet.data[0] >> 4)),
        "unsupported FLV video frame type"
    );
    Ok(&packet.data[1..])
}

impl<R: Read + Seek + Send> FlvStream<R> {
    pub fn new(reader: R, mut cancelled: impl FnMut() -> bool) -> Result<Self> {
        let mut demux = Demux::new(reader)?;
        ensure!(demux.has_video, "FLV header has no video");
        let first = demux
            .next_video(&mut cancelled)?
            .context("FLV has no readable video packet")?;
        let codec = H263State::new(DecoderOption::SORENSON_SPARK_BITSTREAM);
        let pic = codec
            .parse_picture(&mut H263Reader::from_source(picture(&first)?), None)
            .context("FLV Sorenson Spark header")?
            .context("missing FLV picture header")?;
        ensure!(
            matches!(pic.picture_type, PictureTypeCode::IFrame) && first.data[0] >> 4 == 1,
            "FLV must start with a keyframe"
        );
        let (w, h) = pic
            .format
            .and_then(|f| f.into_width_and_height())
            .context("FLV dimensions")?;
        ensure!(w <= 8192 && h <= 8192, "FLV dimensions exceed media limits");
        crysirror_image::rgba_len(u32::from(w), u32::from(h))?;
        Ok(Self {
            demux,
            codec,
            pending: Some(first),
            info: VideoInfo {
                container: Container::Flv,
                width: w.into(),
                height: h.into(),
                fps: None,
            },
            last: None,
            failed: false,
        })
    }

    pub fn metadata(&self) -> VideoMetadata {
        VideoMetadata {
            size: [self.info.width, self.info.height],
            duration_ms: None,
            frame_ms: None,
        }
    }

    pub fn has_audio(&self) -> bool {
        self.demux.has_audio
    }

    pub fn next_picture(&mut self, mut cancelled: impl FnMut() -> bool) -> Result<Option<Frame>> {
        ensure!(!self.failed, "FLV decoder failed; rewind or reopen");
        let result = self.read_picture(&mut cancelled);
        self.failed = result.is_err();
        result
    }

    fn read_picture(&mut self, cancelled: &mut impl FnMut() -> bool) -> Result<Option<Frame>> {
        if cancelled() {
            return Ok(None);
        }
        let packet = match self.pending.take() {
            Some(p) => p,
            None => match self.demux.next_video(cancelled)? {
                Some(p) => p,
                None => return Ok(None),
            },
        };
        ensure!(
            self.last.is_none_or(|last| last <= packet.timestamp_ms),
            "FLV video timestamps moved backwards"
        );
        let bytes = picture(&packet)?;
        let pic = self
            .codec
            .parse_picture(&mut H263Reader::from_source(bytes), None)
            .context("FLV Sorenson Spark header")?
            .context("missing FLV picture header")?;
        let (w, h) = pic
            .format
            .and_then(|f| f.into_width_and_height())
            .context("FLV dimensions")?;
        ensure!(
            [u32::from(w), u32::from(h)] == self.metadata().size,
            "FLV resolution changed"
        );
        self.codec
            .decode_next_picture(&mut H263Reader::from_source(bytes))
            .context("decode FLV Sorenson Spark")?;
        let out = self
            .codec
            .get_last_picture()
            .context("FLV decoder produced no picture")?;
        let (y, u, v) = out.as_yuv();
        let rgba = crate::i420::rgba(
            w.into(),
            h.into(),
            [y, u, v],
            [usize::from(w), out.chroma_samples_per_row()],
        )?;
        self.codec.cleanup_buffers();
        self.last = Some(packet.timestamp_ms);
        Ok(Some(Frame {
            pts_ms: packet.timestamp_ms.into(),
            width: w.into(),
            height: h.into(),
            rgba,
        }))
    }
}

impl<R: Read + Seek + Send> VideoStream for FlvStream<R> {
    fn info(&self) -> &VideoInfo {
        &self.info
    }
    fn next_frame(&mut self) -> Result<Option<Frame>> {
        self.next_picture(|| false)
    }
    fn rewind(&mut self) -> Result<()> {
        self.demux.rewind()?;
        self.codec = H263State::new(DecoderOption::SORENSON_SPARK_BITSTREAM);
        self.pending = None;
        self.last = None;
        self.failed = false;
        Ok(())
    }
}
