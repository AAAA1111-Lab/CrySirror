// SPDX-License-Identifier: MPL-2.0
//! Plain MS-EMF (2024-04-23) §§2.3.1, 2.3.2, 2.3.5 and 2.3.7–2.3.11.
//! Object handles index a file-local table. GDI state never leaves this reader.
use super::*;
use crysirror_core::vector_scene::VectorHatch;

impl Input<'_> {
    fn coord(&mut self) -> Result<f32> {
        Ok(self.dword()? as i32 as f32)
    }
    fn xy(&mut self) -> Result<Point> {
        Ok([self.coord()?, self.coord()?])
    }
    fn box_l(&mut self) -> Result<[f32; 4]> {
        let [x, y] = self.xy()?;
        let [r, b] = self.xy()?;
        Ok([x, y, r - x, b - y])
    }
    fn rgb(&mut self) -> Result<Color> {
        let [r, g, b, _] = self.dword()?.to_le_bytes();
        Ok([r, g, b, 255])
    }
}

#[derive(Clone)]
struct Font {
    family: String,
    em: f32,
    angle: f32,
    style: u32,
    charset: u8,
}
impl Default for Font {
    fn default() -> Self {
        Self {
            family: String::new(),
            em: 12.,
            angle: 0.,
            style: 0,
            charset: 1,
        }
    }
}
#[derive(Clone)]
enum Handle {
    Pen(Option<Pen>),
    Brush(Option<Brush>),
    Font(Font),
}
#[derive(Clone)]
struct Dc {
    brush: Option<Brush>,
    pen: Option<Pen>,
    font: Font,
    window: Point,
    extent: Point,
    viewport: Point,
    scale: Point,
    mode: u32,
    position: Point,
    odd: bool,
    clockwise: bool,
    miter: f32,
    text: Color,
    background: Color,
    opaque: bool,
    align: u32,
}

fn solid(color: Color) -> Brush {
    Brush::Solid { color }
}
fn stroke(style: u32, width: f32, brush: Brush, mut dash: Vec<f32>) -> Result<Option<Pen>> {
    let unit = width.max(1.);
    match style & 15 {
        0 | 6 => {}
        1 => dash = vec![3., 1.],
        2 | 8 => dash = vec![1., 1.],
        3 => dash = vec![3., 1., 1., 1.],
        4 => dash = vec![3., 1., 1., 1., 1., 1.],
        5 => return Ok(None),
        7 => ensure!(!dash.is_empty(), "empty user dash"),
        _ => bail!("unknown GDI pen style"),
    }
    if style & 15 != 7 {
        for v in &mut dash {
            *v *= unit
        }
    }
    if dash.len() % 2 == 1 {
        dash.extend_from_within(..)
    }
    let (cap, end) = match style & 0xf00 {
        0 => (Cap::Round, End::Round),
        0x100 => (Cap::Square, End::Square),
        _ => (Cap::Butt, End::Flat),
    };
    Ok(Some(Pen {
        brush,
        width,
        cap,
        join: match style & 0xf000 {
            0 => Join::Round,
            0x1000 => Join::Bevel,
            _ => Join::Miter,
        },
        miter_limit: 10.,
        dash,
        dash_offset: 0.,
        start_cap: Some(end),
        end_cap: Some(end),
        inset: style & 15 == 6,
        outset: false,
        side: 0,
        compound: vec![],
        min_device_width: 1.,
    }))
}
fn stock(id: u32) -> Result<Handle> {
    let gray = |v| solid([v, v, v, 255]);
    Ok(match id {
        0..=4 => Handle::Brush(Some(gray([255, 192, 128, 64, 0][id as usize]))),
        5 => Handle::Brush(None),
        6 | 7 => Handle::Pen(stroke(0, 0., gray(if id == 6 { 255 } else { 0 }), vec![])?),
        8 => Handle::Pen(None),
        10..=14 | 16 | 17 => Handle::Font(Font::default()),
        _ => bail!("unknown GDI stock object {id}"),
    })
}
impl Dc {
    fn matrix(&self, world: Affine2, pixels: [u32; 2], mm: [u32; 2]) -> Result<Affine2> {
        let scale = match self.mode {
            1 => [1., 1.],
            2..=6 => {
                let step = [0.1, 0.01, 0.254, 0.0254, 25.4 / 1440.][(self.mode - 2) as usize];
                [
                    step * pixels[0] as f32 / mm[0] as f32,
                    -step * pixels[1] as f32 / mm[1] as f32,
                ]
            }
            7 | 8 => {
                let x = self.scale[0] / self.extent[0];
                let y = self.scale[1] / self.extent[1];
                if self.mode == 7 {
                    let s = x.abs().min(y.abs());
                    [s.copysign(x), s.copysign(y)]
                } else {
                    [x, y]
                }
            }
            _ => bail!("GDI map mode"),
        };
        let [sx, sy] = scale;
        geo::append_affine(
            world,
            [
                sx,
                0.,
                0.,
                sy,
                self.viewport[0] - sx * self.window[0],
                self.viewport[1] - sy * self.window[1],
            ],
        )
    }
    fn brush(&self, r: &mut Input) -> Result<Option<Brush>> {
        let style = r.dword()?;
        let color = r.rgb()?;
        let pattern = r.dword()?;
        Ok(match style {
            0 => Some(solid(color)),
            1 => None,
            2 => Some(Brush::Hatch {
                style: *[
                    VectorHatch::Horizontal,
                    VectorHatch::Vertical,
                    VectorHatch::ForwardDiagonal,
                    VectorHatch::BackwardDiagonal,
                    VectorHatch::Cross,
                    VectorHatch::DiagonalCross,
                ]
                .get(pattern as usize)
                .context("GDI hatch")?,
                fore: color,
                back: if self.opaque { self.background } else { [0; 4] },
            }),
            _ => bail!("unsupported GDI brush style {style}"),
        })
    }
    fn draw(
        &self,
        reader: &mut Reader,
        cmds: Vec<Cmd>,
        m: Affine2,
        fill: bool,
        line: bool,
    ) -> Result<()> {
        let fill = if fill { self.brush.clone() } else { None };
        let mut pen = if line { self.pen.clone() } else { None };
        if let Some(p) = &mut pen {
            p.miter_limit = self.miter;
        }
        if pen.is_none() && fill.is_none() {
            return Ok(());
        }
        reader.path(cmds, self.odd, fill, pen, None, m)
    }
}

