// SPDX-License-Identifier: MPL-2.0
//! Typed position/normal/tangent/color/UV array channels for exact recent
//! Linux Mono Mesh methods. Unity 6.5–6.7 submits writes via Span<byte>.
use super::{CLASS_MESH, get_channel, managed_buffer, mesh, set_channel, update, upload};
use crate::native::{
    Engine, R, Shared,
    bind::{managed_utf16, props::mono6},
    host,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ObjectData,
};
use glam::Vec4;

const CORE: &str = "UnityEngine.CoreModule";
const MESH: &str = "UnityEngine.Mesh";
const SET: &str = "SetArrayForChannelImpl_Injected";
const VEC: &str = "UnityEngine.Vector3";
const GET: &str = "GetAllocArrayFromChannelImpl_Injected";
const CHANNEL: &str = "UnityEngine.Rendering.VertexAttribute";
const FORMAT: &str = "UnityEngine.Rendering.VertexAttributeFormat";
const FLAGS: &str = "UnityEngine.Rendering.MeshUpdateFlags";

#[derive(Clone)]
enum Source {
    Array,
    Span(TypeHandle),
}

pub(super) fn element(ch: i32, format: i32, dim: i32) -> Option<&'static str> {
    match (ch, format, dim) {
        (0 | 1, 0, 3) => Some(VEC),
        (2, 0, 4) => Some("UnityEngine.Vector4"),
        (3, 0, 4) => Some("UnityEngine.Color"),
        (3, 2, 4) => Some("UnityEngine.Color32"),
        (4..=11, 0, 2) => Some("UnityEngine.Vector2"),
        _ => None,
    }
}

fn read_vectors<const WIDTH: usize>(
    vm: &mut Runtime,
    source: &Value,
    span: &TypeHandle,
    declared: usize,
    start: usize,
    count: usize,
    rgba_bytes: bool,
) -> R<Vec<Vec4>> {
    managed_buffer::read::<Vec4, WIDTH>(vm, source, span, Some(declared), start, count, |row| {
        decode_row(&row, rgba_bytes)
    })
}

pub(super) fn decode_row(row: &[u8], rgba_bytes: bool) -> R<Vec4> {
    let mut v = [0.0f32; 4];
    if rgba_bytes {
        if row.len() != 4 {
            return Err(host("invalid Mesh Color32 row width"));
        }
        for (dst, &src) in v.iter_mut().zip(row) {
            *dst = f32::from(src) * (1.0 / 255.0);
        }
    } else {
        if !matches!(row.len(), 8 | 12 | 16) {
            return Err(host("invalid Mesh float row width"));
        }
        for (dst, src) in v.iter_mut().zip(row.chunks_exact(4)) {
            *dst = f32::from_le_bytes(src.try_into().unwrap());
        }
    }
    let v = Vec4::from(v);
    if v.is_finite() {
        Ok(v)
    } else {
        Err(host("non-finite Mesh channel value"))
    }
}

fn write_span(
    vm: &mut Runtime,
    e: &Engine,
    id: i32,
    source: &Value,
    span: &TypeHandle,
    declared: usize,
    start: usize,
    count: usize,
    ch: i32,
    format: i32,
    dim: i32,
) -> R<()> {
    let rows = match (format, dim) {
        (2, 4) => read_vectors::<4>(vm, source, span, declared, start, count, true)?,
        (0, 2) => read_vectors::<8>(vm, source, span, declared, start, count, false)?,
        (0, 3) => read_vectors::<12>(vm, source, span, declared, start, count, false)?,
        (0, 4) => read_vectors::<16>(vm, source, span, declared, start, count, false)?,
        _ => return Err(host("unsupported Mesh channel byte width")),
    };
    publish_rows(e, id, ch, rows)
}

pub(super) fn publish_rows(e: &Engine, id: i32, ch: i32, rows: Vec<Vec4>) -> R<()> {
    // Validate completely before editing the same live renderer geometry.
    update(e, id, |m| match ch {
        0 => upload::write(
            &mut m.positions,
            m.dynamic,
            rows.into_iter().map(Vec4::truncate),
        ),
        1 => upload::write(
            &mut m.normals,
            m.dynamic,
            rows.into_iter().map(Vec4::truncate),
        ),
        2 => upload::write(&mut m.tangents, m.dynamic, rows.into_iter()),
        3 => upload::write(
            &mut m.colors,
            m.dynamic,
            rows.into_iter().map(|v| v.to_array()),
        ),
        uv => upload::write(&mut m.uv[(uv - 4) as usize], m.dynamic, rows.into_iter()),
    })
}

