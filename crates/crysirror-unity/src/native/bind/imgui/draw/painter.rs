// SPDX-License-Identifier: MPL-2.0
//! UIElements 2018 StylePainter. All primitives enter the same clip and
//! submission queue as IMGUI. Text measurement uses the glyph layout used
//! by the rendering pass, including rich spans and line breaks.
use super::*;
use crate::native::math::f32_arg;
const PAINTER: &str = "UnityEngine.StylePainter";
fn check(e: &Engine, vm: &mut Runtime, v: &Value) -> R<()> {
    let key = ptr(vm, v)?;
    if e.bags()?.painters.get(&key) != Some(&PAINTER) {
        return Err(host("disposed StylePainter"));
    }
    Ok(())
}
fn label(vm: &Runtime, s: &Value) -> R<String> {
    if s.is_null() {
        Ok(String::new())
    } else {
        crate::native::text(vm, s)
    }
}
fn font(e: &Engine, vm: &mut Runtime, v: &Value) -> R<Value> {
    if v.is_null() {
        text::builtin_font(e, vm)
    } else {
        Ok(v.clone())
    }
}
fn submit(e: &Engine, texture: Option<i32>, polys: Vec<Vec<Corner>>) -> R<()> {
    let h = screen_height(e);
    let mut g = gui(e)?;
    let mut output = Vec::with_capacity(polys.len());
    for mut poly in polys {
        for v in &mut poly {
            v.p = to_screen(&g, h, v.p);
        }
        output.push(poly);
    }
    record(&mut g, h, texture, output);
    Ok(())
}
// Round each corner in local space. Six chords per quarter turn; the
// nine-slice UV mapping is piecewise affine, including clipped corners.
fn outline([x, y, w, h]: [f32; 4], r: [f32; 4]) -> Vec<Vec2> {
    let mut out = vec![];
    for (i, (cx, cy, sx, sy)) in [
        (x, y, 1., 1.),
        (x + w, y, -1., 1.),
        (x + w, y + h, -1., -1.),
        (x, y + h, 1., -1.),
    ]
    .into_iter()
    .enumerate()
    {
        let radius = r[i].max(0.).min(w.min(h) * 0.5);
        if radius <= 0. {
            out.push(Vec2::new(cx, cy));
            continue;
        }
        for j in 0..=6 {
            let angle = std::f32::consts::FRAC_PI_2 * (i as f32 + 2. + j as f32 / 6.);
            out.push(Vec2::new(
                cx + radius * (sx + angle.cos()),
                cy + radius * (sy + angle.sin()),
            ));
        }
    }
    out
}
fn shape(
    r: [f32; 4],
    uv: [f32; 4],
    color: Vec4,
    widths: [f32; 4],
    radii: [f32; 4],
    slices: [i32; 4],
    dim: (i32, i32),
) -> Vec<Vec<Corner>> {
    let [x, y, w, h] = r;
    if !(w > 0. && h > 0.) {
        return vec![];
    }
    let [l, t, right, b] = widths.map(|v| v.max(0.));
    let inner = [x + l, y + t, w - l - right, h - t - b];
    let border = (l + t + right + b) > 0. && inner[2] > 0. && inner[3] > 0.;
    let outer = outline(r, radii);
    let polys = if border {
        let ir = [l.max(t), t.max(right), right.max(b), b.max(l)];
        let mut inside = vec![];
        for (i, (cx, cy, sx, sy)) in [
            (inner[0], inner[1], 1., 1.),
            (x + w - right, inner[1], -1., 1.),
            (x + w - right, y + h - b, -1., -1.),
            (inner[0], y + h - b, 1., -1.),
        ]
        .into_iter()
        .enumerate()
        {
            let radius = (radii[i] - ir[i]).max(0.).min(inner[2].min(inner[3]) * 0.5);
            for j in 0..=if radii[i] > 0. { 6 } else { 0 } {
                let angle = std::f32::consts::FRAC_PI_2 * (i as f32 + 2. + j as f32 / 6.);
                inside.push(Vec2::new(
                    cx + radius * (sx + angle.cos()),
                    cy + radius * (sy + angle.sin()),
                ));
            }
        }
        (0..outer.len())
            .map(|i| {
                let j = (i + 1) % outer.len();
                vec![outer[i], outer[j], inside[j], inside[i]]
            })
            .collect()
    } else {
        vec![outer]
    };
    let mut out = vec![];
    let cells = nine_slice(&Gui::default(), 0., r, uv, slices, dim, color);
    for cell in cells {
        let min = Vec2::new(cell[0].p.x, -cell[0].p.y);
        let max = Vec2::new(cell[2].p.x, -cell[2].p.y);
        if max.x <= min.x || max.y <= min.y {
            continue;
        }
        for poly in &polys {
            let corners = poly
                .iter()
                .map(|&p| Corner {
                    p,
                    color,
                    uv: cell[0].uv + (p - min) / (max - min) * (cell[2].uv - cell[0].uv),
                })
                .collect();
            let clipped = clip_polygon(corners, [min.x, min.y, max.x, max.y]);
            if clipped.len() >= 3 {
                out.push(clipped)
            }
        }
    }
    out
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for owner in [PAINTER, "UnityEngine.ObjectGUIState"] {
        on(
            vm,
            e,
            owner,
            &["Internal_Create"],
            0,
            true,
            move |e, _, _| {
                let mut b = e.bags()?;
                let key = b.allocate();
                b.painters.insert(key, owner);
                Ok(Some(Value::NativeInt(key)))
            },
        );
        on(
            vm,
            e,
            owner,
            &["Internal_Destroy"],
            1,
            true,
            move |e, _, a| {
                let key = a[0].as_native_int()?;
                if key != 0 {
                    let mut b = e.bags()?;
                    if b.painters.get(&key) != Some(&owner) {
                        return Err(host("invalid GUI state handle"));
                    }
                    b.painters.remove(&key);
                }
                Ok(None)
            },
        );
    }
    for (axis, name) in ["ComputeTextWidth", "ComputeTextHeight"]
        .into_iter()
        .enumerate()
    {
        on(vm, e, PAINTER, &[name], 8, false, move |e, vm, a| {
            check(e, vm, &a[0])?;
            let s = label(vm, &a[1])?;
            let width = f32_arg(&a[2])?;
            let f = font(e, vm, &a[4])?;
            let measured = text::gui_metrics(
                e,
                vm,
                &f,
                &s,
                a[5].as_i32()?,
                a[6].as_i32()? as u8,
                bool_arg(&a[8])?,
                bool_arg(&a[3])? && width > 0.,
                a[7].as_i32()?,
                Vec2::new(width, 0.),
                None,
            )?;
            Ok(Some(Value::F32(measured[axis])))
        });
    }
    on(
        vm,
        e,
        PAINTER,
        &["GetCursorPosition_Injected"],
        10,
        false,
        |e, vm, a| {
            check(e, vm, &a[0])?;
            let s = label(vm, &a[1])?;
            let f = font(e, vm, &a[2])?;
            let width = f32_arg(&a[6])?;
            let [x, y, w, h] = e.layouts.rect(vm, &a[8])?;
            let index = a[9].as_i32()?.max(0) as usize;
            let p = text::gui_metrics(
                e,
                vm,
                &f,
                &s,
                a[3].as_i32()?,
                a[4].as_i32()? as u8,
                bool_arg(&a[7])?,
                width > 0.,
                a[5].as_i32()?,
                Vec2::new(if width > 0. { width } else { w }, h),
                Some(index),
            )?;
            e.layouts.put_vec2(vm, &a[10], Vec2::new(x, y) + p)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        PAINTER,
        &["DrawRect_Injected"],
        4,
        false,
        |e, vm, a| {
            check(e, vm, &a[0])?;
            let rect = e.layouts.rect(vm, &a[1])?;
            let c = Vec4::from_array(e.layouts.color(vm, &a[2])?);
            let polys = shape(
                rect,
                [0., 0., 1., 1.],
                c,
                e.layouts.vec4(vm, &a[3])?.to_array(),
                e.layouts.vec4(vm, &a[4])?.to_array(),
                [0; 4],
                (1, 1),
            );
            submit(e, None, polys)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        PAINTER,
        &["DrawTexture_Injected"],
        11,
        false,
        |e, vm, a| {
            check(e, vm, &a[0])?;
            let id = e.world()?.id(&a[2])?;
            let rect = e.layouts.rect(vm, &a[1])?;
            let uv = e.layouts.rect(vm, &a[3])?;
            let mut c = Vec4::from_array(e.layouts.color(vm, &a[4])?);
            if bool_arg(&a[11])? {
                c = Vec4::from((c.truncate() * c.w, c.w));
            }
            let slices = [
                a[7].as_i32()?,
                a[9].as_i32()?,
                a[8].as_i32()?,
                a[10].as_i32()?,
            ];
            let polys = shape(
                rect,
                uv,
                c,
                e.layouts.vec4(vm, &a[5])?.to_array(),
                e.layouts.vec4(vm, &a[6])?.to_array(),
                slices,
                texture_size(e, id)?,
            );
            submit(e, Some(id), polys)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        PAINTER,
        &["DrawText_Injected"],
        11,
        false,
        |e, vm, a| {
            check(e, vm, &a[0])?;
            let [x, y, w, h] = e.layouts.rect(vm, &a[1])?;
            let s = label(vm, &a[2])?;
            let f = font(e, vm, &a[3])?;
            let tint = Vec4::from_array(e.layouts.color(vm, &a[6])?);
            let wrap = bool_arg(&a[8])?;
            let width = f32_arg(&a[9])?;
            let Some((atlas, glyphs)) = text::gui_text(
                e,
                vm,
                &f,
                &s,
                a[4].as_i32()?,
                a[5].as_i32()? as u8,
                bool_arg(&a[10])?,
                wrap,
                a[7].as_i32()?,
                Vec2::new(if wrap && width > 0. { width } else { w }, h),
            )?
            else {
                return Ok(None);
            };
            let clipped = a[11].as_i32()? == 1;
            let polys = glyphs
                .into_iter()
                .map(|quad| {
                    let polys = quad
                        .into_iter()
                        .map(|(p, uv, run)| Corner {
                            p: Vec2::new(x + p.x, y - p.y),
                            uv,
                            color: tint * Vec4::from_array(run.map(|c| c as f32 / 255.)),
                        })
                        .collect();
                    if clipped {
                        clip_polygon(polys, [x, y, x + w, y + h])
                    } else {
                        polys
                    }
                })
                .collect();
            submit(e, Some(atlas), polys)?;
            Ok(None)
        },
    );
}
#[test]
fn rounded_border_and_slice_uvs() {
    let p = shape(
        [1., 2., 40., 20.],
        [0., 0., 1., 1.],
        Vec4::ONE,
        [2.; 4],
        [4., 2., 0., 4.],
        [0; 4],
        (1, 1),
    );
    assert_eq!(p.len(),22);
    // There are two four-pixel corners on the left. Both have inner
    // radius two. Neither reaches the outer square corner.
    for y in [2.,22.] {
        assert!(p.iter().flatten().all(|c| (c.p-Vec2::new(1.,y)).length()>1.5));
    }
    for c in p.iter().flatten() {
        assert!(
            c.p.x <= 3.01
                || c.p.x >= 38.99
                || c.p.y <= 4.01
                || c.p.y >= 19.99
                || (c.p - Vec2::new(5., 6.)).length() <= 2.01
                || (c.p - Vec2::new(5., 18.)).length() <= 2.01
        );
    }
    let p = shape(
        [0., 0., 80., 60.],
        [0., 0., 1., 1.],
        Vec4::ONE,
        [0.; 4],
        [0.; 4],
        [4; 4],
        (16, 16),
    );
    assert_eq!(p.len(), 9);
    assert!(
        p.iter()
            .flatten()
            .any(|v| (v.uv - Vec2::new(0.25, 0.75)).length() < 0.001)
    );
}