fn poly(r: &mut Input, kind: u32, dc: &mut Dc) -> Result<Vec<Cmd>> {
    r.take(16)?;
    let compact = kind >= 85;
    let ty = if compact { kind - 83 } else { kind };
    let figures = if ty >= 7 { r.count(MAX_NODES)? } else { 1 };
    let n = r.count(MAX_COMMANDS)?;
    let mut counts = vec![];
    if ty >= 7 {
        let mut left = n;
        for _ in 0..figures {
            let count = r.count(left)?;
            counts.push(count);
            left -= count;
        }
        ensure!(left == 0, "GDI polygon count");
    } else {
        counts.push(n)
    }
    let mut path = vec![];
    for count in counts {
        let mut points = Vec::with_capacity(count + 1);
        if matches!(ty, 5 | 6) {
            points.push(dc.position)
        }
        for _ in 0..count {
            points.push(if compact {
                [r.word()? as i16 as f32, r.word()? as i16 as f32]
            } else {
                r.xy()?
            });
        }
        if matches!(ty, 5 | 6) {
            dc.position = *points.last().context("empty PolyTo")?
        }
        if let Some((&to, tail)) = points.split_first() {
            path.push(Cmd::Move { to });
            if matches!(ty, 2 | 5) {
                ensure!(tail.len() % 3 == 0, "incomplete GDI Bezier");
                for t in tail.chunks_exact(3) {
                    path.push(Cmd::Cubic {
                        control1: t[0],
                        control2: t[1],
                        to: t[2],
                    })
                }
            } else {
                path.extend(tail.iter().map(|&to| Cmd::Line { to }));
                if matches!(ty, 3 | 8) {
                    path.push(Cmd::Close)
                }
            }
        }
    }
    Ok(path)
}

// PolyDraw keeps the point types after the entire point array.
fn poly_draw(r: &mut Input, compact: bool, dc: &mut Dc) -> Result<Vec<Cmd>> {
    r.take(16)?;
    let n = r.count(MAX_COMMANDS)?;
    let mut points = Input(r.take(n * if compact { 4 } else { 8 })?);
    let mut types = Input(r.take(n)?);
    let mut point = || {
        if compact {
            Ok([points.word()? as i16 as f32, points.word()? as i16 as f32])
        } else {
            points.xy()
        }
    };
    let mut start = dc.position;
    let mut path = vec![Cmd::Move { to: start }];
    while !types.0.is_empty() {
        let mut ty = types.byte()?;
        let to = point()?;
        match ty {
            6 => {
                start = to;
                dc.position = to;
                path.push(Cmd::Move { to });
            }
            2 | 3 => {
                path.push(Cmd::Line { to });
                dc.position = to;
            }
            4 => {
                ensure!(types.byte()? == 4, "GDI PolyDraw second control point");
                ty = types.byte()?;
                ensure!(matches!(ty, 4 | 5), "GDI PolyDraw Bezier endpoint");
                let control2 = point()?;
                dc.position = point()?;
                path.push(Cmd::Cubic {
                    control1: to,
                    control2,
                    to: dc.position,
                });
            }
            _ => bail!("invalid GDI PolyDraw type"),
        }
        if ty & 1 != 0 {
            path.push(Cmd::Close);
            dc.position = start;
        }
    }
    Ok(path)
}

