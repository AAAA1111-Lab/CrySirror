// SPDX-License-Identifier: MPL-2.0
//! The verified UInt16 rigid Mesh layout in Unity 3.0/3.1 Windows
//! default resources. Do not substitute a modern VertexData or compress
//! skin/packed meshes into a nominal empty work product.
use super::{Engine, MeshData, R, Runtime, Shared, SubMesh, Value, mesh, on};
use crate::Reader;
use anyhow::{Context, Result, ensure};
use crysirror_dotnet::clr::metadata::TypeSig;
use glam::{Vec3, Vec4};
use std::sync::Arc;

const OWNER: &str = "UnityEngine.Mesh";
struct Part {
    start: usize,
    elements: usize,
    strip: u32,
    triangles: usize,
    first_vertex: usize,
    vertices: usize,
}
fn align(r: &mut Reader<'_>) -> Result<()> {
    r.take((4 - r.position() % 4) % 4)?;
    Ok(())
}
fn floats<const N: usize>(r: &mut Reader<'_>) -> Result<[f32; N]> {
    let words = r.f32s::<N>()?;
    ensure!(
        words.iter().all(|x| x.is_finite()),
        "nonfinite Unity format-8 Mesh geometry"
    );
    Ok(words)
}
fn channel<const N: usize>(r: &mut Reader<'_>, vertices: usize) -> Result<Vec<[f32; N]>> {
    let n = r.count(4 * N)?;
    ensure!(n == 0 || n == vertices, "Unity format-8 Mesh channel count");
    (0..n).map(|_| floats::<N>(r)).collect()
}
fn vector(r: &mut Reader<'_>, max: usize) -> Result<Vec<u8>> {
    let n = r.count(1)?;
    ensure!(n <= max, "Unity format-8 Mesh vector exceeds budget");
    let bytes = r.take(n)?.to_vec();
    align(r)?;
    Ok(bytes)
}

