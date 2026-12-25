// SPDX-License-Identifier: MPL-2.0
//! `Canvas` and `GLCompositor` (krkrz `common/visual/gpu/GpuCanvasIntf.cpp`,
//! `GpuCanvasMesh2D.cpp`, `GpuCompositorIntf.cpp`). Drawing state lives on
//! the VM; each draw records one device operation with its pipeline state.
use super::{
    device::{DrawOp, MeshPainter},
    matrix::{matrix32, set32},
    resources::{self, Shader, binder, drawable, shader_of, tex, vbuf},
    *,
};
use crysirror_image::gpu_raster::{Primitive, SamplerDesc, State as Pipe, Stencil, canvas_blend, programs::Program};
use crysirror_tjs2::runtime::Closure;

#[derive(Clone, Copy)]
struct Saved {
    matrix: [f32; 6],
    clip: [i32; 4],
    enable_clip: bool,
    cull: bool,
}
pub(super) struct Canvas {
    in_drawing: bool,
    enable_clip: bool,
    cull: bool,
    clear_color: u32,
    blend: i64,
    stack: Vec<Saved>,
    screen: Option<(Id, [u32; 2])>,
    surface: [i32; 2],
    /// Current target and its surface size.
    current: Option<(Id, [u32; 2])>,
    /// CanvasWidth / CanvasHeight.
    size: [i32; 2],
    /// beginEffect / beginMaskClip targets with the target they replaced.
    captures: Vec<((Id, [u32; 2]), Option<(Id, [u32; 2])>)>,
    stencil_on: bool,
    stencil_target: Option<Id>,
    seed: f32,
}
impl Canvas {
    pub fn owned(&self) -> Vec<Id> {
        self.captures.iter().map(|c| c.0.0).collect()
    }
    fn stencil_active(&self) -> bool {
        self.stencil_on && self.current.is_some_and(|c| Some(c.0) == self.stencil_target)
    }
}
pub(super) struct Compositor {
    pub target: Option<(Id, [u32; 2])>,
    canvas: H,
    size: [i64; 2],
    unpremultiply: bool,
}

const RENDER_TARGET: &str = "__renderTarget";
const CLIP_RECT: &str = "__clipRect";
const MATRIX: &str = "__matrix";
const DEFAULT_SHADER: &str = "__defaultShader";
const DEFAULT_FILL: &str = "__defaultFillShader";
const EMBEDDED_DEFAULT: &str = "__embeddedDefaultShader";
const EMBEDDED_FILL: &str = "__embeddedFillShader";