fn arc_to(mut arc: Vec<Cmd>, dc: &mut Dc) -> Vec<Cmd> {
    if let Some(Cmd::Move { to }) = arc.first().cloned() {
        arc[0] = Cmd::Line { to };
        arc.insert(0, Cmd::Move { to: dc.position });
        if let Some(Cmd::Cubic { to, .. }) = arc.last() {
            dc.position = *to;
        }
    }
    arc
}

fn angle_arc(r: &mut Input, dc: &mut Dc) -> Result<Vec<Cmd>> {
    let [x, y] = r.xy()?;
    let radius = r.dword()? as f32;
    let rect = [x - radius, y - radius, 2. * radius, 2. * radius];
    let start = -r.float()? % 360.;
    let mut sweep = -r.float()?;
    ensure!(
        sweep.abs() <= 360. * (MAX_COMMANDS / 4) as f32,
        "GDI arc limit"
    );
    let mut arc = geo::gdi_arc(rect, start, sweep);
    while sweep.abs() > 360. {
        sweep -= 360f32.copysign(sweep);
        arc.extend(geo::gdi_arc(rect, start, sweep).into_iter().skip(1));
    }
    Ok(arc_to(arc, dc))
}

fn rounded([x, y, w, h]: [f32; 4], diameter: Point) -> Vec<Cmd> {
    let a = diameter[0].abs().min(w);
    let b = diameter[1].abs().min(h);
    if a <= 0. || b <= 0. {
        return geo::gdi_rectangle([x, y, w, h]);
    }
    let mut path = vec![];
    for (l, t, start) in [
        (x, y, 180.),
        (x + w - a, y, 270.),
        (x + w - a, y + h - b, 0.),
        (x, y + h - b, 90.),
    ] {
        let mut arc = geo::gdi_arc([l, t, a, b], start, 90.);
        if !path.is_empty() {
            if let Some(Cmd::Move { to }) = arc.first_mut() {
                arc[0] = Cmd::Line { to: *to }
            }
        }
        path.extend(arc)
    }
    path.push(Cmd::Close);
    path
}

fn clip(reader: &mut Reader, region: Region, op: u32) -> Result<()> {
    let current = reader.state.clip.take().unwrap_or_else(Region::infinite);
    reader.state.clip = Some(current.combine(op, region)?);
    Ok(())
}

