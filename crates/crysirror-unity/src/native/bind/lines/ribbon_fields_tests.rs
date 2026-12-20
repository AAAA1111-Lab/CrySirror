// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::bind::values::{self, Curve, Key};

fn fields_fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_RIBBON_FIELDS_FIXTURE")
            .context("exact width/color fixture root")?,
    ))
}

#[test]
#[ignore = "requires exact official Mono assemblies and authored curve/gradient scenes"]
fn unity_mono_ribbon_fields_public_player() -> Result<()> {
    let root = fields_fixture()?;
    let text = player_log(&root)?;
    let markers = text
        .lines()
        .filter_map(|s| s.strip_prefix("CRYS-RIBBON-FIELDS:"))
        .collect::<Vec<_>>();
    assert_eq!(
        markers,
        [
            "awake",
            "line-width-color-baked",
            "trail-width-color-baked",
            "enable",
            "start",
        ],
        "{text}"
    );
    ensure!(!text.contains("Ribbon fields mismatch"), "{text}");
    println!("{root:?}: {}", markers.join(" -> "));
    Ok(())
}

fn original_curve() -> Curve {
    Curve {
        keys: [
            Key {
                time: 0.,
                value: 0.5,
                ..Default::default()
            },
            Key {
                time: 0.5,
                value: 1.25,
                in_tangent: 0.125,
                out_tangent: 0.75,
                ..Default::default()
            },
            Key {
                time: 1.,
                value: 0.25,
                ..Default::default()
            },
        ]
        .to_vec(),
        ..Default::default()
    }
}
fn original_gradient() -> GradientData {
    GradientData {
        colors: vec![
            ([0.2, 0.25, 0.3], 0.),
            ([0.1, 0.6, 0.2], 32768. / 65535.),
            ([0.8, 0.2, 0.4], 1.),
        ],
        alphas: vec![(0.4, 0.), (0.7, 32768. / 65535.), (0.8, 1.)],
        mode: 0,
    }
}
const WIDTH_CURVE: &str = "m_Parameters.widthCurve";
const COLOR_GRADIENT: &str = "m_Parameters.colorGradient";
fn curve_fields(c: &Curve) -> managed::Value {
    managed::Value::Struct(bind::particles::curve_fields(c))
}
fn rgba(a: &[f32; 4], b: &[f32; 4]) {
    for (&x, &y) in a.iter().zip(b) {
        near(x, y);
    }
}

