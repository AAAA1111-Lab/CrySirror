// Copyright (c) 2026 CrySirror contributors.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
//! Device-free vector authoring/bounds facade. Raster work is submitted through
//! ImageMetadata's shared image worker, never composed privately by a VM.
pub use crysirror_image::vector::{PathCommand, VectorPath};
pub use crysirror_image::vector_geometry::*;

/// Resolve EMF+ DrawString with the same client fonts and horizontal
/// layout service as normal drawing. Files never select a system font path.
pub fn load_recording(
    bytes: Vec<u8>,
    fonts: Option<&dyn crysirror_core::service::FontLibrary>,
    fallback: &str,
) -> anyhow::Result<crysirror_image::vector_record::Recording> {
    use anyhow::{Context, ensure};
    use crysirror_core::service::{ShapeDirection, ShapeRequest};
    use crysirror_image::vector_record::{MetafileOutlines, Recording};
    use crysirror_text::outline_layout::{self, Style, Wrap};

    Recording::load_with_layout(bytes, &|request| {
        let lib = fonts.context("font library required for metafile text")?;
        ensure!((1.0..=512.0).contains(&request.em), "metafile text size");
        let font = lib
            .resolve(&request.family)?
            .map(|info| info.alias)
            .unwrap_or_else(|| fallback.to_owned());
        let style = lib.face_style(&font)?;
        let italic = request.style & 2 != 0 && !style.as_ref().is_some_and(|s| s.italic);
        let bold = request.style & 1 != 0 && !style.as_ref().is_some_and(|s| s.weight >= 600);
        let [x, y, width, height] = request.bounds;
        let run = outline_layout::layout(
            lib,
            ShapeRequest {
                font,
                size: request.em,
                text: request.text,
                direction: ShapeDirection::LeftToRight,
                variations: vec![],
                features: vec![],
            },
            Style {
                wrap: if request.no_wrap || width <= 0. {
                    Wrap::None
                } else {
                    Wrap::Word
                },
                width,
                spacing: 1.,
                line_spacing: 1.,
                shear: if italic { 0.21 } else { 0. },
                underline: request.style & 4 != 0,
                strikeout: request.style & 8 != 0,
            },
        )?;
        let advance = run.lines.iter().copied().fold(0., f32::max);
        let line_height = run.line_height * run.lines.len() as f32;
        let align = |a: u32, available: f32| match a {
            1 => available * 0.5,
            2 => available,
            _ => 0.,
        };
        Ok(MetafileOutlines {
            origin: [
                x + request.em / 6.
                    + align(request.alignment[0], width - advance - request.em / 3.),
                y + run.ascent + align(request.alignment[1], height - line_height),
            ],
            embolden: if bold { request.em / 24. } else { 0. },
            commands: run.commands,
        })
    })
}