pub(super) fn replay(
    reader: &mut Reader,
    records: Vec<(u32, &[u8])>,
    pixels: [u32; 2],
    mm: [u32; 2],
) -> Result<()> {
    let mut dc = Dc {
        position: [0.; 2],
        window: [0.; 2],
        viewport: [0.; 2],
        extent: [1.; 2],
        scale: [1.; 2],
        mode: 1,
        brush: Some(solid([255; 4])),
        pen: stroke(0, 0., solid([0, 0, 0, 255]), vec![])?,
        font: Font::default(),
        odd: true,
        clockwise: false,
        miter: 10.,
        text: [0, 0, 0, 255],
        background: [255; 4],
        opaque: true,
        align: 0,
    };
    let mut handles = BTreeMap::<u32, Handle>::new();
    let mut stack = Vec::new();
    let mut collecting = false;
    let mut path = Vec::<Cmd>::new();
    reader.state.smooth = false;
    for (kind, data) in records {
        let mut r = Input(&data[8..]);
        let m = dc.matrix(reader.state.world, pixels, mm)?;
        match kind {
            2..=8 | 41..=47 | 54..=56 | 85..=92 => {
                let old = dc.position;
                let mut cmds = match kind {
                    2..=8 | 85..=91 => poly(&mut r, kind, &mut dc)?,
                    56 | 92 => poly_draw(&mut r, kind == 92, &mut dc)?,
                    41 => angle_arc(&mut r, &mut dc)?,
                    42 => geo::gdi_ellipse(r.box_l()?),
                    43 => geo::gdi_rectangle(r.box_l()?),
                    44 => rounded(r.box_l()?, r.xy()?),
                    54 => {
                        dc.position = r.xy()?;
                        vec![Cmd::Move { to: old }, Cmd::Line { to: dc.position }]
                    }
                    _ => {
                        let rect = r.box_l()?;
                        let [x, y, w, h] = rect;
                        let center = [x + w / 2., y + h / 2.];
                        let angle =
                            |[u, v]: Point| (v - center[1]).atan2(u - center[0]).to_degrees();
                        let start = angle(r.xy()?);
                        let delta = angle(r.xy()?) - start;
                        let sweep = if dc.clockwise {
                            delta.rem_euclid(360.)
                        } else {
                            -(-delta).rem_euclid(360.)
                        };
                        let mut arc = geo::gdi_arc(
                            rect,
                            start,
                            if sweep == 0. {
                                360f32.copysign(sweep)
                            } else {
                                sweep
                            },
                        );
                        if kind == 47 {
                            arc.push(Cmd::Line { to: center })
                        }
                        if kind == 46 || kind == 47 {
                            arc.push(Cmd::Close)
                        }
                        if kind == 55 {
                            arc_to(arc, &mut dc)
                        } else {
                            arc
                        }
                    }
                };
                if collecting {
                    pen::map(&mut cmds, m);
                    if matches!(kind, 5 | 6 | 41 | 54..=56 | 88 | 89 | 92)
                        && !matches!(path.last(), None | Some(Cmd::Close))
                        && matches!(cmds.first(), Some(Cmd::Move { .. }))
                    {
                        cmds.remove(0);
                    }
                    ensure!(path.len() + cmds.len() <= MAX_COMMANDS, "GDI path budget");
                    path.extend(cmds);
                } else {
                    dc.draw(
                        reader,
                        cmds,
                        m,
                        matches!(kind, 3 | 8 | 42..=44 | 46 | 47 | 86 | 91),
                        true,
                    )?;
                }
            }
            9 => dc.extent = r.xy()?,
            10 => dc.window = r.xy()?,
            11 => dc.scale = r.xy()?,
            12 => dc.viewport = r.xy()?,
            13 => {
                r.xy()?;
            } // Device-aligned hatch origin.
            15 => {
                let [x, y] = geo::transform_point(m, r.xy()?);
                reader.path(
                    geo::gdi_rectangle([x, y, 1., 1.]),
                    false,
                    Some(solid(r.rgb()?)),
                    None,
                    None,
                    IDENTITY,
                )?;
            }
            17 => dc.mode = r.dword()?,
            18 => dc.opaque = r.dword()? == 2,
            19 => dc.odd = r.dword()? == 1,
            20 => ensure!(r.dword()? == 13, "non-copy GDI ROP2"),
            21 => reader.state.smooth = r.dword()? == 4,
            22 => dc.align = r.dword()?,
            24 => dc.text = r.rgb()?,
            25 => dc.background = r.rgb()?,
            26 => {
                let [x, y] = r.xy()?;
                if let Some(area) = reader.state.clip.take() {
                    reader.state.clip = Some(area.mapped(geo::translation(x, y)?)?)
                }
            }
            27 => {
                dc.position = r.xy()?;
                if collecting {
                    path.push(Cmd::Move {
                        to: geo::transform_point(m, dc.position),
                    })
                }
            }
            29 | 30 => clip(
                reader,
                Region::path(geo::gdi_rectangle(r.box_l()?), false)?.mapped(m)?,
                if kind == 29 { 4 } else { 1 },
            )?,
            31 | 32 => {
                let extent = if kind == 31 {
                    &mut dc.scale
                } else {
                    &mut dc.extent
                };
                for v in extent {
                    let [a, b] = r.xy()?;
                    ensure!(b != 0., "zero GDI extent divisor");
                    *v *= a / b;
                }
            }
            33 => {
                ensure!(stack.len() < 256, "GDI SaveDC limit");
                stack.push((dc.clone(), reader.state.clone()))
            }
            34 => {
                let n = r.dword()? as i32;
                let index = if n < 0 {
                    stack.len().checked_sub(n.unsigned_abs() as usize)
                } else {
                    (n as usize).checked_sub(1)
                }
                .context("GDI RestoreDC index")?;
                ensure!(index < stack.len(), "missing GDI SaveDC");
                (dc, reader.state) = stack.swap_remove(index);
                stack.truncate(index);
            }
            35 => reader.state.world = r.matrix()?,
            36 => {
                let matrix = r.floats()?;
                match r.dword()? {
                    1 => reader.state.world = IDENTITY,
                    2 => reader.state.multiply(matrix, 0)?,
                    3 => reader.state.multiply(matrix, 0x2000)?,
                    4 => {
                        geo::validate_affine(matrix)?;
                        reader.state.world = matrix
                    }
                    _ => bail!("GDI transform mode"),
                }
            }
            37 => {
                let id = r.dword()?;
                let obj = if id >> 31 == 1 {
                    stock(id & 0x7fff_ffff)?
                } else {
                    handles.get(&id).context("unknown GDI handle")?.clone()
                };
                match obj {
                    Handle::Brush(b) => dc.brush = b,
                    Handle::Pen(p) => dc.pen = p,
                    Handle::Font(f) => dc.font = f,
                }
            }
            38 | 39 | 82 | 95 => {
                let id = r.dword()?;
                ensure!(
                    (1..65536).contains(&id) && !handles.contains_key(&id),
                    "invalid GDI handle"
                );
                let item = match kind {
                    38 => {
                        let style = r.dword()?;
                        let [width, _] = r.xy()?;
                        Handle::Pen(stroke(style, width.abs(), solid(r.rgb()?), vec![])?)
                    }
                    39 => Handle::Brush(dc.brush(&mut r)?),
                    82 => Handle::Font(font(&mut r)?),
                    _ => {
                        r.take(16)?;
                        let style = r.dword()?;
                        let width = r.dword()? as f32;
                        let brush = dc.brush(&mut r)?;
                        let n = r.count(64)?;
                        let dash = (0..n)
                            .map(|_| r.dword().map(|v| v as f32))
                            .collect::<Result<Vec<_>>>()?;
                        Handle::Pen(match brush {
                            Some(b) => stroke(style, width, b, dash)?,
                            None => None,
                        })
                    }
                };
                handles.insert(id, item);
            }
            40 => {
                handles.remove(&r.dword()?).context("missing GDI object")?;
            }
            57 => dc.clockwise = r.dword()? == 2,
            58 => dc.miter = r.dword()? as f32,
            59 => {
                path.clear();
                collecting = true
            }
            60 => {
                ensure!(collecting, "GDI EndPath without BeginPath");
                collecting = false
            }
            61 => {
                ensure!(collecting, "GDI CloseFigure without path");
                path.push(Cmd::Close)
            }
            62..=64 => {
                r.take(16)?;
                ensure!(!collecting, "unfinished GDI path");
                dc.draw(
                    reader,
                    std::mem::take(&mut path),
                    IDENTITY,
                    kind != 64,
                    kind != 62,
                )?;
            }
            67 => {
                let op = clip_op(r.dword()?)?;
                clip(reader, Region::path(std::mem::take(&mut path), dc.odd)?, op)?;
            }
            68 => {
                path.clear();
                collecting = false
            }
            75 => region(reader, &mut r)?,
            76 | 77 | 80 | 81 | 114 | 116 => bitmap(reader, kind, data, m, &dc)?,
            83 | 84 => text(reader, kind, data, m, &mut dc)?,
            16 | 98 => {
                r.dword()?;
            } // Font mapper flags and ICM selection are host policy.
            _ => bail!("unsupported GDI EMF record {kind}"),
        }
    }
    ensure!(!collecting, "unfinished GDI path");
    Ok(())
}

