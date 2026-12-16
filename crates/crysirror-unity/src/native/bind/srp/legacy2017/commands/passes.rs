// SPDX-License-Identifier: MPL-2.0
//! Unity 2017 native submit-time render pass for a single real RGBA8/D24 pair.
use super::{LegacyCommand, Pending};
use crate::managed::Fields;
use crate::native::{
    Engine, R,
    bind::{props, rendertexture},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value};

pub(in super::super) struct Request {
    w: i32,
    h: i32,
    color: i32,
    depth: i32,
}

pub(in super::super) struct Subpass {
    color: i32,
    read_only_depth: bool,
}

fn invalid(detail: &str) -> crysirror_dotnet::clr::Error {
    host(format!("Unity 2017 render pass unsupported: {detail}"))
}

fn attachment(e: &Engine, v: &Value) -> R<i32> {
    let w = e.world()?;
    let id = w.id(v).map_err(|_| invalid("attachment is missing"))?;
    if w.obj(id)?.class != 1571458007 {
        return Err(invalid("attachment is not a RenderPassAttachment"));
    }
    Ok(id)
}

fn one_color(e: &Engine, vm: &Runtime, v: &Value) -> R<i32> {
    let values = vm.array_values(v)?;
    let [color] = values.as_slice() else {
        return Err(invalid("expected exactly one color attachment"));
    };
    attachment(e, color)
}

pub(super) fn begin(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    super::context::validate(e, a[0].as_native_int()?)?;
    let (w, h) = (a[1].as_i32()?, a[2].as_i32()?);
    if a[3].as_i32()? != 1 || !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return Err(invalid("expected a nonempty single-sample target"));
    }
    let color = one_color(e, vm, &a[4])?;
    let depth = attachment(e, &a[5])?;
    if color == depth {
        return Err(invalid("color and depth attachment must be distinct"));
    }
    e.gfx()?
        .srp
        .legacy2017
        .pending
        .push(Pending::BeginPass(Request { w, h, color, depth }));
    Ok(None)
}

pub(super) fn subpass(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    super::context::validate(e, a[0].as_native_int()?)?;
    if !a[2].is_null() && !vm.array_values(&a[2])?.is_empty() {
        return Err(invalid("subpass inputs are not yet supported"));
    }
    let color = one_color(e, vm, &a[1])?;
    let read_only_depth = crate::native::math::bool_arg(&a[3])?;
    e.gfx()?
        .srp
        .legacy2017
        .pending
        .push(Pending::Subpass(Subpass {
            color,
            read_only_depth,
        }));
    Ok(None)
}

pub(super) fn end(e: &Engine, _: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    super::context::validate(e, a[0].as_native_int()?)?;
    e.gfx()?.srp.legacy2017.pending.push(Pending::EndPass);
    Ok(None)
}

fn pair_target(f: &Fields, depth: bool) -> R<i32> {
    let t = f
        .fields("loadStoreTarget")
        .ok_or_else(|| invalid("missing render buffer descriptor"))?;
    let id = t
        .int("m_InstanceID")
        .and_then(|id| i32::try_from(id).ok())
        .filter(|id| *id != 0)
        .ok_or_else(|| invalid("missing render target"))?;
    if t.int("m_Type") != Some(-3)
        || !matches!(t.int("m_DepthSlice"), Some(0 | -1))
        || t.int("m_MipLevel") != Some(0)
        || t.int("m_CubeFace") != Some(-1)
        || t.int("m_BufferPointer") != Some((i64::from(id) << 1) | i64::from(depth))
        || f.fields("resolveTarget").and_then(|r| r.int("m_Type")) != Some(0)
    {
        return Err(invalid(
            "only matching color/depth RenderBuffer handles at mip zero are supported",
        ));
    }
    Ok(id)
}

type Subpasses = Vec<(Subpass, Vec<LegacyCommand>)>;

