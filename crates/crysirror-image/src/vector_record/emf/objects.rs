// SPDX-License-Identifier: MPL-2.0
//! MS-EMFPLUS §2.2 graphics objects. Decode from bounded record slices.
use super::*;

pub(super) enum Object {
    Fill(Brush, Option<Bitmap>),
    Stroke(Pen, Option<Bitmap>),
    Path(Vec<Cmd>, bool),
    Image(Bitmap),
    Region(Region),
    Font(String, f32, u32, u32),
    Format(u32, [u32; 2]),
    Attributes,
    Other,
}
pub(super) fn parse(
    kind: u16,
    data: &[u8],
    depth: usize,
    layout: &MetafileLayout<'_>,
    dpi: u32,
) -> Result<Object> {
    let mut r = Input(data);
    Ok(match kind {
        1 => {
            let (brush, source) = brush(&mut r, depth, layout)?;
            Object::Fill(brush, source)
        }
        2 => pen(&mut r, depth, layout, dpi)?,
        3 => {
            let (cmds, odd) = path(&mut r)?;
            Object::Path(cmds, odd)
        }
        4 => Object::Region(Region::read(&mut r)?),
        5 => Object::Image(image(&mut r, depth, layout)?),
        6 => {
            r.version()?;
            let em = r.float()?;
            let unit = r.dword()?;
            let style = r.dword()?;
            r.dword()?;
            let length = r.count(1024)?;
            Object::Font(r.string(length)?, em, unit, style)
        }
        7 => {
            r.version()?;
            let flags = r.dword()?;
            r.dword()?;
            Object::Format(flags, [r.dword()?, r.dword()?])
        }
        8 => {
            r.version()?;
            r.take(20)?;
            Object::Attributes
        }
        _ => Object::Other,
    })
}
pub(super) fn path(r: &mut Input) -> Result<(Vec<Cmd>, bool)> {
    r.version()?;
    let n = r.count(MAX_COMMANDS)?;
    let flags = r.dword()?;
    // GDI+ serializes winding and integer coordinates in the low word.
    // Relative coordinates and run-length point types are separate bits.
    let points = r.points(n, flags as u16)?;
    let mut types = Vec::with_capacity(n);
    if flags & 0x1000 != 0 {
        while types.len() < n {
            let code = r.byte()?;
            let count = usize::from(code & 63);
            ensure!(count > 0 && count <= n - types.len(), "invalid path RLE");
            let t = r.byte()?;
            types.resize(types.len() + count, t);
        }
    } else {
        types.extend_from_slice(r.take(n)?);
    }
    let mut cmds = vec![];
    let mut i = 0;
    while i < n {
        match types[i] & 7 {
            0 => cmds.push(Cmd::Move { to: points[i] }),
            1 => cmds.push(Cmd::Line { to: points[i] }),
            3 => {
                ensure!(
                    i + 2 < n && types[i + 1] & 7 == 3 && types[i + 2] & 7 == 3,
                    "incomplete EMF+ cubic"
                );
                cmds.push(Cmd::Cubic {
                    control1: points[i],
                    control2: points[i + 1],
                    to: points[i + 2],
                });
                i += 2;
            }
            other => bail!("unknown EMF+ point type {other}"),
        }
        if types[i] & 0x80 != 0 {
            cmds.push(Cmd::Close);
        }
        i += 1;
    }
    Ok((cmds, flags & 0x2000 == 0))
}

fn image(r: &mut Input, depth: usize, layout: &MetafileLayout<'_>) -> Result<Bitmap> {
    r.version()?;
    let kind = r.dword()?;
    if kind == 2 {
        let _format = r.dword()?;
        let n = r.count(MAX_BYTES)?;
        return read::decode(r.take(n)?, depth + 1, layout)?.as_image();
    }
    ensure!(kind == 1, "invalid EMF+ image type");
    let [w, h] = [r.dword()?, r.dword()?];
    let stride = r.dword()? as i32;
    let format = r.dword()?;
    let data_type = r.dword()?;
    let (bytes, size) = if data_type == 1 {
        let size = crate::encoded_dimensions_hint(r.0).context("unknown embedded bitmap format")?;
        crate::rgba_len(size[0], size[1])?;
        // Embedded bytes are decoded by the same bounded image service as assets.
        (Arc::<[u8]>::from(r.0), size)
    } else {
        ensure!(data_type == 0, "unknown bitmap storage");
        let length = crate::rgba_len(w, h)?;
        ensure!(length <= MAX_BYTES, "raw EMF+ bitmap budget");
        let bpp = match format & 255 {
            8 => 3,
            9..=11 => 4,
            _ => bail!("unsupported EMF+ pixel format {format:#x}"),
        };
        let pitch = stride.unsigned_abs() as usize;
        ensure!(
            pitch >= w as usize * bpp && pitch <= r.0.len() / h as usize,
            "invalid EMF+ stride"
        );
        let mut rgba = Vec::with_capacity(length);
        for y in 0..h as usize {
            let row = if stride < 0 { h as usize - 1 - y } else { y } * pitch;
            for p in r.0[row..row + w as usize * bpp].chunks_exact(bpp) {
                let a = if format & 255 >= 10 { p[3] } else { 255 };
                let ch = |v: u8| {
                    if format & 255 == 11 && a != 0 {
                        ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                    } else {
                        v
                    }
                };
                rgba.extend_from_slice(&[ch(p[2]), ch(p[1]), ch(p[0]), a]);
            }
        }
        (crate::encode_png_pixels(w, h, &rgba)?.into(), [w, h])
    };
    Ok((
        ImageInput::Encoded {
            name: "embedded".into(),
            bytes,
            size,
        },
        size,
    ))
}