fn clip_op(mode: u32) -> Result<u32> {
    Ok(match mode {
        1..=4 => mode,
        5 => 0,
        _ => bail!("GDI region operation"),
    })
}
fn region(reader: &mut Reader, r: &mut Input) -> Result<()> {
    let n = r.count(MAX_BYTES)?;
    let op = clip_op(r.dword()?)?;
    if n == 0 && op == 0 {
        reader.state.clip = None;
        return Ok(());
    }
    let mut data = Input(r.take(n)?);
    ensure!(
        data.dword()? == 32 && data.dword()? == 1,
        "GDI region header"
    );
    let count = data.count(8192 / 5)?;
    data.take(20)?;
    let mut cmds = vec![];
    for _ in 0..count {
        cmds.extend(geo::gdi_rectangle(data.box_l()?));
    }
    clip(reader, Region::path(cmds, false)?, op)
}

fn font(r: &mut Input) -> Result<Font> {
    let em = r.coord()?.abs().max(1.);
    r.take(4)?;
    let angle = -r.coord()? / 10.;
    r.take(4)?;
    let mut style = u32::from(r.dword()? >= 600);
    for flag in [2, 4, 8] {
        if r.byte()? != 0 {
            style |= flag;
        }
    }
    let charset = r.byte()?;
    r.take(4)?;
    let family = r.string(32)?.split('\0').next().unwrap_or("").to_owned();
    Ok(Font {
        family,
        em,
        style,
        angle,
        charset,
    })
}

