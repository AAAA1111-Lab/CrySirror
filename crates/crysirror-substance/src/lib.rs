//! Compiled Substance graphs. In-memory CPU backend adapted from open-sbsar 0.2.0.
mod api;
pub use api::{Error, Graph, InputImage, Instance, OutputImage, Package, Parameters, PixelFormat, RenderStats, Renderer, Result, Value};
pub use package::{InputInfo, InputKind, OutputInfo};
#[doc(hidden)]
pub mod envc;
#[doc(hidden)]
pub mod expf;
#[doc(hidden)]
pub mod fxmap;
#[doc(hidden)]
pub mod image;
mod jpeg;
#[doc(hidden)]
pub mod ops;
#[doc(hidden)]
pub mod package;
#[doc(hidden)]
pub mod program;
#[doc(hidden)]
pub mod sevenz;
mod text;
#[doc(hidden)]
pub mod vm;

/// A safety limit against malformed programs was reached (real files never reach them;
/// SDRT_CAPLOG=1 reports it on stderr).
#[doc(hidden)]
pub fn cap_hit(what: &str) {
    if envc::var("SDRT_CAPLOG").is_ok() {
        eprintln!("SDRT_CAP {what}");
    }
}

/// Research aid (SDRT_CAPLOG=1): report new maxima of VM expression nesting above 48.
#[doc(hidden)]
pub fn depth_seen(d: usize) {
    static MAX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(48);
    if MAX.fetch_max(d, std::sync::atomic::Ordering::Relaxed) < d && envc::var("SDRT_CAPLOG").is_ok() {
        eprintln!("SDRT_DEPTH {d}");
    }
}