/// Native GetTriangles selects the UInt16 strip branch when isTriStrip
/// is nonzero. Its window advances on degenerates and swaps the first
/// pair only on odd windows. The two official builds carry flag 2.
pub(super) fn decode(bytes: &[u8]) -> Result<MeshData> {
    let mut r = Reader::new(bytes);
    let name = vector(&mut r, 16 * 1024)?;
    std::str::from_utf8(&name).context("Unity format-8 Mesh name")?;
    ensure!(
        r.u32()? == 1,
        "unverified Unity format-8 32-bit index buffer"
    );
    let n = r.count(48)?;
    ensure!(n <= 4096, "Unity format-8 Mesh submesh count");
    let mut parts = Vec::with_capacity(n);
    for _ in 0..n {
        parts.push(Part {
            start: r.u32()? as usize,
            elements: r.u32()? as usize,
            strip: r.u32()?,
            triangles: r.u32()? as usize,
            first_vertex: r.u32()? as usize,
            vertices: r.u32()? as usize,
        });
        floats::<6>(&mut r)?; // exact local submesh AABB
    }
    ensure!(r.u8()? == 0, "packed Unity format-8 Mesh unsupported");
    align(&mut r)?;
    let index = vector(&mut r, 16 << 20)?;
    let n = r.count(12)?;
    ensure!(n <= 65536, "too many Unity format-8 UInt16 Mesh vertices");
    let positions = (0..n)
        .map(|_| Ok(Vec3::from(floats::<3>(&mut r)?)))
        .collect::<Result<_>>()?;
    ensure!(
        r.u32()? == 0 && r.u32()? == 0,
        "Unity format-8 skin and bind pose unsupported"
    );
    let uv0 = channel::<2>(&mut r, n)?;
    let uv1 = channel::<2>(&mut r, n)?;
    let tangents = channel::<4>(&mut r, n)?
        .into_iter()
        .map(Vec4::from)
        .collect();
    let normals = channel::<3>(&mut r, n)?
        .into_iter()
        .map(Vec3::from)
        .collect();
    // Five empty float packs (20 B each) and five empty integer
    // packs (12 B each), as transferred even with no compression.
    ensure!(
        r.take(160)?.iter().all(|&b| b == 0),
        "unexpected packed channels in rigid Unity format-8 Mesh"
    );
    let center = Vec3::from(floats::<3>(&mut r)?);
    let extent = Vec3::from(floats::<3>(&mut r)?);
    ensure!(
        extent.min_element() >= 0.,
        "negative Unity format-8 Mesh bounds"
    );
    ensure!(
        r.u32()? == 0,
        "unverified serialized Unity format-8 vertex colors"
    );
    let collision = r.count(4)?;
    r.take(collision * 4)?;
    r.take(8)?; // collision vertex count, mesh usage flags: not render indices
    ensure!(
        r.remaining() == 0,
        "Unity format-8 Mesh has trailing fields"
    );
    let mut submeshes = Vec::with_capacity(parts.len());
    let mut total = 0usize;
    for part in parts {
        ensure!(
            part.first_vertex
                .checked_add(part.vertices)
                .is_some_and(|end| end <= n)
                && part.start % 2 == 0,
            "invalid Unity format-8 submesh vertex/index range"
        );
        ensure!(
            part.triangles <= 2 << 20 && part.elements <= 8 << 20,
            "Unity format-8 submesh exceeds budget"
        );
        let count = part.triangles * 3;
        total += count;
        ensure!(total <= 8 << 20, "Unity format-8 Mesh triangle budget");
        let index_end = part
            .start
            .checked_add(part.elements * 2)
            .context("Unity format-8 index range overflow")?;
        let indices = index
            .get(part.start..index_end)
            .context("Unity format-8 submesh outside index buffer")?
            .chunks_exact(2)
            .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
            .collect::<Vec<_>>();
        ensure!(
            indices.iter().all(|x| (*x as usize) < n),
            "Unity format-8 index outside vertex array"
        );
        let indices = if part.strip == 0 {
            indices
        } else {
            let mut tris = Vec::with_capacity(count);
            for (window, triangle) in indices.windows(3).enumerate() {
                let mut a = triangle[0];
                let mut b = triangle[1];
                let c = triangle[2];
                if a == b || a == c || b == c {
                    continue;
                }
                if window & 1 != 0 {
                    std::mem::swap(&mut a, &mut b);
                }
                tris.extend([a, b, c]);
            }
            tris
        };
        ensure!(
            indices.len() == count,
            "Unity format-8 actual triangle count mismatch"
        );
        submeshes.push(SubMesh {
            topology: 0,
            indices,
            base_vertex: 0,
        });
    }
    let mut uv: [Vec<Vec4>; 8] = Default::default();
    for (i, rows) in [uv0, uv1].into_iter().enumerate() {
        uv[i] = rows
            .into_iter()
            .map(|[u, v]| Vec4::new(u, v, 0., 0.))
            .collect();
    }
    Ok(MeshData {
        positions,
        normals,
        tangents,
        uv,
        submeshes,
        bounds: (center, extent),
        ..Default::default()
    })
}

fn array<const N: usize>(
    e: &Engine,
    vm: &mut Runtime,
    name: &str,
    rows: impl Iterator<Item = [f32; N]>,
) -> R<Value> {
    let t = e.layouts.get(vm, name)?.ty;
    let a = rows
        .map(|row| e.layouts.make(vm, name, &row))
        .collect::<R<Vec<_>>>()?;
    Ok(Value::Object(vm.new_array(t, a)?))
}
fn get(e: &Engine, value: &Value) -> R<Arc<MeshData>> {
    let id = {
        let w = e.world()?;
        let id = w.id(value)?;
        if w.obj(id)?.class != super::CLASS_MESH {
            return Err(super::host("historical Unity Mesh reader requires a Mesh"));
        }
        id
    };
    mesh(e, id)
}