fn wrap(r: &mut Input) -> Result<Wrap> {
    Ok(match r.dword()? {
        0 => Wrap::Tile,
        1 => Wrap::TileFlipX,
        2 => Wrap::TileFlipY,
        3 => Wrap::TileFlipXy,
        4 => Wrap::Clamp,
        _ => bail!("unknown wrap mode"),
    })
}
fn values(r: &mut Input, n: usize) -> Result<Vec<f32>> {
    (0..n).map(|_| r.float()).collect()
}
fn stops(r: &mut Input) -> Result<Vec<Stop>> {
    let n = r.count(4096)?;
    let positions = values(r, n)?;
    positions
        .into_iter()
        .map(|offset| {
            Ok(Stop {
                offset,
                color: r.color()?,
            })
        })
        .collect()
}
fn factors(r: &mut Input) -> Result<Vec<[f32; 2]>> {
    let n = r.count(4096)?;
    values(r, n)?
        .into_iter()
        .map(|p| Ok([p, r.float()?]))
        .collect()
}
fn optional_transform(r: &mut Input, flags: u32) -> Result<Affine2> {
    if flags & 2 != 0 {
        r.matrix()
    } else {
        Ok(IDENTITY)
    }
}
fn brush(
    r: &mut Input,
    depth: usize,
    layout: &MetafileLayout<'_>,
) -> Result<(Brush, Option<Bitmap>)> {
    r.version()?;
    let kind = r.dword()?;
    let paint = match kind {
        0 => Brush::Solid { color: r.color()? },
        1 => Brush::Hatch {
            style: crate::hatch::hatch_style(i64::from(r.dword()?)).context("unknown hatch")?,
            fore: r.color()?,
            back: r.color()?,
        },
        2 => {
            let flags = r.dword()?;
            let wrap = wrap(r)?;
            let transform = optional_transform(r, flags)?;
            let bitmap = image(r, depth, layout)?;
            let [w, h] = bitmap.1;
            return Ok((
                Brush::Texture {
                    id: 0,
                    source: [0., 0., w as f32, h as f32],
                    wrap,
                    transform,
                    smoothing: true,
                },
                Some(bitmap),
            ));
        }
        3 => {
            let flags = r.dword()?;
            let wrap = wrap(r)?;
            let center_color = r.color()?;
            let center = r.floats()?;
            let n = r.count(4096)?;
            let surround = (0..n).map(|_| r.color()).collect::<Result<Vec<_>>>()?;
            let points = if flags & 1 != 0 {
                let n = r.count(MAX_BYTES)?;
                let (commands, _) = path(&mut Input(r.take(n)?))?;
                ensure!(commands.len() <= 8192, "gradient boundary limit");
                let path = geo::build_path(&commands)?;
                let contours = crate::path_mesh::flatten(&path, 0.25)?;
                ensure!(
                    contours.len() == 1 && contours[0].len() <= 4096,
                    "gradient contour limit"
                );
                contours[0]
                    .iter()
                    .map(|p| [p[0] as f32, p[1] as f32])
                    .collect()
            } else {
                let n = r.count(4096)?;
                r.points(n, 0)?
            };
            let transform = optional_transform(r, flags)?;
            let preset = if flags & 4 != 0 { stops(r)? } else { vec![] };
            let blend = if flags & 8 != 0 { factors(r)? } else { vec![] };
            let [focus, fy] = if flags & 64 != 0 {
                ensure!(r.dword()? == 2, "invalid focus scales");
                r.floats()?
            } else {
                [0.; 2]
            };
            Brush::PathGradient {
                center,
                center_color,
                points,
                surround,
                transform,
                wrap,
                blend,
                preset,
                focus,
                focus_y: Some(fy),
                gamma: flags & 128 != 0,
            }
        }
        4 => {
            let flags = r.dword()?;
            let spread = match wrap(r)? {
                Wrap::Tile => Spread::Repeat,
                Wrap::Clamp => Spread::Pad,
                _ => Spread::Reflect,
            };
            let [x, y, w, h] = r.floats()?;
            let (a, b) = (r.color()?, r.color()?);
            r.take(8)?;
            let transform = optional_transform(r, flags)?;
            let stops = if flags & 4 != 0 {
                stops(r)?
            } else {
                let blend = if flags & 24 != 0 { factors(r)? } else { vec![] };
                geo::blend_stops(a, b, &blend, flags & 128 != 0)
            };
            let (start, end) = if flags & 24 == 16 {
                ([x, y], [x, y + h])
            } else {
                ([x, y], [x + w, y])
            };
            Brush::LinearGradient {
                start,
                end,
                stops,
                spread,
                transform,
            }
        }
        _ => bail!("unsupported EMF+ brush {kind}"),
    };
    Ok((paint, None))
}
fn cap(code: u32) -> Result<End> {
    Ok(match code {
        0 | 16 | 255 => End::Flat,
        1 => End::Square,
        2 => End::Round,
        3 => End::Triangle,
        17 => End::SquareAnchor,
        18 => End::RoundAnchor,
        19 => End::DiamondAnchor,
        20 => End::ArrowAnchor,
        _ => bail!("unsupported end cap {code}"),
    })
}
fn arrow(r: &mut Input, width: f32) -> Result<End> {
    let n = r.count(MAX_BYTES)?;
    let mut data = Input(r.take(n)?);
    data.version()?;
    ensure!(data.dword()? == 1, "unsupported custom cap");
    Ok(End::Arrow {
        width: data.float()? * width,
        height: data.float()? * width,
        middle_inset: data.float()? * width,
        filled: data.dword()? != 0,
    })
}
fn pen(r: &mut Input, depth: usize, layout: &MetafileLayout<'_>, dpi: u32) -> Result<Object> {
    r.version()?;
    ensure!(r.dword()? == 0, "bad EMF+ pen type");
    let flags = r.dword()?;
    let scale = unit_scale(r.dword()?, dpi)?;
    let mut width = r.float()?.abs() * scale;
    let field = |bit: u32| flags & bit != 0;
    if field(1) {
        let [a, b, c, d, x, y] = r.matrix()?;
        let scale = a.hypot(b);
        ensure!(
            x == 0.
                && y == 0.
                && (scale - c.hypot(d)).abs() <= scale * 1e-5
                && (a * c + b * d).abs() <= scale * scale * 1e-5,
            "anisotropic or translated pen"
        );
        width *= scale;
    }
    let unit = width.max(1e-3);
    let mut start_cap = if field(2) {
        Some(cap(r.dword()?)?)
    } else {
        None
    };
    let mut end_cap = if field(4) {
        Some(cap(r.dword()?)?)
    } else {
        None
    };
    let join = match if field(8) { r.dword()? } else { 0 } {
        0 => Join::Miter,
        1 => Join::Bevel,
        2 => Join::Round,
        3 => Join::MiterClip,
        _ => bail!("unknown line join"),
    };
    let miter_limit = if field(16) { r.float()? } else { 10. };
    let style = if field(32) { r.dword()? } else { 0 };
    let cap = match if field(64) { r.dword()? } else { 0 } {
        0 => Cap::Butt,
        2 => Cap::Round,
        3 => Cap::Triangle,
        _ => bail!("unknown dash cap"),
    };
    let dash_offset = if field(128) { r.float()? * unit } else { 0. };
    let mut dash = if field(256) {
        let n = r.count(4096)?;
        values(r, n)?
    } else {
        match style {
            0 => vec![],
            1 => vec![3., 1.],
            2 => vec![1., 1.],
            3 => vec![3., 1., 1., 1.],
            4 => vec![3., 1., 1., 1., 1., 1.],
            _ => bail!("unknown dash style"),
        }
    };
    for v in &mut dash {
        *v *= unit;
    }
    let alignment = if field(512) { r.count(2)? } else { 0 };
    let compound = if field(1024) {
        let n = r.count(64)?;
        values(r, n)?
    } else {
        vec![]
    };
    if field(2048) {
        start_cap = Some(arrow(r, unit)?);
    }
    if field(4096) {
        end_cap = Some(arrow(r, unit)?);
    }
    let (brush, source) = brush(r, depth, layout)?;
    Ok(Object::Stroke(
        Pen {
            brush,
            width,
            cap,
            join,
            miter_limit,
            dash,
            dash_offset,
            start_cap,
            end_cap,
            inset: alignment == 1,
            outset: alignment == 2,
            compound,
            min_device_width: if width == 0. { 1. } else { 0. },
        },
        source,
    ))
}
