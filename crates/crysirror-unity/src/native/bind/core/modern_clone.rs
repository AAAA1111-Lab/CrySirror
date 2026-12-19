// SPDX-License-Identifier: MPL-2.0
//! Original scene hierarchy clone leaves for exact Linux standalone Mono.
//! This does not substitute the async, explicit scene, or asset object paths.
use super::hierarchy;
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::{install_owned_handle_marshaller, matches_call, verified_linux_core},
    bind::core::modern_destruction607,
    host, lifecycle, loader,
    world::{self, Kind, World},
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};
use glam::{Quat, Vec3};
use std::collections::HashSet;

const OBJECT: &str = "UnityEngine.Object";
const ROOT: &str = "Internal_CloneSingle";
const PARENT: &str = "Internal_CloneSingleWithParent";
const ROOT_WIRE: &str = "Internal_CloneSingle_Injected";
const PARENT_WIRE: &str = "Internal_CloneSingleWithParent_Injected";

#[derive(Clone, Copy)]
struct Profile {
    root: u32,
    parent: u32,
    root_wire: u32,
    parent_wire: u32,
    root_public: u32,
    parent_public: u32,
    marshal_object: u32,
    marshal_transform: u32,
    unmarshal: u32,
}
fn profile(v: &str) -> Option<Profile> {
    let (
        root,
        parent,
        root_wire,
        parent_wire,
        root_public,
        parent_public,
        marshal_object,
        marshal_transform,
        unmarshal,
    ) = match v {
        "2023.2.22f1" => (
            0x0600208d, 0x0600208e, 0x060020a1, 0x060020a2, 0x0600205f, 0x06002061, 0x2b00003b,
            0x2b000140, 0x2b000053,
        ),
        "6000.0.85f2" => (
            0x06002241, 0x06002245, 0x06002259, 0x0600225d, 0x06002210, 0x06002215, 0x2b000044,
            0x2b00014f, 0x2b00005c,
        ),
        "6000.7.0f1" => (
            0x06002591, 0x06002595, 0x060025ab, 0x060025af, 0x0600255a, 0x0600255f, 0x2b000029,
            0x2b000176, 0x2b000045,
        ),
        _ => return None,
    };
    Some(Profile {
        root,
        parent,
        root_wire,
        parent_wire,
        root_public,
        parent_public,
        marshal_object,
        marshal_transform,
        unmarshal,
    })
}
struct Entry {
    #[cfg(test)]
    a: usize,
    #[cfg(test)]
    p: Profile,
    object: TypeHandle,
    go: TypeHandle,
    tr: TypeHandle,
    mono: TypeHandle,
}

fn code_call(code: &[u8], at: usize, token: u32) -> bool {
    code.get(at) == Some(&0x28) && code.get(at + 1..at + 5) == Some(token.to_le_bytes().as_slice())
}

fn installed(vm: &Runtime, e: &Engine) -> Option<Entry> {
    let p = profile(&e.unity_version)?;
    let manager = e.bundles().ok()?.resource_file?;
    if e.files().ok()?.files.get(manager)?.file.platform != 24 {
        return None;
    }
    let (asm, a) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    })?;
    let object = vm.find_type(asm, OBJECT).ok()?;
    let go = vm.find_type(asm, "UnityEngine.GameObject").ok()?;
    let tr = vm.find_type(asm, "UnityEngine.Transform").ok()?;
    let mono = vm.find_type(asm, "UnityEngine.MonoBehaviour").ok()?;
    if [object.assembly, go.assembly, tr.assembly, mono.assembly] != [asm; 4] {
        return None;
    }
    let o = TypeSig::Class(object.token);
    let t = TypeSig::Class(tr.token);
    for (wrapper, native, public, name, wire, public_call, wire_call, managed_args, wire_args) in [
        (
            p.root,
            p.root_wire,
            p.root_public,
            ROOT,
            ROOT_WIRE,
            if e.unity_version == "6000.7.0f1" {
                12
            } else {
                14
            },
            36,
            vec![o.clone()],
            vec![TypeSig::I],
        ),
        (
            p.parent,
            p.parent_wire,
            p.parent_public,
            PARENT,
            PARENT_WIRE,
            if e.unity_version == "6000.7.0f1" {
                65
            } else {
                36
            },
            73,
            vec![o.clone(), t, TypeSig::Bool],
            vec![TypeSig::I, TypeSig::I, TypeSig::Bool],
        ),
    ] {
        let n = a.method(native).ok()?;
        let w = a.method(wrapper).ok()?;
        let b = a.method(public).ok()?;
        let wc = w.body.as_ref()?.code.as_slice();
        let bc = b.body.as_ref()?.code.as_slice();
        if [n.owner, w.owner, b.owner] != [object.token; 3]
            || n.name != wire
            || n.flags & 7 != 1
            || !matches_call(n, &wire_args, &TypeSig::I)
            || w.name != name
            || b.name != "Instantiate"
            || b.flags & 7 != 6
            || [w, b].iter().any(|x| {
                x.signature.has_this
                    || x.signature.generic_arity != 0
                    || x.signature.params != managed_args
                    || x.signature.return_type != o
            })
            || !code_call(bc, public_call, wrapper)
            || wc.len() != wire_call + 11
            || !code_call(wc, wire_call, native)
            || !code_call(wc, wire_call + 5, p.unmarshal)
            || wc[wire_call + 10] != 0x2a
            || !(if native == p.root_wire {
                code_call(wc, 16, p.marshal_object)
            } else {
                code_call(wc, 31, p.marshal_object) && code_call(wc, 52, p.marshal_transform)
            })
        {
            return None;
        }
    }
    Some(Entry {
        #[cfg(test)]
        a: asm,
        #[cfg(test)]
        p,
        object,
        go,
        tr,
        mono,
    })
}