/// Only direct ICALLs present in the original exact public Managed image.
/// Older 1.x can have identical public text but private CIL targets.
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    use crate::player::legacy3::{exact_release, original_main_data_engine, rigid_mesh_release};
    let release = &e.unity_version;
    let stock = crate::player::legacy5::original_stock_mesh_engine(vm, release);
    let module = if exact_release(release) || rigid_mesh_release(release) {
        original_main_data_engine(vm, release)
    } else {
        stock.map(|profile| profile.module)
    };
    let Some(module) = module else {
        return;
    };
    for (name, component, count) in [
        ("get_vertices", "UnityEngine.Vector3", 0),
        ("get_normals", "UnityEngine.Vector3", 0),
        ("get_tangents", "UnityEngine.Vector4", 0),
        ("get_uv", "UnityEngine.Vector2", 0),
        ("get_uv2", "UnityEngine.Vector2", 0),
        ("get_uv3", "UnityEngine.Vector2", 0),
        ("get_uv4", "UnityEngine.Vector2", 0),
        ("get_colors", "UnityEngine.Color", 0),
        ("get_colors32", "UnityEngine.Color32", 0),
        ("get_triangles", "System.Int32", 0),
        ("GetTriangles", "System.Int32", 1),
    ] {
        if stock.is_none() && matches!(name, "get_uv3" | "get_uv4" | "get_colors32") {
            continue;
        }
        let matches = (|| {
            let a = vm.assembly(module).ok()?;
            let method = vm.find_method(module, OWNER, name, count).ok()?;
            let m = a.method(method.token).ok()?;
            let item = if component == "System.Int32" {
                TypeSig::I4
            } else {
                TypeSig::ValueType(a.type_def_by_name(component)?)
            };
            let params: &[TypeSig] = if count == 1 { &[TypeSig::I4] } else { &[] };
            Some(
                m.signature.has_this
                    && m.signature.params == params
                    && m.signature.generic_arity == 0
                    && m.signature.return_type == TypeSig::SzArray(Box::new(item))
                    && m.flags & 7 == 6
                    && m.impl_flags & 0x1003 == 0x1000
                    && m.body.is_none(),
            )
        })();
        if matches != Some(true) {
            continue;
        }
        on(vm, e, OWNER, &[name], count, false, move |e, vm, args| {
            let m = get(e, &args[0])?;
            if m.script_access_disabled {
                return Err(crate::native::host("Unity historical mesh is not readable"));
            }
            Ok(Some(match name {
                "get_vertices" => {
                    array(e, vm, component, m.positions.iter().map(|v| v.to_array()))?
                }
                "get_normals" => array(e, vm, component, m.normals.iter().map(|v| v.to_array()))?,
                "get_tangents" => array(e, vm, component, m.tangents.iter().map(|v| v.to_array()))?,
                "get_uv" | "get_uv2" | "get_uv3" | "get_uv4" => {
                    let slot = match name {
                        "get_uv2" => 1,
                        "get_uv3" => 2,
                        "get_uv4" => 3,
                        _ => 0,
                    };
                    array(e, vm, component, m.uv[slot].iter().map(|v| [v.x, v.y]))?
                }
                "get_colors" => array(e, vm, component, m.colors.iter().copied())?,
                "get_colors32" => array(e, vm, component, m.colors.iter().map(|color| {
                    color.map(|value| (value.clamp(0., 1.) * 255.).round())
                }))?,
                "get_triangles" | "GetTriangles" => {
                    let s = if count == 0 {
                        m.submeshes.as_slice()
                    } else {
                        let i = args[1].as_i32()?;
                        match usize::try_from(i).ok().and_then(|i| m.submeshes.get(i)) {
                            Some(s) => std::slice::from_ref(s),
                            None => {
                                e.warn("Failed getting triangles. Submesh index is out of bounds.");
                                &[]
                            }
                        }
                    };
                    index_array(vm, s)?
                }
                _ => unreachable!("shape-gated reader"),
            }))
        });
    }
    if stock.is_some_and(|profile| profile.format == 17 || release == "5.4.6f3") {
        on(vm, e, OWNER, &["GetTrianglesImpl", "GetIndicesImpl"], 1, false, |e, vm, args| {
            let m = get(e, &args[0])?;
            let submesh = args[1].as_i32()?;
            let submeshes = if submesh == -1 {
                m.submeshes.as_slice()
            } else {
                m.submeshes.get(submesh as usize).map_or(&[][..], std::slice::from_ref)
            };
            Ok(Some(index_array(vm, submeshes)?))
        });
    }
}

