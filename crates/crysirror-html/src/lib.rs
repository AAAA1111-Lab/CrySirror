// SPDX-License-Identifier: MPL-2.0
//! HTML-drawn screens over CrySirror retained layers.
//!
//! Engines that keep their screen as browser elements (TyranoScript's
//! layers, message windows, buttons and system-screen templates) build an
//! element tree ([`dom`]), give it the game's style sheets ([`css`],
//! [`style`]) and draw it with [`layout`]; [`parse`] turns HTML fragments
//! into elements and [`template`] expands JsRender templates. Nothing
//! here runs scripts: `<script>` bodies are handed back to the engine.
pub mod css;
pub mod dom;
pub mod layout;
pub mod parse;
pub mod style;
pub mod template;