fn install_getter(
    vm: &mut Runtime,
    e: &Shared,
    asm: usize,
    owner: &TypeHandle,
    ch: &TypeHandle,
    fmt: &TypeHandle,
) {
    let Ok(method) = vm.find_method(asm, MESH, GET, 4) else {
        return;
    };
    let Ok(def) = vm
        .assembly(asm)
        .and_then(|m| m.method(method.token))
        .cloned()
    else {
        return;
    };
    let TypeSig::Class(array) = def.signature.return_type else {
        return;
    };
    let Ok(ty) = vm.resolve_type(asm, array, &[], &[]) else {
        return;
    };
    if vm.type_name(&ty).ok().as_deref() != Some("System.Array")
        || !mono6::matches_call(
            &def,
            &[
                TypeSig::I,
                TypeSig::ValueType(ch.token),
                TypeSig::ValueType(fmt.token),
                TypeSig::I4,
            ],
            &TypeSig::Class(array),
        )
    {
        return;
    }
    let owner = owner.clone();
    let engine = e.clone();
    vm.bind(
        MethodKey::new(
            MESH,
            GET,
            &["System.IntPtr", CHANNEL, FORMAT, "System.Int32"],
            true,
        ),
        move |vm, a| {
            let [raw, Value::I32(ch), Value::I32(fmt), Value::I32(dim)] = a else {
                return Err(host("unexpected Mesh channel readback ABI"));
            };
            let t = element(*ch, *fmt, *dim)
                .ok_or_else(|| host("unsupported Mesh channel readback format"))?;
            let value = mono6::asset_receiver(&engine, vm, &owner, CLASS_MESH, raw)?;
            let id = engine.world()?.id(&value)?;
            if mesh(&engine, id)?.script_access_disabled {
                return Err(host("Mesh channel readback is not CPU-accessible"));
            }
            let (name, values) = get_channel(&engine, vm, id, *ch, *dim as usize, *fmt == 2)?;
            if name != t {
                return Err(host("unexpected Mesh channel element type"));
            }
            let ty = engine.layouts.get(vm, t)?.ty;
            let data = values
                .iter()
                .map(|v| engine.layouts.make(vm, t, v))
                .collect::<R<Vec<_>>>()?;
            Ok(Some(Value::Object(vm.new_array(ty, data)?)))
        },
    );
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm
        .assemblies()
        .find(|(_, a)| a.name == CORE && mono6::verified_linux_core(e, a.module_version_id))
    else {
        return;
    };
    let (Ok(owner), Ok(channel), Ok(format), Ok(flags)) = (
        vm.find_type(asm, MESH),
        vm.find_type(asm, CHANNEL),
        vm.find_type(asm, FORMAT),
        vm.find_type(asm, FLAGS),
    ) else {
        return;
    };
    install_getter(vm, e, asm, &owner, &channel, &format);
    let Ok(m) = vm.find_method(asm, MESH, SET, 9) else {
        return;
    };
    let Ok(def) = vm.assembly(asm).and_then(|a| a.method(m.token)).cloned() else {
        return;
    };
    let Some(value_sig) = def.signature.params.get(4).cloned() else {
        return;
    };
    let (source, param_name) = match &value_sig {
        TypeSig::Class(array) => {
            let Ok(declared) = vm.resolve_type(asm, *array, &[], &[]) else {
                return;
            };
            if vm.type_name(&declared).ok().as_deref() != Some("System.Array") {
                return;
            }
            (Source::Array, "System.Array")
        }
        TypeSig::ByRef(_)
            if matches!(
                e.unity_version.as_str(),
                "6000.5.11f1" | "6000.6.12f1" | "6000.7.0f1"
            ) =>
        {
            let Some((_, span)) = managed_utf16::parameter(vm, asm, &value_sig) else {
                return;
            };
            if !managed_buffer::declared_vertex_span_module(vm, e, asm, &span) {
                return;
            }
            (
                Source::Span(span),
                "UnityEngine.Bindings.ManagedSpanWrapper&",
            )
        }
        _ => return,
    };
    let params = [
        TypeSig::I,
        TypeSig::ValueType(channel.token),
        TypeSig::ValueType(format.token),
        TypeSig::I4,
        value_sig,
        TypeSig::I4,
        TypeSig::I4,
        TypeSig::I4,
        TypeSig::ValueType(flags.token),
    ];
    if !mono6::matches_call(&def, &params, &TypeSig::Void) {
        return;
    }
    let engine = e.clone();
    vm.bind(
        MethodKey::new(
            MESH,
            SET,
            &[
                "System.IntPtr",
                CHANNEL,
                FORMAT,
                "System.Int32",
                param_name,
                "System.Int32",
                "System.Int32",
                "System.Int32",
                FLAGS,
            ],
            true,
        ),
        move |vm, a| -> R<Option<Value>> {
            let [
                raw,
                Value::I32(channel),
                Value::I32(format),
                Value::I32(dimension),
                src,
                declared,
                start,
                count,
                Value::I32(0),
            ] = a
            else {
                return Err(host(
                    "Mesh channel writing requires verified typed arrays and default flags",
                ));
            };
            let t = element(*channel, *format, *dimension)
                .ok_or_else(|| host("unsupported Mesh typed channel write"))?;
            let obj = mono6::asset_receiver(&engine, vm, &owner, CLASS_MESH, raw)?;
            let id = engine.world()?.id(&obj)?;
            let declared = usize::try_from(declared.as_i32()?)
                .map_err(|_| host("invalid vertex array length"))?;
            let start =
                usize::try_from(start.as_i32()?).map_err(|_| host("invalid vertex slice start"))?;
            let count =
                usize::try_from(count.as_i32()?).map_err(|_| host("invalid vertex slice count"))?;
            let valid = start.checked_add(count).is_some_and(|end| end <= declared)
                && declared <= crate::MAX_OBJECTS;
            let data = mesh(&engine, id)?;
            if !valid
                || data.script_access_disabled
                || (*channel != 0 && count != 0 && count != data.positions.len())
            {
                return Err(host("invalid or inaccessible Mesh channel slice"));
            }
            drop(data);
            let Source::Array = &source else {
                let Source::Span(span) = &source else {
                    unreachable!()
                };
                write_span(
                    vm, &engine, id, src, span, declared, start, count, *channel, *format,
                    *dimension,
                )?;
                return Ok(None);
            };
            if src.is_null() {
                if declared != 0 {
                    return Err(host("null mesh vertex source with nonzero length"));
                }
            } else {
                let element = vm.find_type(asm, t)?;
                match vm.heap.get(src.as_object()?)? {
                    ObjectData::Array {
                        element_type,
                        elements,
                        lengths,
                        lower_bounds,
                        ..
                    } if *element_type == element
                        && lengths.len() == 1
                        && lower_bounds.as_slice() == [0]
                        && declared <= elements.len() => {}
                    _ => {
                        return Err(host(
                            "input did not match the original Mesh channel element type",
                        ));
                    }
                }
            }
            // Use the existing typed channel writer, shared by the older Mono
            // routes. No native address, device pointer or unmanaged slice taken.
            set_channel(&engine, vm, id, *channel, src, count, start)?;
            Ok(None)
        },
    );
}