fn index_array(vm: &mut Runtime, submeshes: &[SubMesh]) -> R<Value> {
    let values = submeshes.iter()
        .flat_map(|submesh| submesh.indices.iter().map(|&index| Value::I32(index as i32)))
        .collect();
    let int32 = vm.builtin("System.Int32");
    Ok(Value::Object(vm.new_array(int32, values)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SerializedFile;
    use std::{env, fs};
    fn sha(data: &[u8]) -> String {
        crysirror_resource::checksum::sha256(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    #[ignore = "set UNITY_FORMAT8_RESOURCES_FILENAME to the original 3.0.0f5 or 3.1.0f4 Win32 template and UNITY_3_STOCK_MESH_TABLE to stock_mesh.py TSV"]
    fn original_compact3_mesh_stock_geometry_exact() -> Result<()> {
        let data = fs::read(env::var("UNITY_FORMAT8_RESOURCES_FILENAME")?)?;
        let oracle = fs::read_to_string(env::var("UNITY_3_STOCK_MESH_TABLE")?)?;
        let stock = SerializedFile::open(crysirror_resource::io::memory(data))?;
        let mut total = 0;
        for line in oracle.lines().skip(1) {
            let p = line.split('\t').collect::<Vec<_>>();
            let id = p[0].parse()?;
            let bytes = stock.bytes_of(id)?;
            let m = decode(&bytes)?;
            assert_eq!(m.positions.len(), p[2].parse::<usize>()?);
            assert_eq!(m.submeshes.len(), p[4].parse::<usize>()?);
            let mut channel = Vec::new();
            for v in &m.positions {
                channel.extend(v.to_array().into_iter().flat_map(f32::to_le_bytes));
            }
            for v in &m.normals {
                channel.extend(v.to_array().into_iter().flat_map(f32::to_le_bytes));
            }
            for v in &m.tangents {
                channel.extend(v.to_array().into_iter().flat_map(f32::to_le_bytes));
            }
            for i in 0..2 {
                for v in &m.uv[i] {
                    channel.extend([v.x, v.y].into_iter().flat_map(f32::to_le_bytes));
                }
            }
            let indices: Vec<_> = m
                .submeshes
                .iter()
                .flat_map(|s| s.indices.iter().flat_map(|v| v.to_le_bytes()))
                .collect();
            assert_eq!(indices.len() / 12, p[3].parse::<usize>()?);
            assert_eq!(sha(&channel), p[9]);
            assert_eq!(sha(&indices), p[8]);
            assert!(decode(&bytes[..bytes.len() - 1]).is_err(), "truncated {id}");
            let name = p[1];
            if name == "Cube" {
                assert_eq!(m.bounds.0, Vec3::ZERO);
                assert_eq!(m.bounds.1, Vec3::splat(0.5));
                let mut compressed = bytes.clone();
                let n = u32::from_le_bytes(compressed[..4].try_into()?) as usize;
                let compression = 4 + n.next_multiple_of(4) + 8 + 48;
                assert_eq!(compressed[compression], 0);
                compressed[compression] = 1;
                assert!(
                    decode(&compressed)
                        .unwrap_err()
                        .to_string()
                        .contains("packed")
                );
            }
            total += 1;
        }
        assert_eq!(total, 9);
        eprintln!(
            "{}: nine original stock Mesh payloads, exact topology, 5 channels and negative controls",
            stock.unity_version
        );
        Ok(())
    }
}