fn block(data: &[u8], start: usize, len: usize) -> Result<&[u8]> {
    data.get(start..)
        .and_then(|s| s.get(..len))
        .context("GDI record offset")
}

fn text(reader: &mut Reader, kind: u32, data: &[u8], m: Affine2, dc: &mut Dc) -> Result<()> {
    let mut r = Input(&data[8..]);
    r.take(28)?;
    let mut origin = r.xy()?;
    if dc.align & 1 != 0 {
        origin = dc.position
    }
    let n = r.count(65536)?;
    let offset = r.count(data.len())?;
    let flags = r.dword()?;
    let rect = if flags & 0x100 == 0 {
        r.box_l()?
    } else {
        [0.; 4]
    };
    let advances = r.count(data.len())?;
    if flags & 2 != 0 {
        reader.path(
            geo::gdi_rectangle(rect),
            false,
            Some(solid(dc.background)),
            None,
            None,
            m,
        )?;
    }
    if n == 0 {
        return Ok(());
    }
    let indices = flags & 16 != 0;
    let wide = kind == 84 || indices;
    let bytes = block(data, offset, n * if wide { 2 } else { 1 })?;
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    let text = if indices {
        String::new()
    } else if wide {
        String::from_utf16(&units)?
    } else {
        let encoding = match dc.font.charset {
            128 => encoding_rs::SHIFT_JIS,
            129 => encoding_rs::EUC_KR,
            134 => encoding_rs::GBK,
            136 => encoding_rs::BIG5,
            _ => encoding_rs::WINDOWS_1252,
        };
        encoding.decode_without_bom_handling(bytes).0.into_owned()
    };
    let em = dc.font.em;
    let mut end = [0.; 2];
    let mut positions = vec![];
    if advances != 0 {
        let mut dx = Input(block(
            data,
            advances,
            n * if flags & 0x2000 != 0 { 8 } else { 4 },
        )?);
        for _ in 0..n {
            positions.push(end);
            end[0] += dx.coord()?;
            if flags & 0x2000 != 0 {
                end[1] += dx.coord()?
            }
        }
    }
    let driver = if indices
        || (wide && advances != 0 && !units.iter().any(|u| (0xd800..=0xdfff).contains(u)))
    {
        if advances == 0 {
            positions.push([0.; 2]);
        }
        Some(DriverGlyphs {
            values: units,
            positions,
            cmap: !indices,
            realized: advances == 0,
            matrix: IDENTITY,
        })
    } else {
        None
    };
    let run = (reader.layout)(MetafileText {
        family: dc.font.family.clone(),
        em,
        style: dc.font.style,
        text,
        bounds: [0.; 4],
        alignment: [0; 2],
        rtl: dc.align & 256 != 0 || flags & 128 != 0,
        vertical: false,
        no_wrap: true,
        driver,
    })?;
    if run.commands.is_empty() {
        return Ok(());
    }
    let [bx, by, bw, bh] = geo::fill_bounds(&run.commands, IDENTITY)?;
    if advances == 0 {
        end[0] = bw;
    }
    let dx = match dc.align & 6 {
        6 => -end[0] / 2.,
        2 => -end[0],
        _ => 0.,
    };
    let dy = match dc.align & 24 {
        24 => 0.,
        8 => -by - bh,
        _ => -by,
    };
    let local = geo::append_affine(geo::translation(dx, dy)?, geo::rotation(dc.font.angle)?)?;
    let transform = geo::append_affine(
        geo::append_affine(local, geo::translation(origin[0], origin[1])?)?,
        m,
    )?;
    let old = reader.state.clip.clone();
    if flags & 4 != 0 {
        clip(
            reader,
            Region::path(geo::gdi_rectangle(rect), false)?.mapped(m)?,
            1,
        )?;
    }
    if dc.opaque && flags & 2 == 0 {
        reader.path(
            geo::gdi_rectangle([bx, by, end[0].max(bw), bh]),
            false,
            Some(solid(dc.background)),
            None,
            None,
            transform,
        )?;
    }
    let bold = if run.embolden > 0. {
        stroke(0, run.embolden, solid(dc.text), vec![])?
    } else {
        None
    };
    reader.path(
        run.commands,
        false,
        Some(solid(dc.text)),
        bold,
        None,
        transform,
    )?;
    reader.state.clip = old;
    if dc.align & 1 != 0 {
        dc.position = geo::transform_point(
            geo::append_affine(
                geo::rotation(dc.font.angle)?,
                geo::translation(origin[0], origin[1])?,
            )?,
            end,
        );
    }
    Ok(())
}