#[cfg(test)]
mod array_tests {
    use super::*;
    use crate::native::{bind, session};
    use anyhow::Context;
    use crysirror_dotnet::clr::MethodHandle;
    use glam::Vec3;
    use std::{env, fs, path::PathBuf};

    #[test]
    #[ignore = "set UNITY_FRAMEWORK_DIR/VERSION to an original 2023 or Unity 6.0–6.7 Linux Mono player"]
    fn original_mesh_vec3_array_populates_retained_geometry() -> anyhow::Result<()> {
        let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
        let version = env::var("UNITY_FRAMEWORK_VERSION")?;
        let mut vm = Runtime::with_game_config(Default::default());
        let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        let scripting_module = dir.join("UnityEngine.ScriptingModule.dll");
        if scripting_module.is_file() {
            vm.load_assembly(&fs::read(scripting_module)?)?;
        }
        if let Some(support) = env::var_os("UNITY_SUPPORT_DIR") {
            let scripting = PathBuf::from(support).join("Unity.Scripting.dll");
            if scripting.is_file() {
                vm.load_assembly(&fs::read(scripting)?)?;
            }
        }
        let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
        bind::install(&mut vm, &e);
        let ty = vm.find_type(asm, MESH)?;
        let vec_ty = vm.find_type(asm, VEC)?;
        let obj = Value::Object(vm.new_object(&ty)?);
        let _root = vm.root(obj.as_object()?)?;
        let ctor = vm.find_method(asm, MESH, ".ctor", 0)?;
        vm.invoke(ctor, std::slice::from_ref(&obj))?;
        let id = e.world()?.id(&obj)?;
        assert!(mesh(&e, id)?.positions.is_empty());
        let arr_type = TypeSig::SzArray(Box::new(TypeSig::ValueType(vec_ty.token)));
        let lookup = |vm: &Runtime, n: usize| -> anyhow::Result<MethodHandle> {
            let api = vm
                .assembly(asm)?
                .methods
                .iter()
                .find(|m| {
                    m.owner == ty.token
                        && m.name == "SetVertices"
                        && m.body.is_some()
                        && m.signature.params.len() == n
                        && m.signature.params.first() == Some(&arr_type)
                })
                .with_context(|| format!("official SetVertices(Vector3[], ...) arity {n}"))?;
            Ok(MethodHandle::new(asm, api.token))
        };
        let all = lookup(&vm, 1)?;
        let range = lookup(&vm, 3)?;
        let points = [
            Vec3::new(-10., 0., 0.),
            Vec3::new(-2., -1., 0.),
            Vec3::new(2., 1., 0.),
            Vec3::new(0., 0., 1.),
            Vec3::new(10., 0., 0.),
        ];
        let values = points
            .iter()
            .map(|v| e.layouts.new_vec3(&mut vm, *v))
            .collect::<R<Vec<_>>>()?;
        let vertices = Value::Object(vm.new_array(vec_ty, values)?);
        let _vertices_root = vm.root(vertices.as_object()?)?;
        vm.invoke(
            range,
            &[obj.clone(), vertices.clone(), Value::I32(1), Value::I32(3)],
        )
        .context("original Vector3[] range CIL")?;
        assert_eq!(mesh(&e, id)?.positions, points[1..4]);
        let recalc = vm.find_method(asm, MESH, "RecalculateBounds", 0)?;
        vm.invoke(recalc, &[obj.clone()])?;
        assert_eq!(
            mesh(&e, id)?.bounds,
            (Vec3::new(0., 0., 0.5), Vec3::new(2., 1., 0.5))
        );
        let count = vm.find_method(asm, MESH, "get_vertexCount", 0)?;
        assert_eq!(vm.invoke(count, &[obj.clone()])?, Some(Value::I32(3)));

        let private = vm.find_method(asm, MESH, SET, 9)?;
        let i32_type = vm.builtin("System.Int32");
        let wrong = Value::Object(vm.new_array(i32_type, vec![Value::I32(0); 5])?);
        let mut args = [
            Value::NativeInt(id as isize),
            Value::I32(0),
            Value::I32(0),
            Value::I32(3),
            wrong,
            Value::I32(5),
            Value::I32(0),
            Value::I32(5),
            Value::I32(0),
        ];
        assert!(
            vm.invoke(private.clone(), &args).is_err(),
            "unexpected element type"
        );
        args[4] = vertices.clone();
        args[6] = Value::I32(4);
        assert!(vm.invoke(private, &args).is_err(), "out-of-bounds slice");
        assert_eq!(mesh(&e, id)?.positions, points[1..4]);

        vm.invoke(all.clone(), &[obj.clone(), vertices.clone()])
            .context("original full Vector3[] CIL")?;
        assert_eq!(mesh(&e, id)?.positions, points);
        vm.invoke(all.clone(), &[obj.clone(), Value::Null])
            .context("original empty position array")?;
        assert!(mesh(&e, id)?.positions.is_empty());
        vm.invoke(all.clone(), &[obj.clone(), vertices.clone()])?;
        let upload = vm.find_method(asm, MESH, "UploadMeshData", 1)?;
        vm.invoke(upload, &[obj.clone(), Value::I32(1)])?;
        assert!(mesh(&e, id)?.script_access_disabled);
        vm.invoke(all, &[obj, Value::Null])
            .context("original post-upload access diagnostic")?;
        assert_eq!(
            mesh(&e, id)?.positions,
            points,
            "script cannot edit uploaded mesh"
        );
        eprintln!(
            "{version}: original Vector3[] CIL uploaded exact full/ranged/empty positions via the declared array or byte-span ABI, post-upload edit refused"
        );
        Ok(())
    }