#[test]
#[ignore = "requires exact original CIL and existing real authored-key CPU bake output"]
fn unity_mono_ribbon_fields_original_cil_and_vertices() -> Result<()> {
    let root = fields_fixture()?;
    let version = root
        .file_name()
        .and_then(|p| p.to_str())
        .context("release key")?;
    let mut s = Session::new(&root, version)?;
    let curve = original_curve();
    let gradient = original_gradient();
    store_positions(&s.e, s.lid, &[Vec3::ZERO, Vec3::X, Vec3::X * 2.])?;
    s.trail_push(Vec3::ZERO)?;
    s.trail_push(Vec3::X)?;
    s.trail_push(Vec3::X * 2.)?;
    for (owner, id) in [(LR, s.lid), (TR, s.tid)] {
        props::update_fields(&s.e, id, |f| {
            props::set_field(f, WIDTH_CURVE, curve_fields(&curve));
            props::set_field(
                f,
                COLOR_GRADIENT,
                managed::Value::Struct(gradient_fields(&gradient)),
            );
            props::set_field(f, "m_WidthMultiplier", managed::Value::Float(2.));
            props::set_field(
                f,
                "m_Parameters.widthMultiplier",
                managed::Value::Float(99.),
            );
        })?;
        s.prop(owner, "alignment", Value::I32(1))?;
        let before = s.bake(owner, false)?;
        assert_eq!(
            (before.positions.len(), before.submeshes[0].indices.len()),
            (6, 12)
        );
        let width_at = |d: &MeshData, i: usize| d.positions[i].distance(d.positions[i + 1]);
        near(width_at(&before, 0), 1.);
        near(width_at(&before, 2), 2.5);
        near(width_at(&before, 4), 0.5);
        s.prop(owner, "startWidth", Value::F32(3.5))?;
        s.prop(owner, "endWidth", Value::F32(2.5))?;
        let start = s.e.layouts.new_color(&mut s.vm, [2., -0.2, 0.5, 0.25])?;
        let end = s.e.layouts.new_color(&mut s.vm, [0.05, 1., 0.75, 0.8])?;
        s.call(owner, "set_startColor", &[start])?;
        s.call(owner, "set_endColor", &[end])?;
        let expect_start = [1., 0., 128. / 255., 64. / 255.];
        let expect_end = [13. / 255., 1., 191. / 255., 204. / 255.];
        for (n, expected) in [
            ("get_startColor", expect_start),
            ("get_endColor", expect_end),
        ] {
            let result = s.call(owner, n, &[])?.context("original Color value")?;
            rgba(&s.e.layouts.color(&mut s.vm, &result)?, &expected);
        }
        let after = s.bake(owner, false)?;
        near(width_at(&after, 0), 3.5);
        near(width_at(&after, 2), 2.5);
        near(width_at(&after, 4), 2.5);
        rgba(&after.colors[0], &expect_start);
        rgba(&after.colors[2], &before.colors[2]);
        rgba(&after.colors[4], &expect_end);
        let f = props::component_fields(&s.e, id)?.0;
        let Some(managed::Value::Struct(new)) = props::field(&f, WIDTH_CURVE) else {
            panic!("curve not stored")
        };
        let c = values::curve_from_fields(new);
        assert_eq!(c.keys.len(), 3);
        assert_eq!(c.keys[1], curve.keys[1]);
        let leaf =
            s.vm.find_method(s.core, owner, "set_startColor_Injected", 2)?;
        let rhs = Value::NativeInt(1);
        assert!(
            s.vm.invoke(leaf, &[Value::NativeInt(id as isize), rhs])
                .is_err()
        );
        assert_eq!(
            props::field(&props::component_fields(&s.e, id)?.0, COLOR_GRADIENT),
            props::field(&f, COLOR_GRADIENT)
        );
        props::update_fields(&s.e, id, |f| {
            props::set_field(f, "m_WidthMultiplier", managed::Value::Float(0.))
        })?;
        assert!(
            s.call(owner, "set_endWidth", &[Value::F32(3.)])
                .unwrap_err()
                .to_string()
                .contains("unsupported ribbon endpoint")
        );
        assert_eq!(
            props::field(&props::component_fields(&s.e, id)?.0, WIDTH_CURVE),
            props::field(&f, WIDTH_CURVE)
        );
    }
    let mut one = original_curve();
    one.keys.truncate(1);
    let mut g = original_gradient();
    g.colors.truncate(1);
    g.alphas.truncate(1);
    props::update_fields(&s.e, s.lid, |f| {
        props::set_field(f, "m_WidthMultiplier", managed::Value::Float(2.));
        props::set_field(f, WIDTH_CURVE, curve_fields(&one));
        props::set_field(
            f,
            COLOR_GRADIENT,
            managed::Value::Struct(gradient_fields(&g)),
        );
    })?;
    s.prop(LR, "endWidth", Value::F32(3.))?;
    let end = s.e.layouts.new_color(&mut s.vm, [0., 1., 0., 1.])?;
    s.call(LR, "set_endColor", &[end])?;
    let f = props::component_fields(&s.e, s.lid)?.0;
    let Some(managed::Value::Struct(curve)) = props::field(&f, WIDTH_CURVE) else {
        panic!("missing curve")
    };
    let c = values::curve_from_fields(curve);
    assert_eq!(c.keys[0], one.keys[0]);
    assert_eq!(
        (c.keys.len(), c.keys[1].time, c.keys[1].value),
        (2, 1., 1.5)
    );
    let Some(managed::Value::Struct(gradient)) = props::field(&f, COLOR_GRADIENT) else {
        panic!("missing gradient")
    };
    let gc = values::gradient_from_fields(gradient);
    assert_eq!(gc.colors.len(), 2);
    assert_eq!(gc.alphas.len(), 2);
    assert_eq!(gc.colors[1], ([0., 1., 0.], 1.));
    assert_eq!(gc.alphas[1], (1., 1.));
    let baked = s.bake(LR, false)?;
    near(baked.positions[4].distance(baked.positions[5]), 3.);
    rgba(&baked.colors[4], &[0., 1., 0., 1.]);
    println!(
        "{version}: two renderers; six endpoints changed the actual Mesh width/color with interior keys unchanged; one-key t=1 append tested; wrong types/factor preserve state"
    );
    Ok(())
}