fn raster_mode(reader: &mut Reader, dc: &Dc, code: u32) -> Result<()> {
    let table = (code >> 16) as u8;
    if table == 0xcc {
        return Ok(());
    }
    let pattern = match &dc.brush {
        Some(Brush::Solid { color }) => [color[0], color[1], color[2]],
        Some(Brush::Hatch { fore, .. }) => [fore[0], fore[1], fore[2]],
        _ => [0; 3],
    };
    let pass = reader
        .recording
        .passes
        .last_mut()
        .context("missing raster pass")?;
    let index = pass
        .nodes
        .len()
        .checked_sub(1)
        .context("missing raster node")?;
    pass.raster.insert(
        index,
        crysirror_core::vector_scene::VectorBlend::RasterOp { table, pattern },
    );
    Ok(())
}
fn bitmap(reader: &mut Reader, kind: u32, data: &[u8], m: Affine2, dc: &Dc) -> Result<()> {
    let mut r = Input(&data[8..]);
    r.take(16)?;
    let [x, mut y] = r.xy()?;
    let mut scans = None;
    let mut blend = 0x00cc0020;
    let (mut dst, mut src, mut span);
    if kind == 80 || kind == 81 {
        src = r.xy()?;
        span = r.xy()?;
        dst = span;
    } else {
        dst = r.xy()?;
        span = dst;
        blend = r.dword()?;
        src = r.xy()?;
        let source_transform = r.floats()?;
        r.take(4)?;
        ensure!(r.dword()? == 0, "GDI indexed palette");
        if matches!(kind, 76 | 77) && matches!(blend, 0x00000042 | 0x00ff0062 | 0x00f00021) {
            let rect = geo::gdi_rectangle([x, y, dst[0], dst[1]]);
            let fill = match blend {
                0x42 => Some(solid([0, 0, 0, 255])),
                0xff0062 => Some(solid([255; 4])),
                _ => dc.brush.clone(),
            };
            return if fill.is_some() {
                reader.path(rect, false, fill, None, None, m)
            } else {
                Ok(())
            };
        }
        let table = (blend >> 16) as u8;
        if matches!(kind, 76 | 77) && (table ^ (table >> 2)) & 0x33 == 0 {
            // Source-independent operations do not require a packed DIB.
            if table == 0xaa {
                return Ok(());
            }
            reader.path(
                geo::gdi_rectangle([x, y, dst[0], dst[1]]),
                false,
                Some(solid([0, 0, 0, 255])),
                None,
                None,
                m,
            )?;
            return raster_mode(reader, dc, blend);
        }
        ensure!(source_transform == IDENTITY, "GDI transformed source DC");
    }
    let off = r.count(data.len())?;
    let len = r.count(data.len())?;
    let bits = r.count(data.len())?;
    let n = r.count(data.len())?;
    let info = block(data, off, len)?;
    let pixels = block(data, bits, n)?;
    if kind == 80 || kind == 81 {
        ensure!(r.dword()? == 0, "GDI indexed palette");
        if kind == 81 {
            blend = r.dword()?;
            dst = r.xy()?
        } else {
            let start = r.dword()?;
            let lines = r.dword()?;
            if lines == 0 {
                return Ok(());
            }
            scans = Some((start, lines));
        }
    } else if kind != 76 {
        span = r.xy()?;
    }
    let mut bmi = Input(info);
    ensure!(bmi.dword()? >= 40, "GDI bitmap header");
    let (w, h) = (bmi.dword()?, bmi.dword()? as i32);
    let mut height = h.unsigned_abs();
    let length = crate::rgba_len(w, height)?;
    ensure!(
        length <= MAX_BYTES && bmi.word()? == 1,
        "GDI bitmap dimensions"
    );
    let depth = bmi.word()?;
    let codec = bmi.dword()?;
    ensure!(matches!(codec, 0..=3), "unsupported DIB codec");
    // EMR_SETDIBITSTODEVICE can carry just the selected physical rows.
    // Crop in scan order before BMP decoding reverses a bottom-up bitmap.
    let mut partial = None;
    if let Some((start, lines)) = scans {
        ensure!(start <= height && lines <= height - start, "GDI scan range");
        if start != 0 || lines != height {
            ensure!(
                matches!(codec, 0 | 3) && matches!(depth, 1 | 4 | 8 | 16 | 24 | 32),
                "compressed partial DIB"
            );
            let pitch = usize::try_from((u64::from(w) * u64::from(depth)).div_ceil(32) * 4)?;
            let full = pitch.checked_mul(height as usize).context("DIB pitch")?;
            let offset = if pixels.len() >= full {
                start as usize * pitch
            } else {
                0
            };
            let rows = block(pixels, offset, lines as usize * pitch)?;
            let mut header = info.to_vec();
            ensure!(header.len() >= 40, "GDI short bitmap header");
            let signed = if h < 0 { -(lines as i32) } else { lines as i32 };
            header[8..12].copy_from_slice(&signed.to_le_bytes());
            header[20..24].copy_from_slice(&(rows.len() as u32).to_le_bytes());
            let lo = src[1].max(start as f32);
            let hi = (src[1] + span[1]).min((start + lines) as f32);
            if lo >= hi {
                return Ok(());
            }
            y += if h < 0 {
                lo - src[1]
            } else {
                src[1] + span[1] - hi
            };
            src[1] = lo - start as f32;
            span[1] = hi - lo;
            dst[1] = span[1];
            height = lines;
            partial = Some((header, rows));
        }
    }
    let (info, pixels) = partial
        .as_ref()
        .map_or((info, pixels), |(header, rows)| (header.as_slice(), *rows));
    let n = pixels.len();
    let mut file = b"BM".to_vec();
    for value in [14 + len + n, 0, 14 + len] {
        file.extend((value as u32).to_le_bytes())
    }
    file.extend(info);
    file.extend(pixels);
    let mut image = crate::decode_standard(&file)?;
    ensure!(
        [w, height] == [image.width, image.height],
        "GDI bitmap header mismatch"
    );
    let [op, flags, opacity, alpha] = blend.to_le_bytes();
    if kind == 114 {
        ensure!(
            op == 0 && flags == 0 && (alpha == 0 || (alpha == 1 && depth == 32 && codec == 0)),
            "GDI alpha format"
        );
        if alpha != 0 {
            ensure!(pixels.len() >= length, "short GDI alpha bitmap");
            for (i, p) in image.rgba.chunks_exact_mut(4).enumerate() {
                let row = i / w as usize;
                let row = if h < 0 {
                    row
                } else {
                    height as usize - 1 - row
                };
                let a = pixels[(row * w as usize + i % w as usize) * 4 + 3];
                for c in &mut p[..3] {
                    *c = if a == 0 {
                        0
                    } else {
                        ((u32::from(*c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                    };
                }
                p[3] = a;
            }
        }
    }
    for p in image.rgba.chunks_exact_mut(4) {
        if kind == 116 {
            p[3] = if p[..3] == blend.to_le_bytes()[..3] {
                0
            } else {
                255
            };
        } else if kind != 114 || alpha == 0 {
            p[3] = 255;
        }
        if kind == 114 {
            p[3] = ((u16::from(p[3]) * u16::from(opacity) + 127) / 255) as u8;
        }
    }
    if span.contains(&0.) || dst.contains(&0.) {
        return Ok(());
    }
    if h > 0 && matches!(kind, 80 | 81) {
        src[1] = height as f32 - src[1] - span[1];
    }
    let [sx, sy] = src;
    let [sw, sh] = span;
    let [dw, dh] = dst;
    let left = sx.min(sx + sw).max(0.);
    let top = sy.min(sy + sh).max(0.);
    let cw = sx.max(sx + sw).min(w as f32) - left;
    let ch = sy.max(sy + sh).min(height as f32) - top;
    if cw <= 0. || ch <= 0. {
        return Ok(());
    }
    let transform = geo::append_affine(
        [
            dw / sw,
            0.,
            0.,
            dh / sh,
            x + (left - sx) * dw / sw,
            y + (top - sy) * dh / sh,
        ],
        m,
    )?;
    let size = [w, height];
    let input = ImageInput::Encoded {
        name: "embedded".into(),
        bytes: crate::encode_png_pixels(w, height, &image.rgba)?.into(),
        size,
    };
    let brush = Brush::Texture {
        id: 0,
        source: [left, top, cw, ch],
        wrap: Wrap::Clamp,
        transform: IDENTITY,
        smoothing: reader.state.smooth,
    };
    reader.path(
        geo::gdi_rectangle([0., 0., cw, ch]),
        false,
        Some(brush),
        None,
        Some((input, size)),
        transform,
    )?;
    if matches!(kind, 76 | 77 | 81) {
        raster_mode(reader, dc, blend)?;
    }
    Ok(())
}
