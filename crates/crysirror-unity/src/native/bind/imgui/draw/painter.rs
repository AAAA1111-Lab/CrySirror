// SPDX-License-Identifier: MPL-2.0
//! UIElements 2018 StylePainter. All primitives enter the same clip and
//! submission queue as IMGUI. Text measurement uses the glyph layout used
//! by the rendering pass, including rich spans and line breaks.
use super::*;
use crate::native::math::f32_arg;
const PAINTER: &str = "UnityEngine.StylePainter";
// The 2017 player allocates a stateless one-byte painter and only tests
// m_Ptr for initialization. In the interpreter this is a VM-private tag,
// not an address, and has no external allocation or lifetime.
const LEGACY_PAINTER: isize = -1;
fn legacy(e: &Engine) -> bool {
    e.unity_version == "2017.4.24f1"
}
fn check(e: &Engine, vm: &mut Runtime, v: &Value) -> R<()> {
    let key = ptr(vm, v)?;
    if legacy(e) && key == LEGACY_PAINTER {
        return Ok(());
    }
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
    if legacy(e) {
        // EC Windows player RVA 0x8463b0 calls the one-byte allocator;
        // its constructor at 0xa6a6d0 simply returns the pointer unchanged.
        on(vm, e, PAINTER, &["Init"], 0, false, |_, vm, a| {
            vm.set_field(a[0].as_object()?, "m_Ptr", Value::NativeInt(LEGACY_PAINTER))?;
            Ok(None)
        });
    }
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
        let ec_name = format!("{name}_Internal");
        let names: &[&str] = if legacy(e) { &[name, &ec_name] } else { &[name] };
        on(vm, e, PAINTER, names, 8, false, move |e, vm, a| {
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
    let cursor = |e: &Engine, vm: &mut Runtime, a: &[Value]| {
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
    };
    on(vm, e, PAINTER, &["GetCursorPosition_Injected"], 10, false, cursor);
    if legacy(e) {
        on(vm, e, PAINTER, &["INTERNAL_CALL_GetCursorPosition_Internal"], 11, true, cursor);
    }
    let rect = |e: &Engine, vm: &mut Runtime, a: &[Value]| {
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
    };
    on(vm, e, PAINTER, &["DrawRect_Injected"], 4, false, rect);
    if legacy(e) {
        on(vm, e, PAINTER, &["INTERNAL_CALL_DrawRect_Internal"], 5, true, rect);
    }
    let texture = |e: &Engine, vm: &mut Runtime, a: &[Value]| {
        check(e, vm, &a[0])?;
        let id = e.world()?.id(&a[2])?;
        let rect = e.layouts.rect(vm, &a[1])?;
        let uv = e.layouts.rect(vm, &a[3])?;
        let mut c = Vec4::from_array(e.layouts.color(vm, &a[4])?);
        if !legacy(e) && bool_arg(&a[11])? {
            c = Vec4::from((c.truncate() * c.w, c.w));
        }
        // Both managed ABIs pass L,T,R,B; nine_slice accepts L,R,T,B.
        let slices = [a[7].as_i32()?, a[9].as_i32()?, a[8].as_i32()?, a[10].as_i32()?];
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
    };
    on(vm, e, PAINTER, &["DrawTexture_Injected"], 11, false, texture);
    if legacy(e) {
        on(vm, e, PAINTER, &["INTERNAL_CALL_DrawTexture_Internal"], 11, true, texture);
    }
    let text = |e: &Engine, vm: &mut Runtime, a: &[Value]| {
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
    };
    on(vm, e, PAINTER, &["DrawText_Injected"], 11, false, text);
    if legacy(e) {
        on(vm, e, PAINTER, &["INTERNAL_CALL_DrawText_Internal"], 12, true, text);
    }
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

#[test]
#[ignore = "requires original EC 2017.4.24f1 modules in UNITY_MODULES_2017"]
fn installed_ec_legacy_style_painter_draws_a_colored_rectangle() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in ["mscorlib", "UnityEngine.CoreModule", "UnityEngine.TextRenderingModule"] {
        vm.load_assembly(&std::fs::read(dir.join(format!("{name}.dll")))?)?;
    }
    let imgui = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.IMGUIModule.dll"))?)?;
    let e = crate::native::session::empty_engine("2017.4.24f1", [640, 480]);
    crate::native::session::mount_test_assets(&e, &dir, "legacy-style-painter")?;
    crate::native::bind::install(&mut vm, &e);
    let obj = vm.new_object(&vm.find_type(imgui, PAINTER)?)?;
    let _root = vm.root(obj)?;
    let ctor = vm.find_method(imgui, PAINTER, ".ctor", 0)?;
    vm.invoke(ctor, &[Value::Object(obj)])?;
    assert_eq!(vm.get_field(obj, "m_Ptr")?, Value::NativeInt(LEGACY_PAINTER));
    let draw = vm.find_method(imgui, PAINTER, "DrawRect_Internal", 4)?;
    let rect = e.layouts.new_rect(&mut vm, [10., 15., 30., 20.])?;
    let rgba = [0.125, 0.5, 0.75, 1.];
    let color = e.layouts.new_color(&mut vm, rgba)?;
    let zero4 = e.layouts.make(&mut vm, "UnityEngine.Vector4", &[0.; 4])?;
    let before = gui(&e)?.draws.len();
    vm.invoke(draw, &[Value::Object(obj), rect, color, zero4.clone(), zero4])?;
    {
        let gs = gui(&e)?;
        assert_eq!(gs.draws.len(), before + 1);
        let poly = &gs.draws.last().expect("draw").polys;
        assert!(!poly.is_empty());
        assert!(poly.iter().flatten().all(|v| v.color.to_array() == rgba));
    }
    let painter = Value::Object(obj);
    let tex = vm.new_object(&e.managed_type(&vm, "UnityEngine.Texture2D")?)?;
    let image = Value::Object(tex);
    let id = crate::native::bind::material::create_texture(&e, &mut vm, &image, 32, 32, 4)?;
    let rect = e.layouts.new_rect(&mut vm, [10., 15., 60., 50.])?;
    let uv = e.layouts.new_rect(&mut vm, [0., 0., 1., 1.])?;
    let color = e.layouts.new_color(&mut vm, rgba)?;
    let zero4 = e.layouts.make(&mut vm, "UnityEngine.Vector4", &[0.; 4])?;
    let paint_texture = vm.find_method(imgui, PAINTER, "DrawTexture_Internal", 10)?;
    vm.invoke(paint_texture, &[
        painter.clone(), rect.clone(), image, uv, color.clone(), zero4.clone(), zero4,
        Value::I32(2), Value::I32(7), Value::I32(9), Value::I32(4),
    ])?;
    {
        let gs = gui(&e)?;
        assert_eq!(gs.draws.len(), before + 2);
        let texture = gs.draws.last().unwrap();
        assert_eq!(texture.texture, Some(id));
        assert_eq!(texture.polys.len(), 9);
        // Distinct margins ensure legacy L,T,R,B is mapped correctly.
        assert!(texture.polys.iter().flatten().any(|v| (v.uv.x - 2./32.).abs() < 1e-4));
        assert!(texture.polys.iter().flatten().any(|v| (v.uv.y - 7./32.).abs() < 1e-4
            || (v.uv.y - (1.-7./32.)).abs() < 1e-4));
    }
    let label = Value::Object(vm.string("EC text")?);
    let font = text::builtin_font(&e, &mut vm)?;
    assert!(!font.is_null());
    // Keep the built-in-font diagnostic separate. The shipping manual
    // supplies a true face with usable glyph bytes even when the player
    // only serializes an OS-font descriptor for its built-in Arial.
    let id = e.world()?.id(&font)?;
    eprintln!("EC original default font data: {} bytes", text::font_bytes(&e, id)?.len());
    let game = dir.parent().and_then(std::path::Path::parent).expect("installed root");
    let face = std::fs::read(game.join("manual/img/font/RoundedMplus1c-Medium.ttf"))?;
    assert!(!face.is_empty());
    let ft = vm.new_object(&e.managed_type(&vm, "UnityEngine.Font")?)?;
    let fields = crate::managed::Fields(vec![
        ("m_FontSize".into(), crate::managed::Value::Float(18.)),
        ("m_FontData".into(), crate::managed::Value::Bytes(face)),
    ]);
    crate::native::bind::material::new_asset(&e, &mut vm, ft, text::CLASS_FONT, "EC shipped test font", fields)?;
    let font = Value::Object(ft);
    for method in ["ComputeTextWidth_Internal", "ComputeTextHeight_Internal"] {
        let h = vm.find_method(imgui, PAINTER, method, 8)?;
        let extent = vm.invoke(h, &[
            painter.clone(), label.clone(), Value::F32(400.), Value::I32(0), font.clone(),
            Value::I32(18), Value::I32(0), Value::I32(0), Value::I32(0),
        ])?.expect("text measurement");
        assert!(f32_arg(&extent)? > 0., "{method} reports {extent:?}");
    }
    let cursor = vm.find_method(imgui, PAINTER, "GetCursorPosition_Internal", 9)?;
    let mut points = Vec::new();
    for index in [0, 2] {
        let point = vm.invoke(cursor.clone(), &[
            painter.clone(), label.clone(), font.clone(), Value::I32(18), Value::I32(0),
            Value::I32(0), Value::F32(400.), Value::I32(0), rect.clone(), Value::I32(index),
        ])?.expect("cursor position");
        points.push(e.layouts.vec2(&mut vm, &point)?);
    }
    assert!(points[1].x > points[0].x);
    let draw_text = vm.find_method(imgui, PAINTER, "DrawText_Internal", 11)?;
    vm.invoke(draw_text, &[
        painter, rect, label, font, Value::I32(18), Value::I32(0), color, Value::I32(0),
        Value::I32(0), Value::F32(400.), Value::I32(0), Value::I32(0),
    ])?;
    let gs = gui(&e)?;
    assert_eq!(gs.draws.len(), before + 3);
    let glyphs = gs.draws.last().unwrap();
    assert!(glyphs.texture.is_some() && !glyphs.polys.is_empty());
    Ok(())
}
