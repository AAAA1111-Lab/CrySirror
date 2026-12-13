// SPDX-License-Identifier: MPL-2.0
//! Unity 2018 sprite channels. Slices are non-owning views into the CLR's
//! guest address space. A renderer gets its own writable copy until publish.
use super::{jobs, material, mesh, on, props};
use crate::native::{
    Engine, R, Shared, host,
    math::{boolean, f32_arg, put},
};
use crysirror_dotnet::clr::{Runtime, Value, heap::RootedObject};
use glam::{Vec2, Vec3, Vec4};
use std::collections::HashMap;

const DATA: &str = "UnityEngine.Experimental.U2D.SpriteDataAccessExtensions";
const RENDER: &str = "UnityEngine.Experimental.U2D.SpriteRendererDataAccessExtensions";
const SNAP: &str = "UnityEngine.Experimental.U2D.PixelPerfectRendering";
const BONE: &str = "UnityEngine.Experimental.U2D.SpriteBone";
const INDEX: i32 = 12;
const POSE: i32 = 13;
const WEIGHT: i32 = 14;
fn stride(k: i32) -> R<usize> {
    match k {
        0 | 1 => Ok(12),
        2 => Ok(16),
        3 => Ok(4),
        4..=11 => Ok(8),
        INDEX => Ok(2),
        POSE => Ok(64),
        WEIGHT => Ok(32),
        _ => Err(host("invalid sprite channel")),
    }
}
fn attribute(v: &Value) -> R<i32> {
    let k = v.as_i32()?;
    if !(0..12).contains(&k) {
        return Err(host("invalid VertexAttribute"));
    }
    Ok(k)
}
fn count(n: i32) -> R<usize> {
    if !(0..=1_048_576).contains(&n) {
        return Err(host("sprite buffer count out of range"));
    }
    Ok(n as usize)
}
#[derive(Default, Clone, Copy)]
struct Slice {
    addr: usize,
    n: usize,
}
impl Slice {
    fn read(self, vm: &mut Runtime, k: i32) -> R<Vec<u8>> {
        if self.n == 0 {
            return Ok(Vec::new());
        }
        Ok(vm.read_native(self.addr, self.n * stride(k)?)?)
    }
    fn release(self, vm: &mut Runtime) -> R<()> {
        if self.addr != 0 {
            vm.release_domain_storage(self.addr)?;
        }
        Ok(())
    }
}
#[derive(Default)]
struct Channels {
    authored: bool,
    views: HashMap<i32, Slice>,
}
impl Channels {
    fn release(self, vm: &mut Runtime) -> R<()> {
        for v in self.views.into_values() {
            v.release(vm)?;
        }
        Ok(())
    }
    fn set(&mut self, vm: &mut Runtime, k: i32, bytes: &[u8]) -> R<()> {
        let step = stride(k)?;
        self.authored = true;
        let n = bytes.len() / step;
        count(n as i32)?;
        if bytes.len() % step != 0 {
            return Err(host("invalid channel byte count"));
        }
        if let Some(old) = self.views.get(&k)
            && old.n == n
        {
            if n > 0 {
                vm.write_native(old.addr, bytes)?;
            }
            return Ok(());
        }
        let addr = if n == 0 {
            0
        } else {
            let a = vm.allocate_domain_storage(bytes.len(), 16)?;
            if let Err(err) = vm.write_native(a, bytes) {
                vm.release_domain_storage(a)?;
                return Err(err);
            }
            a
        };
        if let Some(old) = self.views.insert(k, Slice { addr, n }) {
            old.release(vm)?
        }
        Ok(())
    }
    fn vertices(&self) -> usize {
        self.views.get(&0).map_or(0, |v| v.n)
    }
    fn resize(&mut self, vm: &mut Runtime, n: usize) -> R<()> {
        if n == self.vertices() {
            return Ok(());
        }
        let mut next = Self::default();
        for (&k, &view) in &self.views {
            if k == INDEX || k == POSE {
                continue;
            }
            let mut data = view.read(vm, k)?;
            data.resize(n * stride(k)?, 0);
            if let Err(err) = next.set(vm, k, &data) {
                next.release(vm)?;
                return Err(err);
            }
        }
        for k in [INDEX, POSE] {
            if let Some(s) = self.views.remove(&k) {
                next.views.insert(k, s);
            }
        }
        std::mem::replace(self, next).release(vm)
    }
}
#[derive(Default)]
struct Deform {
    sprite: i32,
    buffers: Channels,
    published: Option<Vec<u8>>,
    bounds: Option<(Vec3, Vec3)>,
}
#[derive(Default)]
pub(crate) struct Storage {
    data: HashMap<i32, Channels>,
    bones: HashMap<i32, RootedObject>,
    deform: HashMap<i32, Deform>,
    pub snap: f32,
}
impl Storage {
    pub(super) fn invalidate(&mut self, vm: &mut Runtime, id: i32) -> R<()> {
        if let Some(data) = self.data.remove(&id) {
            data.release(vm)?;
        }
        let ids = self
            .deform
            .iter()
            .filter_map(|(&rid, d)| (d.sprite == id).then_some(rid))
            .collect::<Vec<_>>();
        for rid in ids {
            self.clear_renderer(vm, rid)?;
        }
        Ok(())
    }
    fn clear_renderer(&mut self, vm: &mut Runtime, rid: i32) -> R<()> {
        if let Some(d) = self.deform.remove(&rid) {
            d.buffers.release(vm)?;
        }
        Ok(())
    }
    pub(crate) fn remove(&mut self, vm: &mut Runtime, id: i32) -> R<()> {
        self.bones.remove(&id);
        self.invalidate(vm, id)?;
        self.clear_renderer(vm, id)
    }
    pub(super) fn bounds(&self, id: i32) -> Option<(Vec3, Vec3)> {
        self.deform.get(&id)?.bounds
    }
}
fn initial(e: &Engine, vm: &mut Runtime, id: i32) -> R<()> {
    if e.gfx()?.sprites.data.contains_key(&id) {
        return Ok(());
    }
    let obj = e.world()?.wrapper_opt(Some(id));
    let mut c = Channels::default();
    let result = (|| -> R<()> {
        for (what, k) in [(0, 0), (1, 4), (2, INDEX)] {
            let raw = material::raw_quad(e, vm, &obj, what)?
                .ok_or_else(|| host("missing sprite geometry"))?;
            let values = vm.array_values(&raw)?;
            let mut bytes = Vec::new();
            for v in values {
                if k == INDEX {
                    bytes.extend((v.as_i32()? as u16).to_le_bytes())
                } else {
                    let pos = e.layouts.vec2(vm, &v)?;
                    bytes.extend(pos.x.to_le_bytes());
                    bytes.extend(pos.y.to_le_bytes());
                    if k == 0 {
                        bytes.extend([0; 4]);
                    }
                }
            }
            c.set(vm, k, &bytes)?;
        }
        Ok(())
    })();
    if let Err(err) = result {
        c.release(vm)?;
        return Err(err);
    }
    c.authored = false;
    e.gfx()?.sprites.data.insert(id, c);
    Ok(())
}
fn info(e: &Engine, vm: &mut Runtime, out: &Value, k: i32, s: Slice) -> R<()> {
    let ty = e.managed_type(vm, "UnityEngine.Experimental.U2D.SpriteChannelInfo")?;
    let Value::Struct(mut v) = vm.default_value(&ty)? else {
        return Err(host("SpriteChannelInfo layout"));
    };
    for f in vm.instance_fields(&ty)? {
        let value = match vm.assembly(f.assembly)?.field(f.token)?.name.as_str() {
            "m_Buffer" => Value::NativeInt(s.addr as isize),
            "m_Count" => Value::I32(s.n as i32),
            "m_Stride" => Value::I32(stride(k)? as i32),
            "m_Offset" => Value::I32(0),
            _ => return Err(host("unknown SpriteChannelInfo field")),
        };
        v.fields.insert(f, value);
    }
    put(vm, out, Value::Struct(v))
}
fn scalar(bytes: &[u8]) -> f32 {
    f32::from_le_bytes(bytes[..4].try_into().unwrap())
}
fn pair(bytes: &[u8]) -> Vec2 {
    Vec2::new(scalar(bytes), scalar(&bytes[4..]))
}
fn indices(bytes: &[u8]) -> impl Iterator<Item = usize> + '_ {
    bytes
        .chunks_exact(2)
        .map(|v| u16::from_le_bytes([v[0], v[1]]) as usize)
}
pub(super) fn managed(e: &Engine, vm: &mut Runtime, this: &Value, what: u8) -> R<Option<Value>> {
    let id = e.world()?.id(this)?;
    let k = [0, 4, INDEX][what as usize];
    let Some(view) = e
        .gfx()?
        .sprites
        .data
        .get(&id)
        .and_then(|d| d.views.get(&k))
        .copied()
    else {
        return Ok(None);
    };
    let bytes = view.read(vm, k)?;
    let (ty, items) = if k == INDEX {
        (
            vm.builtin("System.UInt16"),
            indices(&bytes).map(|i| Value::I32(i as i32)).collect(),
        )
    } else {
        (
            e.layouts.get(vm, "UnityEngine.Vector2")?.ty,
            bytes
                .chunks_exact(stride(k)?)
                .map(|s| e.layouts.new_vec2(vm, pair(s)))
                .collect::<R<Vec<_>>>()?,
        )
    };
    Ok(Some(Value::Object(vm.new_array(ty, items)?)))
}
pub(crate) struct Geometry {
    pub vertices: Vec<(Vec3, Vec2, Vec4)>,
    pub triangles: Vec<[usize; 3]>,
}
pub(crate) fn geometry(e: &Engine, vm: &mut Runtime, id: i32, rid: i32) -> R<Option<Geometry>> {
    let g = e.gfx()?;
    let Some(c) = g.sprites.data.get(&id) else {
        return Ok(None);
    };
    if !c.authored
        && !g
            .sprites
            .deform
            .get(&rid)
            .is_some_and(|d| d.sprite == id && d.published.is_some())
    {
        // Inspecting the original buffers must not replace atlas packing,
        // draw-mode geometry or pivots with the editable fallback quad.
        return Ok(None);
    }
    let read = |vm: &mut Runtime, k| c.views.get(&k).copied().unwrap_or_default().read(vm, k);
    let pos = if let Some(p) = g
        .sprites
        .deform
        .get(&rid)
        .filter(|d| d.sprite == id)
        .and_then(|d| d.published.as_ref())
    {
        p.clone()
    } else {
        read(vm, 0)?
    };
    let uv = read(vm, 4)?;
    let colors = read(vm, 3)?;
    let idx = read(vm, INDEX)?;
    let vertices = pos
        .chunks_exact(12)
        .enumerate()
        .map(|(i, p)| {
            let col = colors.get(i * 4..i * 4 + 4).map_or(Vec4::ONE, |b| {
                Vec4::new(b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32) / 255.
            });
            (
                pair(p).extend(scalar(&p[8..])),
                uv.get(i * 8..i * 8 + 8).map_or(Vec2::ZERO, pair),
                col,
            )
        })
        .collect::<Vec<_>>();
    let triangles = idx
        .chunks_exact(6)
        .map(|s| {
            let mut i = indices(s);
            [i.next().unwrap(), i.next().unwrap(), i.next().unwrap()]
        })
        .collect::<Vec<_>>();
    if idx.len() % 6 != 0 || triangles.iter().flatten().any(|&i| i >= vertices.len()) {
        return Err(host("invalid sprite triangle data"));
    }
    Ok(Some(Geometry {
        vertices,
        triangles,
    }))
}