fn collect(a: &Request, remaining: &mut impl Iterator<Item = Pending>) -> R<Subpasses> {
    let mut subpasses = Vec::<(Subpass, Vec<LegacyCommand>)>::new();
    for cmd in remaining {
        match cmd {
            Pending::Subpass(sub) if sub.color == a.color => subpasses.push((sub, Vec::new())),
            Pending::Subpass(_) => return Err(invalid("subpass output not in render pass")),
            Pending::Buffer(ops) => {
                let (_, list) = subpasses
                    .last_mut()
                    .ok_or_else(|| invalid("command before first subpass"))?;
                list.extend(ops);
            }
            Pending::EndPass if !subpasses.is_empty() => return Ok(subpasses),
            Pending::EndPass => return Err(invalid("pass without subpasses")),
            _ => {
                return Err(invalid(
                    "nested passes or draw/camera commands in a CPU pass",
                ));
            }
        }
    }
    Err(invalid("missing render-pass end"))
}

pub(super) fn submit(
    e: &Engine,
    a: Request,
    remaining: &mut impl Iterator<Item = Pending>,
) -> R<()> {
    let subpasses = collect(&a, remaining)?;
    // 473240 dereferences the recorded attachment handles on Submit, after
    // managed setters may have modified the original objects.
    let (color, _) = props::component_fields(e, a.color)?;
    let (depth, _) = props::component_fields(e, a.depth)?;
    let id = pair_target(&color, false)?;
    if pair_target(&depth, true)? != id {
        return Err(invalid(
            "color and depth buffers must be from the same target",
        ));
    }
    if color.int("format") != Some(0)
        || depth.int("format") != Some(1)
        || color.int("loadAction") != Some(1)
        || depth.int("loadAction") != Some(1)
        || color.int("storeAction") != Some(0)
        || !matches!(depth.int("storeAction"), Some(0 | 3))
        || depth.int("clearStencil").unwrap_or(0) != 0
    {
        return Err(invalid(
            "expected clear RGBA8 and D24 with store color and no resolve/stencil",
        ));
    }
    let rgba: [f32; 4] = color
        .components("clearColor")
        .and_then(|c| c.try_into().ok())
        .filter(|x: &[f32; 4]| x.iter().all(|f| f.is_finite()))
        .ok_or_else(|| invalid("invalid clear color"))?;
    let z = depth
        .float("clearDepth")
        .map(|d| d as f32)
        .filter(|d| (0.0..=1.0).contains(d))
        .ok_or_else(|| invalid("invalid clear depth"))?;
    let (target, _) = props::component_fields(e, id)?;
    if e.world()?.obj(id)?.class != 84
        || target.int("m_Format") != Some(0)
        || target.int("m_Depth") != Some(24)
        || target.int("m_Dimension") != Some(2)
        || target.int("m_AntiAliasing") != Some(1)
        || target.int("m_Width") != Some(i64::from(a.w))
        || target.int("m_Height") != Some(i64::from(a.h))
    {
        return Err(invalid("incompatible render target shape or format"));
    }
    let count = usize::try_from(i64::from(a.w) * i64::from(a.h))
        .map_err(|_| invalid("depth size overflow"))?;
    let mut z_values = Vec::new();
    z_values
        .try_reserve_exact(count)
        .map_err(|_| invalid("depth allocation failed"))?;
    z_values.resize(count, z);
    rendertexture::clear_color(e, id, rgba)?;
    // Native keeps the resolved RT selected after EndRenderPass, not the
    // previous binding. Both color/depth are real storage, not queue flags.
    rendertexture::bind_target(e, Some(id))?;
    e.gfx()?.offscreen_depth.insert(id, z_values);
    for (subpass, ops) in subpasses {
        // Color is the sole output throughout; readonly depth does not change
        // its earlier pass-wide load/clear. This tranche exposes no draw
        // commands writing depth in either kind of subpass.
        let _readonly = subpass.read_only_depth;
        for op in ops {
            op.apply(e)?;
        }
    }
    if depth.int("storeAction") == Some(3) {
        e.gfx()?.offscreen_depth.remove(&id);
    }
    Ok(())
}

