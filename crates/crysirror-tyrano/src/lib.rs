// SPDX-License-Identifier: MPL-2.0
//! TyranoScript (`adopt`): the scenario VM and tags of each release,
//! reimplemented over CrySirror's services. See README.md.
pub mod adapter;
pub use crysirror_html::{css, dom};
pub mod anim;
pub mod audio;
pub mod chara;
pub mod files;
pub mod fuki;
pub mod fx;
pub mod images;
pub mod jq;
pub mod keys;
pub mod js;
pub mod menu;
pub mod modal;
pub mod movie;
pub mod parts;
pub mod popopo;
pub mod profile;
pub mod render;
pub mod stage;
pub mod text;
pub mod three;
pub mod three_input;
pub mod three_world;
pub mod ui;
pub mod vm;

pub use adapter::{ENGINE_ID, register};
/// `Config.tjs` (`kag.parser.compileConfig`).
pub use crysirror_kag::tyrano::config as parse_config;

#[cfg(test)]
mod tests;
