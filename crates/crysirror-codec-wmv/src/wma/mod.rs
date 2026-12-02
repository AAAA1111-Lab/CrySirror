//! Windows Media Audio decoders.
//!
//! Scope:
//! - WMAv1 (format tag 0x0160)
//! - WMAv2 (format tag 0x0161)
//! - WMA Professional (format tag 0x0162)
//! - WMA Lossless (format tag 0x0163)
//!

pub mod bitstream;
pub mod common;
mod lossless;
pub mod mdct;
mod pro;
mod pro_tables;
pub mod tables;
pub mod vlc;

mod decoder;

pub use decoder::{PcmFrameF32, WmaDecoder};
pub(crate) use lossless::WmaLosslessDecoder;
pub(crate) use pro::WmaProDecoder;