fn live_object(
    e: &Engine,
    vm: &mut Runtime,
    entry: &Entry,
    raw: &Value,
    as_parent: bool,
) -> R<(i32, i32)> {
    let Value::NativeInt(ptr) = raw else {
        return Err(host("Instantiate requires an original IntPtr receiver"));
    };
    if *ptr == 0 {
        return Err(world::null_reference());
    }
    let id = i32::try_from(*ptr).map_err(|_| world::destroyed())?;
    let (wrapper, ty, go, script) = {
        let w = e.world()?;
        let o = w.obj(id)?;
        let v = Value::Object(o.wrapper.object());
        if w.try_id(&v) != Some(id) {
            return Err(world::destroyed());
        }
        let (go, script) = match &o.kind {
            Kind::Transform(t) if as_parent && o.ty == entry.tr && t.rect.is_none() => {
                (t.go, false)
            }
            Kind::GameObject(_) if !as_parent && o.ty == entry.go => (id, false),
            Kind::Script(s) if !as_parent && !s.destroying && s.go.is_some() => {
                (s.go.unwrap(), true)
            }
            _ => {
                return Err(host(
                    "Instantiate: only a live scene GameObject/attached script and a plain Transform parent are verified",
                ));
            }
        };
        let g = w.go(go)?;
        if (go != id && !g.components.contains(&id))
            || g.scene == loader::ASSET_SCENE
            || !w.scene(g.scene).is_some_and(|s| s.loaded)
            || g.scene != w.active_scene
        {
            return Err(host(
                "Instantiate: the selected owner must be in the active loaded scene",
            ));
        }
        if as_parent
            && e.unity_version != "6000.7.0f1"
            && g.components.iter().any(|c| {
                w.objects
                    .get(c)
                    .is_some_and(|o| matches!(&o.kind, Kind::Script(s) if s.destroying))
            })
        {
            return Err(host(
                "Instantiate: parenting during current component teardown is outside the verified scope",
            ));
        }
        (v, o.ty.clone(), go, script)
    };
    if vm.runtime_type(&wrapper)? != ty
        || !vm.type_assignable(
            &ty,
            if as_parent {
                &entry.tr
            } else if script {
                &entry.mono
            } else {
                &entry.object
            },
        )?
        || vm.get_field(wrapper.as_object()?, "m_CachedPtr")? != *raw
    {
        return Err(world::destroyed());
    }
    Ok((id, go))
}

fn preflight(w: &World, entry: &Entry, root: i32, scene: i32, parent_owner: Option<i32>) -> R<()> {
    let mut pending = vec![root];
    let mut seen = HashSet::new();
    while let Some(g) = pending.pop() {
        if Some(g) == parent_owner || seen.len() >= 4096 || !seen.insert(g) {
            return Err(host(
                "Instantiate: a parent inside the source hierarchy, cyclic or oversized scene copy is outside the verified scope",
            ));
        }
        let go = w.go(g)?;
        if go.scene != scene {
            return Err(host("Instantiate: hierarchy crosses the active scene"));
        }
        let tr = w.transform_of(g)?;
        for &id in &go.components {
            let object = w.obj(id)?;
            match &object.kind {
                Kind::Transform(x)
                    if id == tr && x.go == g && x.rect.is_none() && object.ty == entry.tr => {}
                Kind::Script(x) if x.go == Some(g) && !x.destroying => {}
                _ => {
                    return Err(host(
                        "Instantiate: hierarchy includes an unverified native component or a retiring script",
                    ));
                }
            }
        }
        for &c in &w.tr(tr)?.children {
            let child = w.tr(c)?;
            if child.parent != Some(tr) {
                return Err(host("Instantiate: invalid owned hierarchy link"));
            }
            pending.push(child.go);
        }
    }
    Ok(())
}