    #[test]
    #[ignore = "requires the exact standalone 2023.1/.2 or Unity 6.0–6.7 Linux Mono framework"]
    fn original_mesh_typed_channels_round_trip_real_geometry() -> anyhow::Result<()> {
        let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
        let version = env::var("UNITY_FRAMEWORK_VERSION")?;
        let mut vm = Runtime::with_game_config(Default::default());
        let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        let module = dir.join("UnityEngine.ScriptingModule.dll");
        if module.is_file() {
            vm.load_assembly(&fs::read(module)?)?;
        }
        if let Some(support) = env::var_os("UNITY_SUPPORT_DIR") {
            let module = PathBuf::from(support).join("Unity.Scripting.dll");
            if module.is_file() {
                vm.load_assembly(&fs::read(module)?)?;
            }
        }
        let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
        bind::install(&mut vm, &e);
        let mesh_ty = vm.find_type(asm, MESH)?;
        let object = Value::Object(vm.new_object(&mesh_ty)?);
        let _object = vm.root(object.as_object()?)?;
        let ctor = vm.find_method(asm, MESH, ".ctor", 0)?;
        vm.invoke(ctor, &[object.clone()])?;
        let id = e.world()?.id(&object)?;
        let vals: [(&str, &str, &[&[f32]]); 7] = [
            (
                "vertices",
                VEC,
                &[&[0.0, 0.0, 0.0], &[2.0, 0.0, 0.0], &[0.0, 3.0, 0.0]],
            ),
            (
                "normals",
                VEC,
                &[&[0.0, 0.0, 1.0], &[0.0, 1.0, 0.0], &[1.0, 0.0, 0.0]],
            ),
            (
                "tangents",
                "UnityEngine.Vector4",
                &[
                    &[1.0, 0.0, 0.0, -1.0],
                    &[0.0, 1.0, 0.0, 1.0],
                    &[0.0, 0.0, 1.0, 1.0],
                ],
            ),
            (
                "colors32",
                "UnityEngine.Color32",
                &[
                    &[32.0, 64.0, 128.0, 192.0],
                    &[0.0, 255.0, 128.0, 255.0],
                    &[255.0, 0.0, 64.0, 255.0],
                ],
            ),
            (
                "colors",
                "UnityEngine.Color",
                &[
                    &[0.0, 0.5, 0.25, 1.0],
                    &[0.25, 0.5, 0.0, 0.5],
                    &[1.0, 1.0, 0.25, 0.75],
                ],
            ),
            (
                "uv",
                "UnityEngine.Vector2",
                &[&[0.0, 0.25], &[0.5, 0.0], &[0.75, 1.0]],
            ),
            (
                "uv3",
                "UnityEngine.Vector2",
                &[&[0.5, 0.75], &[1.0, 1.0], &[0.25, 0.0]],
            ),
        ];
        for (name, element, values) in vals {
            let write = vm.find_method(asm, MESH, &format!("set_{name}"), 1)?;
            let read = vm.find_method(asm, MESH, &format!("get_{name}"), 0)?;
            let source = values
                .iter()
                .map(|v| e.layouts.make(&mut vm, element, v))
                .collect::<R<Vec<_>>>()?;
            let ty = vm.find_type(asm, element)?;
            let src = Value::Object(vm.new_array(ty, source)?);
            let _src = vm.root(src.as_object()?)?;
            vm.invoke(write, &[object.clone(), src])
                .with_context(|| format!("original public Mesh.{name} setter"))?;
            let dst = vm
                .invoke(read, &[object.clone()])
                .with_context(|| format!("original public Mesh.{name} getter"))?
                .context("Mesh channel returned no array")?;
            let _dst = vm.root(dst.as_object()?)?;
            let arr = vm.array_values(&dst)?;
            assert_eq!(arr.len(), 3, "Mesh channel {name}");
            for (p, target) in arr.iter().zip(values) {
                assert_eq!(
                    e.layouts.read(&mut vm, element, p)?,
                    *target,
                    "Mesh channel {name}"
                );
            }
        }
        let value = mesh(&e, id)?;
        assert_eq!(value.positions[1], Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(value.normals[0], Vec3::Z);
        assert_eq!(value.tangents[0].w, -1.0);
        assert_eq!(value.uv[0][0].to_array(), [0.0, 0.25, 0.0, 0.0]);
        assert_eq!(value.uv[2][0].to_array(), [0.5, 0.75, 0.0, 0.0]);
        assert_eq!(value.colors[0], [0.0, 0.5, 0.25, 1.0]);
        let upload = vm.find_method(asm, MESH, "UploadMeshData", 1)?;
        vm.invoke(upload, &[object.clone(), Value::I32(1)])?;
        let read = vm.find_method(asm, MESH, "get_normals", 0)?;
        let dst = vm
            .invoke(read, &[object])?
            .context("original uploaded Mesh normals returned no array")?;
        assert!(vm.array_values(&dst)?.is_empty());
        assert_eq!(mesh(&e, id)?.normals[0], Vec3::Z);
        eprintln!(
            "{version}: seven original Mesh typed property round-trips (including packed Color32 and two UV sets), exact retained geometry after upload"
        );
        Ok(())
    }
}