fn renderer_sprite(e: &Engine, vm: &mut Runtime, rid: i32) -> R<i32> {
    let sid = props::object_id(e, vm, rid, "m_Sprite")?
        .ok_or_else(|| host("SpriteRenderer missing sprite"))?;
    initial(e, vm, sid)?;
    let mut g = e.gfx()?;
    if g.sprites.deform.get(&rid).is_some_and(|d| d.sprite != sid) {
        g.sprites.clear_renderer(vm, rid)?;
    }
    g.sprites.deform.entry(rid).or_default().sprite = sid;
    Ok(sid)
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        SNAP,
        &["get_pixelSnapSpacing"],
        0,
        true,
        |e, _, _| Ok(Some(Value::F32(e.gfx()?.sprites.snap))),
    );
    on(
        vm,
        e,
        SNAP,
        &["set_pixelSnapSpacing"],
        1,
        true,
        |e, _, a| {
            e.gfx()?.sprites.snap = f32_arg(&a[0])?;
            Ok(None)
        },
    );
    for (name, arity, k) in [
        ("GetChannelInfo_Injected", 3, -1),
        ("GetIndicesInfo_Injected", 2, INDEX),
        ("GetBindPoseInfo_Injected", 2, POSE),
        ("GetBoneWeightsInfo_Injected", 2, WEIGHT),
    ] {
        on(vm, e, DATA, &[name], arity, true, move |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            initial(e, vm, id)?;
            let k = if k < 0 { attribute(&a[1])? } else { k };
            let s = e.gfx()?.sprites.data[&id]
                .views
                .get(&k)
                .copied()
                .unwrap_or_default();
            info(e, vm, &a[arity - 1], k, s)?;
            Ok(None)
        });
    }
    for (name, k) in [
        ("SetChannelData", -1),
        ("SetIndicesData", INDEX),
        ("SetBindPoseData", POSE),
        ("SetBoneWeightsData", WEIGHT),
    ] {
        on(vm, e, DATA, &[name], 3, true, move |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            initial(e, vm, id)?;
            let vertices = e.gfx()?.sprites.data[&id].vertices();
            let (k, n, src) = if k < 0 {
                (attribute(&a[1])?, vertices, &a[2])
            } else {
                (k, count(a[2].as_i32()?)?, &a[1])
            };
            if k == WEIGHT && n != vertices {
                return Err(host("bone weights must match sprite vertex count"));
            }
            let bytes = if n == 0 {
                vec![]
            } else {
                vm.read_native(src.as_native_int()? as usize, n * stride(k)?)?
            };
            e.gfx()?
                .sprites
                .data
                .get_mut(&id)
                .unwrap()
                .set(vm, k, &bytes)?;
            Ok(None)
        });
    }
    on(vm, e, DATA, &["GetVertexCount"], 1, true, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        initial(e, vm, id)?;
        Ok(Some(Value::I32(
            e.gfx()?.sprites.data[&id].vertices() as i32
        )))
    });
    on(vm, e, DATA, &["SetVertexCount"], 2, true, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let n = count(a[1].as_i32()?)?;
        initial(e, vm, id)?;
        let mut g = e.gfx()?;
        let s = &mut g.sprites;
        if s.data[&id].vertices() != n {
            s.data.get_mut(&id).unwrap().resize(vm, n)?;
            let ids = s
                .deform
                .iter()
                .filter_map(|(&i, d)| (d.sprite == id).then_some(i))
                .collect::<Vec<_>>();
            for i in ids {
                s.clear_renderer(vm, i)?;
            }
        }
        Ok(None)
    });
    on(vm, e, DATA, &["HasVertexAttribute"], 2, true, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        initial(e, vm, id)?;
        Ok(boolean(
            e.gfx()?.sprites.data[&id]
                .views
                .contains_key(&attribute(&a[1])?),
        ))
    });
    for set in [false, true] {
        on(
            vm,
            e,
            DATA,
            &[if set { "SetBoneData" } else { "GetBoneInfo" }],
            if set { 2 } else { 1 },
            true,
            move |e, vm, a| {
                let id = e.world()?.id(&a[0])?;
                let ty = e.managed_type(vm, BONE)?;
                let values = if set {
                    vm.array_values(&a[1])?
                } else if let Some(v) = e.gfx()?.sprites.bones.get(&id) {
                    vm.array_values(&Value::Object(v.object()))?
                } else {
                    vec![]
                };
                let arr = vm.new_array(ty, values)?;
                if set {
                    e.gfx()?.sprites.bones.insert(id, vm.root(arr)?);
                    Ok(None)
                } else {
                    Ok(Some(Value::Object(arr)))
                }
            },
        );
    }
    on(
        vm,
        e,
        RENDER,
        &["GetDeformableChannelInfo_Injected"],
        3,
        true,
        |e, vm, a| {
            let rid = e.world()?.id(&a[0])?;
            let sid = renderer_sprite(e, vm, rid)?;
            let k = attribute(&a[1])?;
            let s = {
                let mut g = e.gfx()?;
                let state = &mut g.sprites;
                let source = state.data[&sid].views.get(&k).copied().unwrap_or_default();
                let c = &mut state.deform.get_mut(&rid).unwrap().buffers;
                if !c.views.contains_key(&k) {
                    let bytes = source.read(vm, k)?;
                    c.set(vm, k, &bytes)?;
                }
                c.views[&k]
            };
            info(e, vm, &a[2], k, s)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        RENDER,
        &["UpdateDeformableBuffer_Injected"],
        2,
        true,
        |e, vm, a| {
            let rid = e.world()?.id(&a[0])?;
            jobs::complete_all(e, vm)?;
            renderer_sprite(e, vm, rid)?;
            let mut g = e.gfx()?;
            let d = g.sprites.deform.get_mut(&rid).unwrap();
            let pos = d
                .buffers
                .views
                .get(&0)
                .ok_or_else(|| host("missing deformable positions"))?;
            d.published = Some(pos.read(vm, 0)?);
            Ok(None)
        },
    );
    on(
        vm,
        e,
        RENDER,
        &["SetLocalAABB_Injected"],
        2,
        true,
        |e, vm, a| {
            let rid = e.world()?.id(&a[0])?;
            renderer_sprite(e, vm, rid)?;
            let bounds = mesh::read_bounds(e, vm, &a[1])?;
            e.gfx()?.sprites.deform.get_mut(&rid).unwrap().bounds = Some(bounds);
            Ok(None)
        },
    );
    on(
        vm,
        e,
        RENDER,
        &["DeactivateDeformableBuffer"],
        1,
        true,
        |e, vm, a| {
            let rid = e.world()?.id(&a[0])?;
            e.gfx()?.sprites.clear_renderer(vm, rid)?;
            Ok(None)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channel_ownership_and_renderer_isolation() -> anyhow::Result<()> {
        let e = crate::native::session::empty_engine("2018.2.21f1", [640, 480]);
        let mut vm = Runtime::with_game_config(Default::default());
        let mut c = Channels::default();
        c.set(&mut vm, 0, &[0; 36])?;
        c.set(&mut vm, INDEX, &[0, 0, 1, 0, 2, 0])?;
        c.set(&mut vm, 3, &[127; 12])?;
        let old = c.views[&0].addr;
        vm.write_native(old, &1.5f32.to_le_bytes())?;
        let mut d = Deform {
            sprite: 1,
            ..Default::default()
        };
        d.buffers.set(&mut vm, 0, &[0; 36])?;
        let deform = d.buffers.views[&0];
        vm.write_native(deform.addr, &2.5f32.to_le_bytes())?;
        d.published = Some(deform.read(&mut vm, 0)?);
        e.gfx()?.sprites.data.insert(1, c);
        e.gfx()?.sprites.deform.insert(2, d);
        let drawn = geometry(&e, &mut vm, 1, 2)?.unwrap();
        assert_eq!(drawn.triangles, vec![[0, 1, 2]]);
        assert_eq!(drawn.vertices[0].0.x, 2.5);
        assert_eq!(drawn.vertices[0].2.x, 127. / 255.);
        assert_eq!(geometry(&e, &mut vm, 1, 3)?.unwrap().vertices[0].0.x, 1.5);
        e.gfx()?.sprites.clear_renderer(&mut vm, 2)?;
        assert!(vm.read_native(deform.addr, 1).is_err());
        assert_eq!(geometry(&e, &mut vm, 1, 2)?.unwrap().vertices[0].0.x, 1.5);
        e.gfx()?
            .sprites
            .data
            .get_mut(&1)
            .unwrap()
            .resize(&mut vm, 4)?;
        assert!(vm.read_native(old, 1).is_err());
        assert_eq!(
            geometry(&e, &mut vm, 1, 2)?.unwrap().vertices[3].0,
            Vec3::ZERO
        );
        e.gfx()?.sprites.remove(&mut vm, 1)?;
        assert!(geometry(&e, &mut vm, 1, 2)?.is_none());
        Ok(())
    }
    #[test]
    #[ignore = "Unity 2018 CoreModule only"]
    fn channels_with_managed_sprite() -> anyhow::Result<()> {
        let mut vm = Runtime::with_game_config(Default::default());
        let dir = std::path::PathBuf::from(std::env::var_os("UNITY_MODULES_2018").unwrap());
        let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        let e = crate::native::session::empty_engine("2018.2.21f1", [640, 480]);
        crate::native::bind::install(&mut vm, &e);
        let ty = e.managed_type(&vm, "UnityEngine.Sprite")?;
        let obj = vm.new_object(&ty)?;
        let id = material::new_asset(&e, &mut vm, obj, 213, "", Default::default())?;
        let invoke = |vm: &mut Runtime, name: &str, args: &[Value]| -> R<Value> {
            let h = vm.find_method(core, DATA, name, args.len() + 1)?;
            let mut a = vec![Value::Object(obj)];
            a.extend_from_slice(args);
            Ok(vm.invoke(h, &a)?.unwrap_or(Value::Null))
        };
        assert_eq!(invoke(&mut vm, "GetVertexCount", &[])?.as_i32()?, 4);
        invoke(&mut vm, "SetVertexCount", &[Value::I32(3)])?;
        let buf = vm.allocate_domain_storage(64, 16)?;
        vm.write_native(buf, &[0; 64])?;
        vm.write_native(buf, &4.25f32.to_le_bytes())?;
        invoke(
            &mut vm,
            "SetChannelData",
            &[Value::I32(0), Value::NativeInt(buf as isize)],
        )?;
        vm.write_native(buf, &[0, 0, 1, 0, 2, 0])?;
        invoke(
            &mut vm,
            "SetIndicesData",
            &[Value::NativeInt(buf as isize), Value::I32(3)],
        )?;
        let geo = geometry(&e, &mut vm, id, 0)?.unwrap();
        assert_eq!(geo.vertices[0].0.x, 4.25);
        assert_eq!(geo.triangles, vec![[0, 1, 2]]);
        let v = invoke(&mut vm, "GetChannelInfo", &[Value::I32(0)])?;
        let Value::Struct(s) = v else { panic!() };
        for (k, val) in s.fields {
            match vm.assembly(k.assembly)?.field(k.token)?.name.as_str() {
                "m_Count" => assert_eq!(val.as_i32()?, 3),
                "m_Stride" => assert_eq!(val.as_i32()?, 12),
                "m_Buffer" => assert_eq!(
                    vm.read_native(val.as_native_int()? as usize, 4)?,
                    4.25f32.to_le_bytes()
                ),
                _ => {}
            }
        }
        Ok(())
    }
}