fn cv(rt: &Rt, h: H) -> Result<&Canvas> {
    rt.host().gpu.canvases.get(&h.0).ok_or_else(|| err("Canvas instance required"))
}
fn cv_mut(rt: &mut Rt, h: H) -> Result<&mut Canvas> {
    st(rt).canvases.get_mut(&h.0).ok_or_else(|| err("Canvas instance required"))
}
fn canvas_this(rt: &Rt, t: Option<H>, what: &str) -> Result<H> {
    let h = this_of(rt, t, what)?;
    cv(rt, h)?;
    Ok(h)
}
fn sh(rt: &Rt, h: H) -> Result<&Shader> {
    rt.host().gpu.shaders.get(&h.0).ok_or_else(|| err("ShaderProgram instance required"))
}
fn sh_mut(rt: &mut Rt, h: H) -> Result<&mut Shader> {
    st(rt).shaders.get_mut(&h.0).ok_or_else(|| err("ShaderProgram instance required"))
}
/// `CreateShaderObject`: a ShaderProgram from a built-in program's sources.
fn builtin_shader(rt: &mut Rt, name: &str, opacity_one: bool) -> Result<H> {
    let (vs, fs) = crysirror_shaders::kzgpu::source(name).ok_or_else(|| err(format!("no built-in program {name}")))?;
    let v = rt.construct(rt.global_member("ShaderProgram"), vec![V::String(vs.into()), V::String(fs.into()), V::Integer(0), V::Integer(0)])?;
    let h = obj_of(rt, &v).ok_or_else(|| err("ShaderProgram construction failed"))?;
    if opacity_one {
        // a_opacity defaults to 1.0 (zero would hide everything).
        resources::set_param(rt, h, "a_opacity", &V::Real(1.))?;
        rt.set_object_member(h, &resources::param_key("a_opacity"), V::Real(1.));
    }
    Ok(h)
}
/// The canvas's built-in program object, created on first use.
fn ensure_builtin(rt: &mut Rt, c: H, name: &str, opacity_one: bool) -> Result<H> {
    let key = format!("__builtin_{name}");
    if let Some(h) = rt.object_member(c, &key).object_handle().filter(|h| rt.host().gpu.shaders.contains_key(&h.0)) {
        return Ok(h);
    }
    let h = builtin_shader(rt, name, opacity_one)?;
    rt.set_object_member(c, &key, V::Object(h));
    Ok(h)
}
fn matrix_of(rt: &Rt, c: H) -> [f32; 6] {
    matrix32(rt, &rt.object_member(c, MATRIX)).unwrap_or([1., 0., 0., 1., 0., 0.])
}
fn matrix16(m: [f32; 6]) -> [f32; 16] {
    [m[0], m[1], 0., 0., m[2], m[3], 0., 0., 0., 0., 1., 0., m[4], m[5], 0., 1.]
}
const IDENTITY16: [f32; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
fn clip_rect(rt: &Rt, c: H) -> Option<[i32; 4]> {
    obj_of(rt, &rt.object_member(c, CLIP_RECT)).and_then(|r| crate::native_rect::edges_of(rt, r).ok())
}
/// `ApplyScissor`: left, top, width, height within the current target.
fn scissor(rt: &Rt, c: H) -> Result<Option<[i32; 4]>> {
    let k = cv(rt, c)?;
    let (Some((_, mem)), true) = (k.current, k.enable_clip) else { return Ok(None) };
    let Some(r) = clip_rect(rt, c) else { return Ok(None) };
    let (l, t) = (r[0].max(0), r[1].max(0));
    let (rr, b) = (r[2].min(mem[0] as i32), r[3].min(mem[1] as i32));
    Ok(Some([l, t, (rr - l).max(0), (b - t).max(0)]))
}
fn pipe(rt: &Rt, c: H) -> Result<Pipe> {
    let k = cv(rt, c)?;
    Ok(Pipe {
        blend: canvas_blend(k.blend),
        color_write: true,
        stencil: if k.stencil_active() { Stencil::Equal(1) } else { Stencil::Off },
        cull_back: k.cull,
        scissor: scissor(rt, c)?,
        viewport: [k.size[0].max(0) as u32, k.size[1].max(0) as u32],
    })
}

/// The built-in fragment program and its uniforms.
fn program(s: &Shader) -> Result<Program> {
    let custom = || crate::natives::unsupported("Canvas drawing with a script ShaderProgram", "a device that runs script GLSL programs");
    Ok(match s.builtin.ok_or_else(custom)? {
        "default" => Program::Default { opacity: s.scalar("a_opacity") },
        "fill" => Program::Fill,
        "transition_crossfade" => Program::Crossfade { phase: s.scalar("a_phase"), opacity: s.scalar("a_opacity") },
        "transition_universal" => {
            Program::Universal { phase: s.scalar("a_phase"), vague: s.scalar("a_vague"), opacity: s.scalar("a_opacity") }
        }
        "clip_stencil" => Program::ClipStencil { threshold: s.scalar("a_threshold") },
        "clip_mask" => Program::ClipMask {
            res: s.vec("a_res"),
            mask_rect: s.vec("a_maskRect"),
            mask_uv: s.vec("a_maskUV"),
            use_mask: s.scalar("a_useMask") != 0.,
            opacity: s.scalar("a_opacity"),
        },
        other => return Err(err(format!("the built-in program {other} is not a Canvas program"))),
    })
}
/// The built-in vertex stage: ortho(a_size) * a_modelMat4 * (x, y, 0, 1).
fn transform(s: &Shader, xy: [f32; 2]) -> [f32; 4] {
    let m: [f32; 16] = s.vec("a_modelMat4");
    let [sx, sy] = s.vec::<2>("a_size");
    let v: [f32; 4] = std::array::from_fn(|r| m[r] * xy[0] + m[4 + r] * xy[1] + m[12 + r]);
    [2. / sx * v[0] - v[3], -2. / sy * v[1] + v[3], -v[2], v[3]]
}
fn standard_uniforms(rt: &mut Rt, c: H, s: H, model: [f32; 16]) -> Result<()> {
    let size = cv(rt, c)?.size.map(|v| v as f32);
    let shader = sh_mut(rt, s)?;
    shader.set("a_modelMat4", &model);
    shader.set("a_size", &size);
    Ok(())
}
/// The draw's samplers: shader properties, then `named` (s_tex0..) drawables.
fn bindings(rt: &Rt, s: H, named: &[Option<H>]) -> Result<Vec<Option<(Id, SamplerDesc)>>> {
    let shader = sh(rt, s)?;
    let mut out = Vec::new();
    for (slot, name) in shader.reflect.samplers.iter().enumerate() {
        let explicit = ["s_tex0", "s_tex1", "s_tex2"].iter().position(|n| n == name).and_then(|i| named.get(i).copied().flatten());
        let h = explicit.or_else(|| drawable(rt, &rt.object_member(s, &resources::param_key(name))));
        out.push(match h {
            Some(h) => {
                let t = tex(rt, h)?;
                Some((t.id, t.sampler()))
            }
            None => None,
        });
        let _ = slot;
    }
    Ok(out)
}
fn require_attr(s: &Shader, name: &str) -> Result<()> {
    if s.reflect.attributes.iter().any(|a| a == name) {
        Ok(())
    } else {
        Err(err(format!("{name} not found in shader")))
    }
}
fn record(rt: &mut Rt, c: H, state: Pipe, primitive: Primitive, positions: Vec<[f32; 4]>, varyings: Vec<[f32; 4]>, indices: Option<Vec<u32>>, program: Program, textures: Vec<Option<(Id, SamplerDesc)>>) -> Result<()> {
    let Some((target, _)) = cv(rt, c)?.current else { return Ok(()) };
    push(rt, Op::Draw(Box::new(DrawOp { target, state, primitive, positions, varyings, indices, program, textures })))
}
/// `DrawTexturedQuads`: position + UV vertices.
fn textured(rt: &mut Rt, c: H, s: H, named: &[Option<H>], verts: &[[f32; 4]], indices: Option<Vec<u32>>, primitive: Primitive) -> Result<()> {
    if cv(rt, c)?.current.is_none() {
        return Ok(());
    }
    let shader = sh(rt, s)?;
    require_attr(shader, "a_pos")?;
    require_attr(shader, "a_texCoord")?;
    for (i, n) in named.iter().enumerate() {
        let name = ["s_tex0", "s_tex1", "s_tex2"][i];
        if n.is_some() && !shader.reflect.samplers.iter().any(|x| x == name) {
            return Err(err(format!("{name} not found in shader")));
        }
    }
    let model = matrix16(matrix_of(rt, c));
    standard_uniforms(rt, c, s, model)?;
    let shader = sh(rt, s)?;
    let prog = program(shader)?;
    let positions = verts.iter().map(|v| transform(shader, [v[0], v[1]])).collect();
    let varyings = verts.iter().map(|v| [v[2], v[3], 0., 1.]).collect();
    let textures = bindings(rt, s, named)?;
    let state = pipe(rt, c)?;
    record(rt, c, state, primitive, positions, varyings, indices, prog, textures)
}

fn default_shader(rt: &Rt, c: H, key: &str) -> Result<H> {
    shader_of(rt, &rt.object_member(c, key)).ok_or_else(|| err("Canvas has no default shader"))
}
fn color4(c: u32) -> [f32; 4] {
    [(c >> 16) & 255, (c >> 8) & 255, c & 255, c >> 24].map(|v| v as f32 / 255.)
}

// ------------------------------------------------------------------ targets

fn bind_target(rt: &mut Rt, c: H) -> Result<()> {
    let target = drawable(rt, &rt.object_member(c, RENDER_TARGET)).map(|o| tex(rt, o).map(|t| (t.id, t.mem))).transpose()?;
    let k = cv_mut(rt, c)?;
    match target {
        Some((id, mem)) => {
            k.current = Some((id, mem));
            k.size = mem.map(|v| v as i32);
        }
        None => {
            k.current = k.screen;
            k.size = k.surface;
        }
    }
    Ok(())
}
pub(super) fn begin_drawing(rt: &mut Rt, c: H) -> Result<()> {
    if !cv(rt, c)?.in_drawing {
        st(rt).drawing.push(c);
    }
    let k = cv_mut(rt, c)?;
    k.in_drawing = true;
    k.stack.clear();
    bind_target(rt, c)?;
    let k = cv(rt, c)?;
    if let Some((target, _)) = k.current {
        let color = color4(k.clear_color);
        push(rt, Op::Clear { target, color })?;
    }
    Ok(())
}
pub(super) fn end_drawing(rt: &mut Rt, c: H) -> Result<()> {
    if !cv(rt, c)?.captures.is_empty() {
        rt.host_mut().push_log("Canvas: unbalanced beginEffect/beginMaskClip - discarded".to_string());
        let caps = std::mem::take(&mut cv_mut(rt, c)?.captures);
        for ((id, _), _) in caps {
            st(rt).free(id);
        }
    }
    let k = cv_mut(rt, c)?;
    k.stencil_on = false;
    k.stencil_target = None;
    k.stack.clear();
    k.in_drawing = false;
    k.current = None;
    st(rt).drawing.retain(|d| *d != c);
    Ok(())
}
/// A cleared intermediate target of the canvas size (`AcquireIntermediate`).
fn intermediate(rt: &mut Rt, c: H) -> Result<(Id, [u32; 2])> {
    let size = cv(rt, c)?.size;
    let (w, h) = (u32::try_from(size[0]).map_err(err)?, u32::try_from(size[1]).map_err(err)?);
    Ok((create(rt, vec![blank(w, h)?])?, [w, h]))
}
fn pop_capture(rt: &mut Rt, c: H) -> Result<(Id, [u32; 2])> {
    let k = cv_mut(rt, c)?;
    let (cap, prev) = k.captures.pop().ok_or_else(|| err("no capture"))?;
    if k.stencil_target == Some(cap.0) {
        k.stencil_on = false;
        k.stencil_target = None;
    }
    k.current = prev;
    Ok(cap)
}
/// `DrawFullQuad` over (x, y, w, h) with an identity matrix.
fn full_quad(rt: &mut Rt, c: H, s: H, textures: [Option<(Id, SamplerDesc)>; 2], rect: [f32; 4], uv1: [f32; 2], state: Pipe) -> Result<()> {
    let size = cv(rt, c)?.size.map(|v| v as f32);
    let shader = sh_mut(rt, s)?;
    shader.set("a_modelMat4", &IDENTITY16);
    shader.set("a_size", &size);
    let shader = sh(rt, s)?;
    let prog = program(shader)?;
    let [l, t, w, h] = rect;
    let verts = [[l, t, 0., 0.], [l, t + h, 0., uv1[1]], [l + w, t, uv1[0], 0.], [l + w, t + h, uv1[0], uv1[1]]];
    let positions = verts.iter().map(|v| transform(shader, [v[0], v[1]])).collect();
    let varyings = verts.iter().map(|v| [v[2], v[3], 0., 1.]).collect();
    let mut bound = vec![None; shader.reflect.samplers.len()];
    for (i, name) in ["s_tex0", "s_tex1"].iter().enumerate() {
        if let Some(slot) = shader.reflect.samplers.iter().position(|n| n == name) {
            bound[slot] = textures[i];
        }
    }
    let mut state = state;
    state.cull_back = false;
    record(rt, c, state, Primitive::TriangleStrip, positions, varyings, None, prog, bound)
}
/// `CompositeCapture`: the capture into the current target with the
/// blend mode, clip rectangle and stencil clip.
fn composite(rt: &mut Rt, c: H, cap: (Id, [u32; 2]), mask: Option<H>, at: [f32; 2], opacity: f32) -> Result<()> {
    let s = ensure_builtin(rt, c, "clip_mask", false)?;
    let size = cv(rt, c)?.size.map(|v| v as f32);
    let mut tex2 = None;
    let mut rect = [0.; 4];
    let mut uv = [0.; 2];
    if let Some(m) = mask {
        let t = tex(rt, m)?;
        rect = [at[0], at[1], t.draw[0] as f32, t.draw[1] as f32];
        uv = [t.draw[0] as f32 / t.mem[0] as f32, t.draw[1] as f32 / t.mem[1] as f32];
        tex2 = Some((t.id, SamplerDesc::default()));
    }
    let shader = sh_mut(rt, s)?;
    shader.set("a_res", &size);
    shader.set("a_opacity", &[opacity]);
    shader.set("a_useMask", &[if tex2.is_some() { 1. } else { 0. }]);
    if tex2.is_some() {
        shader.set("a_maskRect", &rect);
        shader.set("a_maskUV", &uv);
    }
    let state = pipe(rt, c)?;
    full_quad(rt, c, s, [Some((cap.0, SamplerDesc::default())), tex2], [0., 0., size[0], size[1]], [1., 1.], state)
}

// ----------------------------------------------------------------- methods

fn begin_effect(rt: &mut Rt, c: H) -> Result<()> {
    let k = cv(rt, c)?;
    if k.size[0] <= 0 || k.size[1] <= 0 {
        return Err(err("Canvas.beginEffect: no canvas size (call while drawing)"));
    }
    if k.current.is_none() {
        return Ok(());
    }
    let cap = intermediate(rt, c)?;
    let k = cv_mut(rt, c)?;
    let prev = k.current;
    k.captures.push((cap, prev));
    k.current = Some(cap);
    Ok(())
}
fn end_effect(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    if cv(rt, c)?.captures.is_empty() {
        rt.host_mut().push_log("Canvas.endEffect: unbalanced (no beginEffect).".to_string());
        return Ok(());
    }
    let stages = crate::gles::effect_stages(rt, a)?;
    let cap = pop_capture(rt, c)?;
    let k = cv_mut(rt, c)?;
    k.seed += 1.;
    let seed = k.seed;
    let opacity = match given(a, 1) {
        Some(v) => v.to_integer()?.clamp(0, 255),
        None => 255,
    };
    let mut input = cap;
    if !stages.is_empty() {
        st(rt).next += 1;
        let id = st(rt).next;
        let bytes = cap.1[0] as usize * cap.1[1] as usize * 4;
        st(rt).sizes.insert(id, bytes);
        push(rt, Op::Effect { src: cap.0, dst: id, stages, seed })?;
        input = (id, cap.1);
    }
    composite(rt, c, input, None, [0., 0.], opacity as f32 / 255.)?;
    if input.0 != cap.0 {
        st(rt).free(input.0);
    }
    st(rt).free(cap.0);
    Ok(())
}
fn end_mask_clip(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    if cv(rt, c)?.captures.is_empty() {
        rt.host_mut().push_log("Canvas.endMaskClip: unbalanced (no beginMaskClip).".to_string());
        return Ok(());
    }
    let mask = match a.first() {
        Some(v) if obj_of(rt, v).is_some() => Some(drawable(rt, v).ok_or_else(|| err("Canvas.endMaskClip: invalid mask"))?),
        _ => None,
    };
    let x = given(a, 1).map(V::to_real).transpose()?.unwrap_or(0.) as f32;
    let y = given(a, 2).map(V::to_real).transpose()?.unwrap_or(0.) as f32;
    let cap = pop_capture(rt, c)?;
    composite(rt, c, cap, mask, [x, y], 1.)?;
    st(rt).free(cap.0);
    Ok(())
}
fn begin_stencil_clip(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    let mask = drawable(rt, arg(a, 0)?).ok_or_else(|| err("Canvas.beginStencilClip: invalid mask"))?;
    let x = given(a, 1).map(V::to_real).transpose()?.unwrap_or(0.) as f32;
    let y = given(a, 2).map(V::to_real).transpose()?.unwrap_or(0.) as f32;
    let threshold = given(a, 3).map(V::to_integer).transpose()?.unwrap_or(1).clamp(1, 255);
    let k = cv(rt, c)?;
    if k.size[0] <= 0 || k.size[1] <= 0 {
        return Err(err("Canvas.beginStencilClip: no canvas size (call while drawing)"));
    }
    let Some((target, _)) = k.current else { return Ok(()) };
    let s = ensure_builtin(rt, c, "clip_stencil", false)?;
    let k = cv_mut(rt, c)?;
    k.stencil_on = true;
    k.stencil_target = Some(target);
    push(rt, Op::ClearStencil(target))?;
    sh_mut(rt, s)?.set("a_threshold", &[threshold as f32 / 255.]);
    let t = tex(rt, mask)?;
    let (mid, draw, mem) = (t.id, t.draw, t.mem);
    let state = Pipe {
        blend: None,
        color_write: false,
        stencil: Stencil::Replace(1),
        cull_back: false,
        scissor: None,
        viewport: pipe(rt, c)?.viewport,
    };
    let uv = [draw[0] as f32 / mem[0] as f32, draw[1] as f32 / mem[1] as f32];
    full_quad(rt, c, s, [Some((mid, SamplerDesc::default())), None], [x.trunc(), y.trunc(), draw[0] as f32, draw[1] as f32], uv, state)
}

fn clear(rt: &mut Rt, c: H, color: u32) -> Result<()> {
    let Some((target, _)) = cv(rt, c)?.current else { return Ok(()) };
    let rgba = color4(color);
    if !(cv(rt, c)?.enable_clip && clip_rect(rt, c).is_some()) {
        return push(rt, Op::Clear { target, color: rgba });
    }
    // Inside a clip rectangle only that area is written, like glClear.
    let s = obj_of(rt, &rt.object_member(c, EMBEDDED_FILL)).ok_or_else(|| err("Canvas fill shader"))?;
    let size = cv(rt, c)?.size.map(|v| v as f32);
    standard_uniforms(rt, c, s, IDENTITY16)?;
    let shader = sh(rt, s)?;
    let quad = [[0., 0.], [0., size[1]], [size[0], 0.], [size[0], size[1]]];
    let positions = quad.iter().map(|p| transform(shader, *p)).collect();
    let mut state = pipe(rt, c)?;
    state.blend = None;
    state.stencil = Stencil::Off;
    state.cull_back = false;
    record(rt, c, state, Primitive::TriangleStrip, positions, vec![rgba; 4], None, Program::Fill, vec![])
}
fn fill(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    if a.len() < 2 {
        return Err(TjsError::bad_param_count());
    }
    let (w, h) = (int(a, 0)? as f32, int(a, 1)? as f32);
    let s = match a.get(3) {
        Some(v) => shader_of(rt, v),
        None => None,
    };
    let mut colors = [0xffff_ffffu32; 4];
    match a.get(2) {
        Some(v) if obj_of(rt, v).is_some() => {
            if let Some(list) = obj_of(rt, v).and_then(|o| rt.array_elements(o))
                && list.len() >= 4
            {
                for (i, c) in colors.iter_mut().enumerate() {
                    *c = list[i].to_integer()? as u32;
                }
            }
        }
        Some(V::Void) | None => {}
        Some(v) => colors = [v.to_integer()? as u32; 4],
    }
    if cv(rt, c)?.current.is_none() {
        return Ok(());
    }
    let s = match s {
        Some(s) => s,
        None => default_shader(rt, c, DEFAULT_FILL)?,
    };
    let shader = sh(rt, s)?;
    require_attr(shader, "a_pos")?;
    require_attr(shader, "a_color")?;
    let model = matrix16(matrix_of(rt, c));
    standard_uniforms(rt, c, s, model)?;
    let shader = sh(rt, s)?;
    let prog = program(shader)?;
    let xy = [[0., 0.], [0., h], [w, 0.], [w, h]];
    let positions = xy.iter().map(|p| transform(shader, *p)).collect();
    let varyings = colors.iter().map(|c| color4(*c)).collect();
    let textures = bindings(rt, s, &[])?;
    let state = pipe(rt, c)?;
    record(rt, c, state, Primitive::TriangleStrip, positions, varyings, None, prog, textures)
}
fn draw_texture(rt: &mut Rt, c: H, texes: &[H], s: Option<H>) -> Result<()> {
    let Some(&first) = texes.first() else { return Ok(()) };
    let s = match s {
        Some(s) => s,
        None => default_shader(rt, c, DEFAULT_SHADER)?,
    };
    let t = tex(rt, first)?;
    let (w, h) = (t.draw[0] as f32, t.draw[1] as f32);
    let u1 = if t.mem[0] > 0 { (w / t.mem[0] as f32).min(1.) } else { 1. };
    let v1 = if t.mem[1] > 0 { (h / t.mem[1] as f32).min(1.) } else { 1. };
    let verts = [[0., 0., 0., 0.], [0., h, 0., v1], [w, 0., u1, 0.], [w, h, u1, v1]];
    let named: Vec<Option<H>> = texes.iter().map(|h| Some(*h)).collect();
    textured(rt, c, s, &named, &verts, None, Primitive::TriangleStrip)
}
fn draw_transition(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    if a.len() < 3 {
        return Err(TjsError::bad_param_count());
    }
    let front = drawable(rt, &a[0]).ok_or_else(|| err("Canvas.drawTransition: invalid parameter"))?;
    let back = drawable(rt, &a[1]).ok_or_else(|| err("Canvas.drawTransition: invalid parameter"))?;
    let rule = match a.get(3) {
        Some(v) if obj_of(rt, v).is_some() => Some(drawable(rt, v).ok_or_else(|| err("Canvas.drawTransition: invalid rule"))?),
        _ => None,
    };
    let vague = given(a, 4).map(V::to_integer).transpose()?.unwrap_or(64);
    let phase = real(a, 2)?.clamp(0., 1.) as f32;
    let s = ensure_builtin(rt, c, if rule.is_some() { "transition_universal" } else { "transition_crossfade" }, true)?;
    sh_mut(rt, s)?.set("a_phase", &[phase]);
    match rule {
        Some(r) => {
            sh_mut(rt, s)?.set("a_vague", &[vague.clamp(1, 255) as f32 / 255.]);
            draw_texture(rt, c, &[front, back, r], Some(s))
        }
        None => draw_texture(rt, c, &[front, back], Some(s)),
    }
}
fn draw_atlas(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    if a.len() < 2 {
        return Err(TjsError::bad_param_count());
    }
    let rect = obj_of(rt, &a[0]).and_then(|r| crate::native_rect::edges_of(rt, r).ok());
    let t = drawable(rt, &a[1]);
    let (Some(mut r), Some(t)) = (rect, t) else { return Err(err("Canvas.drawTextureAtlas: invalid parameter")) };
    let s = match a.get(2) {
        Some(v) => Some(shader_of(rt, v).ok_or_else(|| err("Canvas.drawTextureAtlas: invalid shader"))?),
        None => None,
    };
    let s = match s {
        Some(s) => s,
        None => default_shader(rt, c, DEFAULT_SHADER)?,
    };
    let x = tex(rt, t)?;
    let (tw, th) = (x.mem[0] as f32, x.mem[1] as f32);
    r[0] = r[0].max(0);
    r[1] = r[1].max(0);
    r[2] = r[2].min(x.draw[0] as i32);
    r[3] = r[3].min(x.draw[1] as i32);
    let (w, h) = ((r[2] - r[0]) as f32, (r[3] - r[1]) as f32);
    let (u0, u1, v0, v1) = (r[0] as f32 / tw, r[2] as f32 / tw, r[1] as f32 / th, r[3] as f32 / th);
    let verts = [[0., 0., u0, v0], [0., h, u0, v1], [w, 0., u1, v0], [w, h, u1, v1]];
    textured(rt, c, s, &[Some(t)], &verts, None, Primitive::TriangleStrip)
}
fn draw_9patch(rt: &mut Rt, c: H, a: &[V]) -> Result<V> {
    if a.len() < 3 {
        return Err(TjsError::bad_param_count());
    }
    let t = drawable(rt, &a[0]).filter(|h| !rt.host().gpu.textures[&h.0].offscreen);
    let t = t.ok_or_else(|| err("Canvas.draw9Patch: invalid parameter"))?;
    let s = match a.get(3) {
        Some(v) => Some(shader_of(rt, v).ok_or_else(|| err("Canvas.draw9Patch: invalid shader"))?),
        None => None,
    };
    let s = match s {
        Some(s) => s,
        None => default_shader(rt, c, DEFAULT_SHADER)?,
    };
    let (width, height) = (int(a, 1)? as f32, int(a, 2)? as f32);
    let x = tex(rt, t)?;
    let (tw, th, sw, shh) = (x.mem[0] as f32, x.mem[1] as f32, x.draw[0] as f32, x.draw[1] as f32);
    let (sc, margin) = (x.scale9.map(|v| v as f32), x.margin9);
    let us = [0., (sc[0] - 1.) / tw, sc[0] / tw, (sc[2] - 1.) / tw, sc[2] / tw, sw / tw];
    let vs = [0., (sc[1] - 1.) / th, sc[1] / th, (sc[3] - 1.) / th, sc[3] / th, shh / th];
    let xs = [0., sc[0], sc[0], width - (sw - sc[2]), width - (sw - sc[2]), width];
    let ys = [0., sc[1], sc[1], height - (shh - sc[3]), height - (shh - sc[3]), height];
    let mut verts = Vec::with_capacity(36);
    for cc in 0..6 {
        for r in 0..6 {
            verts.push([xs[cc], ys[r], us[cc], vs[r]]);
        }
    }
    let mut idx = Vec::with_capacity(54);
    for cb in 0..3u32 {
        for rb in 0..3u32 {
            let tl = cb * 2 * 6 + rb * 2;
            let tr = (cb * 2 + 1) * 6 + rb * 2;
            idx.extend([tl, tl + 1, tr, tl + 1, tr + 1, tr]);
        }
    }
    textured(rt, c, s, &[Some(t)], &verts, Some(idx), Primitive::Triangles)?;
    crate::native_rect::from_bounds(rt, margin)
}
fn expand(kind: i64, src: &[u32]) -> Vec<u32> {
    let mut out = Vec::new();
    let n = src.len();
    if kind == 2 {
        if n >= 2 {
            for i in 0..n {
                out.extend([src[i], src[(i + 1) % n]]);
            }
        }
    } else {
        for i in 1..n.saturating_sub(1) {
            out.extend([src[0], src[i], src[i + 1]]);
        }
    }
    out
}
fn draw_mesh(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    if a.len() < 2 {
        return Err(TjsError::bad_param_count());
    }
    let s = shader_of(rt, &a[0]).ok_or_else(|| err("Canvas.drawMesh: invalid shader"))?;
    let (kind, offset, count, index) = if obj_of(rt, &a[1]).is_some() {
        if a.len() < 3 {
            return Err(TjsError::bad_param_count());
        }
        let b = binder(rt, &a[1]).ok_or_else(|| err("Canvas.drawMesh: invalid index binder"))?;
        (given(a, 3).map(V::to_integer).transpose()?.unwrap_or(4), 0, int(a, 2)?, Some(b))
    } else {
        (given(a, 2).map(V::to_integer).transpose()?.unwrap_or(4), given(a, 3).map(V::to_integer).transpose()?.unwrap_or(0), int(a, 1)?, None)
    };
    if cv(rt, c)?.current.is_none() || count <= 0 {
        return Ok(());
    }
    let model = matrix16(matrix_of(rt, c));
    standard_uniforms(rt, c, s, model)?;
    let shader = sh(rt, s)?;
    let prog = program(shader)?;
    // Attributes come from VertexBinder properties of the shader.
    let attrs = shader.reflect.attributes.clone();
    let mut fetch = Vec::new();
    for name in &attrs {
        let v = rt.object_member(s, &resources::param_key(name));
        let b = binder(rt, &v).ok_or_else(|| err(format!("{name} not found in shader")))?;
        let buf = b.buffer.ok_or_else(|| err("VertexBinder instance required"))?;
        let vb = vbuf(rt, buf)?;
        if !b.valid(vb) {
            return Err(err("unknown data type"));
        }
        fetch.push((name.clone(), b, buf));
    }
    let primitive = match kind {
        0 => Primitive::Points,
        1 | 2 => Primitive::Lines,
        3 => Primitive::LineStrip,
        4 | 6 => Primitive::Triangles,
        5 => Primitive::TriangleStrip,
        _ => return Err(err("drawMesh: unknown primitive type")),
    };
    let expanded = kind == 2 || kind == 6;
    let mut order: Vec<u32> = match index {
        Some(b) => {
            let ib = vbuf(rt, b.buffer.ok_or_else(|| err("VertexBinder instance required"))?)?;
            let es = match ib.data_type {
                resources::GL_UNSIGNED_BYTE | resources::GL_UNSIGNED_SHORT => 2usize,
                resources::GL_UNSIGNED_INT => 4,
                _ => return Err(err("index type is invalid")),
            };
            let gl = if ib.data_type == resources::GL_UNSIGNED_BYTE { 1 } else { es };
            let first = b.offset as usize / gl;
            let mut out = Vec::new();
            for i in 0..count as usize {
                let at = (first + i) * es;
                let Some(bytes) = ib.shadow.get(at..at + es) else { break };
                out.push(if es == 4 { u32::from_le_bytes(bytes.try_into().unwrap()) } else { u32::from(u16::from_le_bytes([bytes[0], bytes[1]])) });
            }
            out
        }
        None => (offset as u32..(offset + count) as u32).collect(),
    };
    if order.len() > 1 << 22 {
        return Err(err("drawMesh: too many vertices"));
    }
    if expanded {
        order = expand(kind, &order);
        if order.is_empty() {
            return Ok(());
        }
    }
    // Fetch every referenced vertex once.
    let max = order.iter().copied().max().unwrap_or(0) as usize + 1;
    let shader = sh(rt, s)?;
    let mut positions = Vec::with_capacity(max);
    let mut varyings = Vec::with_capacity(max);
    for i in 0..max {
        let mut pos = [0.; 4];
        let mut var = [0., 0., 0., 1.];
        for (name, b, buf) in &fetch {
            let v = b.fetch(vbuf(rt, *buf)?, i).unwrap_or([0., 0., 0., 1.]);
            match name.as_str() {
                "a_pos" => pos = v,
                "a_texCoord" => var = [v[0], v[1], 0., 1.],
                "a_color" => var = v,
                _ => {}
            }
        }
        positions.push(transform(shader, [pos[0], pos[1]]));
        varyings.push(var);
    }
    let textures = bindings(rt, s, &[])?;
    let state = pipe(rt, c)?;
    record(rt, c, state, primitive, positions, varyings, Some(order), prog, textures)
}
fn capture(rt: &mut Rt, c: H, a: &[V]) -> Result<()> {
    let target = arg(a, 0)?.clone();
    let opt = |i| given(a, i).map(V::to_integer).transpose().map(|v| v.unwrap_or(0));
    let (x, y, mut w, mut h) = (opt(1)?, opt(2)?, opt(3)?, opt(4)?);
    let k = cv(rt, c)?;
    let size = k.size.map(i64::from);
    if let Some(t) = drawable(rt, &target).filter(|h| !rt.host().gpu.textures[&h.0].offscreen) {
        let tx = tex(rt, t)?;
        let (sw, sh) = (size[0].min(i64::from(tx.draw[0])), size[1].min(i64::from(tx.draw[1])));
        if w == 0 {
            w = sw;
        }
        if h == 0 {
            h = sh;
        }
        if x < 0 || y < 0 || x + w > sw || y + h > sh {
            return Err(err("capture area over"));
        }
        let Some((src, _)) = k.current else { return Ok(()) };
        let dst = tx.id;
        return push(rt, Op::Copy { src, from: [x as u32, y as u32], dst, to: [0, 0], size: [w as u32, h as u32] });
    }
    let bmp = obj_of(rt, &target)
        .filter(|o| rt.object_class_infos(*o).iter().any(|c| c == "Bitmap") && rt.host().layer(*o).is_ok())
        .ok_or_else(|| err("Canvas.capture: invalid parameter"))?;
    if w == 0 {
        w = size[0];
    }
    if h == 0 {
        h = size[1];
    }
    if x < 0 || y < 0 || x + w > size[0] || y + h > size[1] || w <= 0 || h <= 0 {
        return Err(err("capture area over"));
    }
    let (target_id, _) = k.current.ok_or_else(|| err("capture area over"))?;
    let out: Readback = Arc::default();
    push(rt, Op::Read { target: target_id, rect: [x as u32, y as u32, w as u32, h as u32], out: out.clone() })?;
    finish(rt)?;
    let px = take(&out)?;
    deliver(rt, bmp, [w as u32, h as u32], px, false)
}

/// A Canvas is between BeginDrawing and EndDrawing with a target.
pub(crate) fn drawing(rt: &Rt) -> bool {
    rt.host().gpu.drawing.last().and_then(|c| rt.host().gpu.canvases.get(&c.0)).is_some_and(|c| c.current.is_some())
}
/// `TVPGpuDrawMesh2D`: draws `paint` into the innermost drawing Canvas
/// with its matrix, clip rectangle and stencil clip. False when no Canvas
/// is drawing.
pub(crate) fn paint_mesh(rt: &mut Rt, paint: Box<MeshPainter>) -> Result<bool> {
    let Some(&c) = rt.host().gpu.drawing.last() else { return Ok(false) };
    let Some((target, _)) = cv(rt, c)?.current else { return Ok(false) };
    let matrix = matrix_of(rt, c);
    let clip = scissor(rt, c)?;
    let stencil_clip = cv(rt, c)?.stencil_active();
    push(rt, Op::Mesh { target, matrix, clip, stencil_clip, paint })?;
    Ok(true)
}

fn canvas_ctor(rt: &mut Rt, t: Option<H>, _: Vec<V>) -> Result<V> {
    let h = this_of(rt, t, "Canvas")?;
    st(rt).canvases.insert(
        h.0,
        Canvas {
            in_drawing: false,
            enable_clip: false,
            cull: false,
            clear_color: 0xff00_0000,
            blend: 2,
            stack: vec![],
            screen: None,
            surface: [0, 0],
            current: None,
            size: [0, 0],
            captures: vec![],
            stencil_on: false,
            stencil_target: None,
            seed: 0.,
        },
    );
    let m = rt.construct(rt.global_member("Matrix32"), vec![])?;
    rt.set_object_member(h, MATRIX, m);
    let d = builtin_shader(rt, "default", true)?;
    let f = builtin_shader(rt, "fill", false)?;
    for (k, v) in [(EMBEDDED_DEFAULT, d), (DEFAULT_SHADER, d), (EMBEDDED_FILL, f), (DEFAULT_FILL, f)] {
        rt.set_object_member(h, k, V::Object(v));
    }
    Ok(V::Void)
}
fn with_canvas(rt: &mut Rt, t: Option<H>, name: &str, f: impl FnOnce(&mut Rt, H) -> Result<()>) -> Result<V> {
    let h = canvas_this(rt, t, name)?;
    f(rt, h)?;
    Ok(V::Void)
}

fn install_canvas(rt: &mut Rt) -> H {
    let c = class(rt, "Canvas", canvas_ctor);
    method(rt, c, "draw", |rt, t, a| {
        let h = canvas_this(rt, t, "Canvas.draw")?;
        let owner = arg(&a, 0)?.clone();
        let Some(o) = obj_of(rt, &owner) else { return Ok(V::Void) };
        let action = match given(&a, 1) {
            Some(v) => v.to_tjs_string()?,
            None => String::new(),
        };
        let mut args = vec![V::Object(h)];
        args.extend(a.iter().skip(2).cloned());
        let f = if action.is_empty() {
            owner
        } else {
            match rt.object_member(o, &action) {
                V::Object(m) => V::Closure(Closure::new(m, Some(o))),
                V::Closure(cl) if cl.this_obj.is_none() => V::Closure(Closure::new(cl.object, Some(o))),
                other => other,
            }
        };
        begin_drawing(rt, h)?;
        let r = rt.call_function(f, args);
        end_drawing(rt, h)?;
        r
    });
    method(rt, c, "clear", |rt, t, a| {
        with_canvas(rt, t, "Canvas.clear", |rt, h| {
            let color = match a.first() {
                Some(v) => v.to_integer()? as u32,
                None => cv(rt, h)?.clear_color,
            };
            clear(rt, h, color)
        })
    });
    method(rt, c, "capture", |rt, t, a| with_canvas(rt, t, "Canvas.capture", |rt, h| capture(rt, h, &a)));
    method(rt, c, "fill", |rt, t, a| with_canvas(rt, t, "Canvas.fill", |rt, h| fill(rt, h, &a)));
    method(rt, c, "drawTexture", |rt, t, a| {
        with_canvas(rt, t, "Canvas.drawTexture", |rt, h| {
            if a.is_empty() || a.len() > 4 {
                return Err(TjsError::bad_param_count());
            }
            let n = if a.len() == 1 { 1 } else { a.len() - 1 };
            let mut texes = Vec::new();
            for v in &a[..n] {
                texes.push(drawable(rt, v).ok_or_else(|| err("Canvas.drawTexture: invalid parameter"))?);
            }
            let s = if a.len() >= 2 {
                Some(shader_of(rt, &a[a.len() - 1]).ok_or_else(|| err("Canvas.drawTexture: invalid shader"))?)
            } else {
                None
            };
            draw_texture(rt, h, &texes, s)
        })
    });
    method(rt, c, "drawTransition", |rt, t, a| with_canvas(rt, t, "Canvas.drawTransition", |rt, h| draw_transition(rt, h, &a)));
    method(rt, c, "drawTextureAtlas", |rt, t, a| with_canvas(rt, t, "Canvas.drawTextureAtlas", |rt, h| draw_atlas(rt, h, &a)));
    // drawText renders the string with the engine font (CanvasText.cpp).
    method(rt, c, "drawText", |rt, t, a| {
        canvas_this(rt, t, "Canvas.drawText")?;
        if a.len() < 5 {
            return Err(TjsError::bad_param_count());
        }
        Err(crate::natives::unsupported("Canvas.drawText", "a CPU font rasterizer reachable while a Canvas is drawing"))
    });
    method(rt, c, "drawMesh", |rt, t, a| with_canvas(rt, t, "Canvas.drawMesh", |rt, h| draw_mesh(rt, h, &a)));
    method(rt, c, "draw9Patch", |rt, t, a| {
        let h = canvas_this(rt, t, "Canvas.draw9Patch")?;
        draw_9patch(rt, h, &a)
    });
    method(rt, c, "flush", |rt, t, _| with_canvas(rt, t, "Canvas.flush", |_, _| Ok(())));
    method(rt, c, "save", |rt, t, _| {
        with_canvas(rt, t, "Canvas.save", |rt, h| {
            let matrix = matrix_of(rt, h);
            let clip = clip_rect(rt, h).unwrap_or([0; 4]);
            let k = cv_mut(rt, h)?;
            let s = Saved { matrix, clip, enable_clip: k.enable_clip, cull: k.cull };
            k.stack.push(s);
            Ok(())
        })
    });
    method(rt, c, "restore", |rt, t, _| {
        with_canvas(rt, t, "Canvas.restore", |rt, h| {
            let Some(s) = cv_mut(rt, h)?.stack.pop() else { return Ok(()) };
            if let Some(m) = obj_of(rt, &rt.object_member(h, MATRIX)).filter(|m| rt.host().gpu.matrices.contains_key(&m.0)) {
                set32(rt, m, s.matrix);
            }
            if let Some(r) = obj_of(rt, &rt.object_member(h, CLIP_RECT)) {
                crate::native_rect::set_edges(rt, r, s.clip)?;
            }
            let k = cv_mut(rt, h)?;
            k.enable_clip = s.enable_clip;
            k.cull = s.cull;
            Ok(())
        })
    });
    method(rt, c, "beginEffect", |rt, t, _| with_canvas(rt, t, "Canvas.beginEffect", begin_effect));
    method(rt, c, "endEffect", |rt, t, a| with_canvas(rt, t, "Canvas.endEffect", |rt, h| end_effect(rt, h, &a)));
    method(rt, c, "beginMaskClip", |rt, t, _| with_canvas(rt, t, "Canvas.beginMaskClip", begin_effect));
    method(rt, c, "endMaskClip", |rt, t, a| with_canvas(rt, t, "Canvas.endMaskClip", |rt, h| end_mask_clip(rt, h, &a)));
    method(rt, c, "beginStencilClip", |rt, t, a| with_canvas(rt, t, "Canvas.beginStencilClip", |rt, h| begin_stencil_clip(rt, h, &a)));
    method(rt, c, "endStencilClip", |rt, t, _| {
        with_canvas(rt, t, "Canvas.endStencilClip", |rt, h| {
            let k = cv_mut(rt, h)?;
            k.stencil_on = false;
            k.stencil_target = None;
            Ok(())
        })
    });
    for (name, key) in [("renderTarget", RENDER_TARGET), ("clipRect", CLIP_RECT), ("matrix", MATRIX), ("defaultShader", DEFAULT_SHADER), ("defaultFillShader", DEFAULT_FILL)] {
        rt.register_object_native_property(
            c,
            name,
            move |rt, t| {
                let h = canvas_this(rt, t, name)?;
                Ok(rt.object_member(h, key))
            },
            move |rt, t, v| {
                let h = canvas_this(rt, t, name)?;
                let v = match (key, &v) {
                    (DEFAULT_SHADER, V::Void) => rt.object_member(h, EMBEDDED_DEFAULT),
                    (DEFAULT_FILL, V::Void) => rt.object_member(h, EMBEDDED_FILL),
                    _ => v,
                };
                if obj_of(rt, &v).is_some() {
                    let ok = match key {
                        RENDER_TARGET => drawable(rt, &v).is_some_and(|o| rt.host().gpu.textures[&o.0].offscreen),
                        CLIP_RECT => obj_of(rt, &v).is_some_and(|o| crate::native_rect::edges_of(rt, o).is_ok()),
                        MATRIX => matrix32(rt, &v).is_some(),
                        _ => shader_of(rt, &v).is_some(),
                    };
                    if !ok {
                        return Err(err(format!("cannot retrieve instance: {name}")));
                    }
                }
                rt.set_object_member(h, key, v);
                if key == RENDER_TARGET && cv(rt, h)?.in_drawing {
                    bind_target(rt, h)?;
                }
                Ok(())
            },
        );
    }
    for (name, k) in [("clearColor", 0u8), ("blendMode", 1), ("enableClipRect", 2), ("enableCulling", 3)] {
        rt.register_object_native_property(
            c,
            name,
            move |rt, t| {
                let x = cv(rt, canvas_this(rt, t, name)?)?;
                Ok(V::Integer(match k {
                    0 => x.clear_color.into(),
                    1 => x.blend,
                    2 => x.enable_clip.into(),
                    _ => x.cull.into(),
                }))
            },
            move |rt, t, v| {
                let h = canvas_this(rt, t, name)?;
                let n = v.to_integer()?;
                let x = cv_mut(rt, h)?;
                match k {
                    0 => x.clear_color = n as u32,
                    1 => x.blend = n,
                    2 => x.enable_clip = n != 0,
                    _ => x.cull = n != 0,
                }
                Ok(())
            },
        );
    }
    read_only(rt, c, "width", |rt, h| Ok(V::Integer(cv(rt, h)?.surface[0].into())));
    read_only(rt, c, "height", |rt, h| Ok(V::Integer(cv(rt, h)?.surface[1].into())));
    c
}

// ------------------------------------------------------------- GLCompositor

fn comp(rt: &Rt, h: H) -> Result<&Compositor> {
    rt.host().gpu.compositors.get(&h.0).ok_or_else(|| err("GLCompositor instance required"))
}
fn layer_arg(rt: &Rt, v: &V) -> Result<H> {
    let h = obj_of(rt, v).ok_or_else(|| err("GLCompositor: Layer required"))?;
    if !rt.host().layer(h)?.has_image {
        return Err(err("GLCompositor: Layer required"));
    }
    Ok(h)
}
/// `DrawLayer`: the layer image through the canvas's default shader with
/// the matrix (a, b, c, d, tx, ty) and `opacity`.
fn draw_layer(rt: &mut Rt, h: H, layer: H, m: [f32; 6], opacity: i64) -> Result<()> {
    let c = comp(rt, h)?.canvas;
    let (size, px) = crate::province_ex::pixels(rt, layer, "GLCompositor.drawLayer")?;
    let tid = create(rt, vec![ImageSurface { width: size[0], height: size[1], rgba: px.to_vec() }])?;
    // A temporary Texture object for the draw.
    let tobj = rt.alloc_ordinary_object();
    st(rt).textures.insert(
        tobj.0,
        resources::Tex {
            id: tid,
            offscreen: false,
            draw: size,
            mem: size,
            gray: false,
            stretch: resources::GL_LINEAR,
            wrap: [resources::GL_CLAMP_TO_EDGE; 2],
            scale9: [-1; 4],
            margin9: [-1; 4],
        },
    );
    if let Some(mo) = obj_of(rt, &rt.object_member(c, MATRIX)).filter(|o| rt.host().gpu.matrices.contains_key(&o.0)) {
        set32(rt, mo, m);
    }
    let shader = shader_of(rt, &rt.object_member(c, DEFAULT_SHADER));
    if let Some(s) = shader {
        sh_mut(rt, s)?.set("a_opacity", &[opacity as f32 / 255.]);
    }
    let r = draw_texture(rt, c, &[tobj], None);
    if let Some(s) = shader {
        sh_mut(rt, s)?.set("a_opacity", &[1.]);
    }
    st(rt).invalidate(tobj);
    r
}
fn compositor_capture(rt: &mut Rt, h: H, a: &[V]) -> Result<()> {
    let layer = layer_arg(rt, arg(a, 0)?)?;
    let callback = a.get(1).cloned().unwrap_or(V::Void);
    let param = a.get(2).cloned().unwrap_or(V::Void);
    let color = given(a, 3).map(V::to_integer).transpose()?.unwrap_or(0) as u32;
    let l = rt.host().layer(layer)?;
    let (w, hh) = (l.image_width, l.image_height);
    if w <= 0 || hh <= 0 {
        return Ok(());
    }
    let size = [w as u32, hh as u32];
    let k = comp(rt, h)?;
    let c = k.canvas;
    let target = match k.target {
        Some((id, s)) if s == size => id,
        old => {
            if let Some((id, _)) = old {
                st(rt).free(id);
            }
            let id = create(rt, vec![blank(size[0], size[1])?])?;
            st(rt).compositors.get_mut(&h.0).unwrap().target = Some((id, size));
            id
        }
    };
    let k = cv_mut(rt, c)?;
    k.screen = Some((target, size));
    k.surface = size.map(|v| v as i32);
    k.clear_color = color;
    begin_drawing(rt, c)?;
    let result = match callback {
        V::Void | V::Null => Ok(V::Void),
        cb => {
            let cb = match cb {
                V::Closure(cl) if cl.this_obj.is_none() => V::Closure(Closure::new(cl.object, Some(h))),
                V::Closure(cl) => V::Closure(Closure::new(cl.object, Some(h))),
                V::Object(f) => V::Closure(Closure::new(f, Some(h))),
                other => other,
            };
            let prev = std::mem::replace(&mut rt.host_mut().can_suspend, false);
            let r = rt.call_function(cb, vec![V::Integer(w), V::Integer(hh), param]);
            rt.host_mut().can_suspend = prev;
            r
        }
    };
    if let Err(e) = result {
        end_drawing(rt, c)?;
        return Err(e);
    }
    rt.set_object_member(c, RENDER_TARGET, V::Void);
    bind_target(rt, c)?;
    let out: Readback = Arc::default();
    push(rt, Op::Read { target, rect: [0, 0, size[0], size[1]], out: out.clone() })?;
    end_drawing(rt, c)?;
    let unpremultiply = comp(rt, h)?.unpremultiply;
    if rt.host().can_suspend && rt.host().gpu.pending.is_none() {
        submit(rt)?;
        st(rt).pending = Some((layer, size, out, unpremultiply));
        rt.request_suspend();
        return Ok(());
    }
    finish(rt)?;
    let px = take(&out)?;
    deliver(rt, layer, size, px, unpremultiply)
}
fn install_compositor(rt: &mut Rt) {
    let c = class(rt, "GLCompositor", |rt, t, a| {
        let h = this_of(rt, t, "GLCompositor")?;
        let window = a.first().and_then(|v| obj_of(rt, v)).filter(|w| rt.host().windows.contains_key(&w.0));
        if window.is_none() {
            return Err(err("GLCompositor: the first argument must be a Window"));
        }
        let canvas = rt.construct(rt.global_member("Canvas"), vec![])?;
        let ch = obj_of(rt, &canvas).ok_or_else(|| err("GLCompositor: Canvas unavailable"))?;
        rt.set_object_member(h, "__canvas", V::Object(ch));
        st(rt).compositors.insert(h.0, Compositor { target: None, canvas: ch, size: [32, 32], unpremultiply: false });
        Ok(V::Void)
    });
    method(rt, c, "setScreenSize", |rt, t, a| {
        let h = this_of(rt, t, "GLCompositor.setScreenSize")?;
        let size = [int(&a, 0)?, int(&a, 1)?];
        st(rt).compositors.get_mut(&h.0).ok_or_else(|| err("GLCompositor instance required"))?.size = size;
        Ok(V::Void)
    });
    method(rt, c, "capture", |rt, t, a| {
        let h = this_of(rt, t, "GLCompositor.capture")?;
        comp(rt, h)?;
        compositor_capture(rt, h, &a)?;
        Ok(V::Void)
    });
    method(rt, c, "drawLayer", |rt, t, a| {
        let h = this_of(rt, t, "GLCompositor.drawLayer")?;
        comp(rt, h)?;
        if a.len() < 7 {
            return Err(TjsError::bad_param_count());
        }
        let layer = layer_arg(rt, &a[0])?;
        let m = [real(&a, 1)?, real(&a, 2)?, real(&a, 3)?, real(&a, 4)?, real(&a, 5)?, real(&a, 6)?].map(|v| v as f32);
        let opacity = given(&a, 7).map(V::to_integer).transpose()?.unwrap_or(255);
        draw_layer(rt, h, layer, m, opacity)?;
        Ok(V::Void)
    });
    method(rt, c, "copyLayer", |rt, t, a| {
        let h = this_of(rt, t, "GLCompositor.copyLayer")?;
        comp(rt, h)?;
        if a.len() < 3 {
            return Err(TjsError::bad_param_count());
        }
        let layer = layer_arg(rt, &a[0])?;
        let (x, y) = (int(&a, 1)? as f32, int(&a, 2)? as f32);
        draw_layer(rt, h, layer, [1., 0., 0., 1., x, y], 255)?;
        Ok(V::Void)
    });
    method(rt, c, "makeCurrent", |rt, t, _| {
        comp(rt, this_of(rt, t, "GLCompositor.makeCurrent")?)?;
        Ok(V::Void)
    });
    read_only(rt, c, "canvas", |rt, h| {
        comp(rt, h)?;
        Ok(rt.object_member(h, "__canvas"))
    });
    rt.register_object_native_property(
        c,
        "blendMode",
        |rt, t| {
            let h = this_of(rt, t, "blendMode")?;
            Ok(V::Integer(cv(rt, comp(rt, h)?.canvas)?.blend))
        },
        |rt, t, v| {
            let h = this_of(rt, t, "blendMode")?;
            let c = comp(rt, h)?.canvas;
            cv_mut(rt, c)?.blend = v.to_integer()?;
            Ok(())
        },
    );
    rt.register_object_native_property(
        c,
        "unpremultiply",
        |rt, t| Ok(V::Integer(comp(rt, this_of(rt, t, "unpremultiply")?)?.unpremultiply.into())),
        |rt, t, v| {
            let h = this_of(rt, t, "unpremultiply")?;
            let n = v.to_integer()? != 0;
            st(rt).compositors.get_mut(&h.0).ok_or_else(|| err("GLCompositor instance required"))?.unpremultiply = n;
            Ok(())
        },
    );
    for (name, k) in [("screenWidth", 0usize), ("screenHeight", 1)] {
        rt.register_object_native_property(
            c,
            name,
            move |rt, t| Ok(V::Integer(comp(rt, this_of(rt, t, name)?)?.size[k])),
            move |rt, t, v| {
                let h = this_of(rt, t, name)?;
                let n = v.to_integer()?;
                st(rt).compositors.get_mut(&h.0).ok_or_else(|| err("GLCompositor instance required"))?.size[k] = n;
                Ok(())
            },
        );
    }
    // No GL context exists in GPU mode.
    rt.register_object_native_property(c, "GLGetProcAddress", |_, _| Ok(V::Integer(0)), crate::natives::read_only);
}

pub(super) fn install(rt: &mut Rt) {
    install_canvas(rt);
    install_compositor(rt);
}