#[test]
#[ignore = "requires installed EC 2017 Mono and stock retained-buffer render pass capture"]
fn installed_ec_2017_srp_single_sample_render_pass_uses_real_buffers() -> anyhow::Result<()> {
    use crate::native::{bind, math::f32_arg, session};
    use std::{fs, path::PathBuf};
    let dir = PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/LegacyRenderPass2017.cs");
    let out =
        std::env::temp_dir().join(format!("crysirror-legacy-pass-{}.dll", std::process::id()));
    let compiled = std::process::Command::new("mcs")
        .args([
            "-sdk:4.5",
            "-target:library",
            &format!("-out:{}", out.display()),
            &format!("-r:{}", dir.join("UnityEngine.CoreModule.dll").display()),
            &format!("-r:{}", dir.join("UnityEngine.dll").display()),
        ])
        .arg(source)
        .status()?;
    anyhow::ensure!(
        compiled.success(),
        "could not compile installed-stock render pass fixture"
    );
    let bytes = fs::read(&out);
    fs::remove_file(&out)?;
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(dir.join("mscorlib.dll"))?)?;
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let fixture = vm.load_assembly(&bytes?)?;
    let e = session::empty_engine("2017.4.24f1", [1290, 683]);
    bind::install(&mut vm, &e);
    let scene = e
        .world()?
        .new_scene("Pass Fixture", "Pass Fixture.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "PassFixture", false)?;
    let camera_ty = vm.find_type(core, "UnityEngine.Camera")?;
    let camera = bind::core::add_component(&e, &mut vm, go, &camera_ty)?;
    let camera = e.world()?.wrapper(camera)?;
    let ty = "CryLegacyPassFixture";
    vm.invoke_static(fixture, ty, "Configure", &[])?;
    for mode in 0..4 {
        let managed = vm.invoke_static(fixture, ty, "Run", &[camera.clone(), Value::I32(mode)]);
        let id = |vm: &mut Runtime, name| -> anyhow::Result<i32> {
            let v = vm.invoke_static(fixture, ty, name, &[])?.unwrap();
            Ok(e.world()?.id(&v)?)
        };
        let target = id(&mut vm, "GetTarget")?;
        let prior = id(&mut vm, "GetPrevious")?;
        let gfx = e.gfx()?;
        if mode >= 2 {
            let err = managed
                .expect_err("foreign depth and unequal dimensions must not clear any target");
            assert!(
                err.to_string().contains(if mode == 2 {
                    "shape or format"
                } else {
                    "must be from the same target"
                }),
                "{err}"
            );
            assert_eq!(gfx.active_render_texture, Some(prior));
            assert_eq!(gfx.global_floats["_Legacy2017PassMarker"], 3.);
            assert!(gfx.textures[&target].rgba.iter().all(|x| *x == 0));
            assert!(!gfx.offscreen_depth.contains_key(&target));
            continue;
        }
        let result = managed?.unwrap();
        let values = vm
            .array_values(&result)?
            .iter()
            .map(f32_arg)
            .collect::<R<Vec<_>>>()?;
        assert_eq!(
            values[..4],
            [3., 1., 11., 1.],
            "stock marker or attachment binding changed"
        );
        assert_eq!(
            values[4..]
                .iter()
                .map(|x| (x * 255.).round() as u8)
                .collect::<Vec<_>>(),
            [77, 140, 186, 255],
            "host managed Texture2D.ReadPixels must consume real pass color"
        );
        assert_eq!(gfx.active_render_texture, Some(target));
        assert!(
            gfx.textures[&target]
                .rgba
                .chunks_exact(4)
                .all(|px| px == [77, 140, 186, 255])
        );
        assert!(gfx.textures[&prior].rgba.iter().all(|x| *x == 0));
        if mode == 0 {
            assert_eq!(gfx.offscreen_depth[&target], vec![0.625; 512]);
        } else {
            assert!(!gfx.offscreen_depth.contains_key(&target));
        }
    }
    Ok(())
}