fn copy(
    entry: &Entry,
    e: &Engine,
    vm: &mut Runtime,
    args: &[Value],
    with_parent: bool,
) -> R<Option<Value>> {
    let (receiver, target) = match (with_parent, args) {
        (false, [raw]) => (raw, None),
        (true, [raw, parent, Value::I32(world @ (0 | 1))]) => (raw, Some((parent, *world != 0))),
        _ => {
            return Err(host(
                "Instantiate: unexpected original clone argument shape",
            ));
        }
    };
    let (original, root) = live_object(e, vm, entry, receiver, false)?;
    let parent = target
        .map(|(wire, world)| live_object(e, vm, entry, wire, true).map(|(tr, g)| (tr, g, world)))
        .transpose()?;
    let parent = if let Some((_, go, _)) = parent
        && e.unity_version == "6000.7.0f1"
        && {
            let w = e.world()?;
            modern_destruction607::flag(w.destruction607.get(&go))?
        }
    {
        // The original public managed path throws its own ArgumentException
        // before reaching here. A direct leaf call logs and falls back to
        // an unattached clone, without adding an object to the retiring GO.
        e.warn("Cannot clone object using the new parent because it is currently being destroyed. New object will be created without a parent.");
        None
    } else {
        parent
    };
    let (scene, desired) = {
        let w = e.world()?;
        let scene = w.go(root)?.scene;
        preflight(&w, entry, root, scene, parent.map(|(_, g, _)| g))?;
        let tr = w.transform_of(root)?;
        if parent.is_none() && w.tr(tr)?.parent.is_some() {
            return Err(host(
                "Instantiate without a parent: only scene-root sources are verified",
            ));
        }
        let desired = if let Some((p, _, true)) = parent {
            let matrix = w.world_matrix(p)?;
            let det = matrix.determinant();
            let q = w.world_rotation(p)?;
            if !matrix.is_finite()
                || !det.is_finite()
                || det.abs() < 1e-10
                || !q.is_finite()
                || q.length_squared() < 1e-10
            {
                return Err(host(
                    "Instantiate: destination parent has a singular or invalid pose",
                ));
            }
            let pos = matrix.inverse().transform_point3(w.world_position(tr)?);
            let rot = q.inverse() * w.world_rotation(tr)?;
            if !pos.is_finite() || !rot.is_finite() || rot.length_squared() < 1e-10 {
                return Err(host("Instantiate: resulting clone pose is not finite"));
            }
            Some((pos, rot))
        } else {
            None
        };
        (scene, desired)
    };
    let parent = parent.map(|(tr, _, _)| tr);
    let (new_root, map) = loader::instantiate(e, vm, root, parent, scene)?;
    let id = *map
        .get(&original)
        .ok_or_else(|| host("Instantiate: missing exact clone in owned hierarchy"))?;
    // Original true-parent branch applies position and rotation before
    // finalizing Awake. It does not feed a parent-scale override into TRS.
    if let Some((position, rotation)) = desired {
        write_pose(e, new_root, position, rotation)?;
    }
    let gos = e.world()?.hierarchy(new_root);
    let scripts = lifecycle::scripts_of(e, &gos)?;
    lifecycle::activate(e, vm, &scripts)?;
    if let Some(p) = parent {
        hierarchy::children_changed(e, vm, p)?;
    }
    let mut w = e.world()?;
    let handle = if w.obj(id).is_ok() {
        w.marshal_handle(vm, id)?
    } else {
        0
    };
    Ok(Some(Value::NativeInt(handle)))
}
fn write_pose(e: &Engine, new_root: i32, position: Vec3, rotation: Quat) -> R<()> {
    let mut w = e.world()?;
    let tr = w.transform_of(new_root)?;
    w.set_local_position(tr, position)?;
    w.set_local_rotation(tr, rotation)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(entry) = installed(vm, e) else {
        return false;
    };
    let parent_supported = if e.unity_version == "6000.7.0f1" {
        modern_destruction607::install_query(vm, e)
    } else {
        true
    };
    if vm.has_any_binding(OBJECT, ROOT_WIRE, 1, true)
        || (parent_supported && vm.has_any_binding(OBJECT, PARENT_WIRE, 3, true))
        || !install_owned_handle_marshaller(vm, e)
    {
        return false;
    }
    let entry = std::sync::Arc::new(entry);
    for (name, args, parent) in [
        (ROOT_WIRE, &["System.IntPtr"][..], false),
        (
            PARENT_WIRE,
            &["System.IntPtr", "System.IntPtr", "System.Boolean"][..],
            true,
        ),
    ] {
        if parent && !parent_supported {
            continue;
        }
        let (e, entry) = (e.clone(), entry.clone());
        vm.bind(MethodKey::new(OBJECT, name, args, true), move |vm, args| {
            copy(&entry, &e, vm, args, parent)
        });
    }
    true
}

#[cfg(test)]
#[path = "modern_clone_tests.rs"]
mod tests;
