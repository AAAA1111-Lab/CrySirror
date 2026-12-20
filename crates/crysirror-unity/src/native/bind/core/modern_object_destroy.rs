// SPDX-License-Identifier: MPL-2.0
//! The recent desktop Linux Mono deferred Object.Destroy route. The native
//! zero-delay branch disables Behaviours synchronously but retires objects
//! at the destruction phase. A positive delay does not run that branch.
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::matches_call,
    host,
    world::{self, Kind, World},
};
use crysirror_dotnet::clr::{
    Runtime, Value,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};
use std::collections::HashSet;

const OWNER: &str = "UnityEngine.Object";
const BIND: &str = "Destroy_Injected";
const BEHAVIOUR: &str = "UnityEngine.Behaviour";

#[derive(Clone, Copy)]
enum BeforeQueue {
    // The 2023.2 and early 6.0 Players enumerate the requested GO and
    // its own Transform's immediate children, in that order.
    RootThenChildren,
    // 6.7 walks the child subtrees first, then local components.
    DescendantsThenRoot,
}

pub(super) struct Profile {
    mvid: u128,
    pub(super) body: u32,
    pub(super) method: u32,
    pub(super) marshal: u32,
    pre_disable: BeforeQueue,
}

pub(super) fn profile(version: &str) -> Option<Profile> {
    let (mvid, body, method, marshal, pre_disable) = match version {
        "2023.2.22f1" => (
            0xc5c09f0e1d1bdf9f4c555dd4bccdd72c,
            0x06002067,
            0x0600209c,
            0x2b00000f,
            BeforeQueue::RootThenChildren,
        ),
        "6000.0.85f2" => (
            0x87c5c6478850618f431bae44afc2c449,
            0x0600221b,
            0x06002254,
            0x2b00000f,
            BeforeQueue::RootThenChildren,
        ),
        "6000.7.0f1" => (
            0x11e8b35fc869ae884484aa3113cf12a7,
            0x06002565,
            0x060025a5,
            0x2b000005,
            BeforeQueue::DescendantsThenRoot,
        ),
        _ => return None,
    };
    Some(Profile {
        mvid,
        body,
        method,
        marshal,
        pre_disable,
    })
}

fn check_body(def: &MethodDef, p: &Profile, owner: u32) -> bool {
    def.owner == owner
        && def.name == "Destroy"
        && def.flags & 0x17 == 0x16
        && !def.signature.has_this
        && def.signature.generic_arity == 0
        && def.signature.params == [TypeSig::Class(owner), TypeSig::R4]
        && def.signature.return_type == TypeSig::Void
        && def.body.as_ref().is_some_and(|b| {
            let code = b.code.as_slice();
            code.len() == 13
                && code[..2] == [0x02, 0x28]
                && code[2..6] == p.marshal.to_le_bytes()
                && code[6..8] == [0x03, 0x28]
                && code[8..12] == p.method.to_le_bytes()
                && code[12] == 0x2a
        })
}

pub(super) fn installed(vm: &Runtime, e: &Engine) -> Option<(usize, Profile)> {
    let p = profile(&e.unity_version)?;
    let managers = e.bundles().ok()?.resource_file?;
    if e.files().ok()?.files.get(managers)?.file.platform != 24 {
        return None;
    }
    let (asm, a) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && u128::from_le_bytes(a.module_version_id) == p.mvid
    })?;
    let obj = vm.find_type(asm, OWNER).ok()?;
    let native = a.method(p.method).ok()?;
    if obj.assembly != asm
        || native.owner != obj.token
        || native.name != BIND
        || native.flags & 7 != 1
        || !matches_call(native, &[TypeSig::I, TypeSig::R4], &TypeSig::Void)
        || !check_body(a.method(p.body).ok()?, &p, obj.token)
    {
        return None;
    }
    Some((asm, p))
}

pub(super) fn live_scene_target(
    e: &Engine,
    vm: &mut Runtime,
    input: &Value,
    value: isize,
) -> R<(i32, bool)> {
    let id = i32::try_from(value).map_err(|_| world::destroyed())?;
    let (ty, wrapper, is_go) = {
        let w = e.world()?;
        let o = w.obj(id)?;
        let wrapper = Value::Object(o.wrapper.object());
        if w.try_id(&wrapper) != Some(id) {
            return Err(world::destroyed());
        }
        let (go, is_go) = match &o.kind {
            Kind::GameObject(_) => (id, true),
            Kind::Script(s) if s.go.is_some() => (s.go.unwrap(), false),
            Kind::Component(c) => (c.go, false),
            _ => {
                return Err(host(
                    "Object.Destroy: only live scene GameObjects and attached non-Transform components are verified",
                ));
            }
        };
        let owner = w.go(go)?;
        if !w.scene(owner.scene).is_some_and(|s| s.loaded)
            || (!is_go && !owner.components.contains(&id))
        {
            return Err(host(
                "Object.Destroy: the target is not a member of a loaded scene",
            ));
        }
        (o.ty.clone(), wrapper, is_go)
    };
    if vm.runtime_type(&wrapper)? != ty
        || !e.derives(vm, &ty, OWNER)?
        || vm.get_field(wrapper.as_object()?, "m_CachedPtr")? != *input
    {
        return Err(world::destroyed());
    }
    Ok((id, is_go))
}

fn local_children(w: &World, g: i32) -> R<Vec<i32>> {
    let tr = w.tr(w.transform_of(g)?)?;
    tr.children.iter().map(|&c| Ok(w.tr(c)?.go)).collect()
}

fn before_queue(e: &Engine, id: i32, game_object: bool, order: BeforeQueue) -> R<Vec<i32>> {
    if !game_object {
        return Ok(vec![id]);
    }
    let w = e.world()?;
    let mut result = Vec::new();
    match order {
        BeforeQueue::RootThenChildren => {
            result.extend(&w.go(id)?.components);
            for child in local_children(&w, id)? {
                result.extend(&w.go(child)?.components);
            }
        }
        BeforeQueue::DescendantsThenRoot => {
            let mut work = vec![(id, false)];
            let mut seen = HashSet::new();
            while let Some((g, visit)) = work.pop() {
                if visit {
                    result.extend(&w.go(g)?.components);
                } else if seen.insert(g) {
                    work.push((g, true));
                    work.extend(local_children(&w, g)?.into_iter().rev().map(|c| (c, false)));
                }
            }
        }
    }
    Ok(result)
}

fn disable(e: &Engine, vm: &mut Runtime, id: i32) -> R<()> {
    let ty = {
        let w = e.world()?;
        let Ok(o) = w.obj(id) else { return Ok(()) };
        if !matches!(&o.kind, Kind::Script(s) if s.enabled)
            && !matches!(&o.kind, Kind::Component(c) if c.enabled)
        {
            return Ok(());
        }
        o.ty.clone()
    };
    if !e.derives(vm, &ty, BEHAVIOUR)? {
        return Ok(());
    }
    super::set_behaviour_enabled(e, vm, id, false, true)
}

fn run(e: &Engine, vm: &mut Runtime, args: &[Value], order: BeforeQueue) -> R<Option<Value>> {
    let [input @ Value::NativeInt(wire), Value::F32(delay)] = args else {
        return Err(host("Object.Destroy requires the stock IntPtr, Single ABI"));
    };
    // The normal marshaler also supplies zero for a retired wrapper.
    if *wire == 0 {
        return Ok(None);
    }
    if !delay.is_finite() {
        return Err(host(
            "Object.Destroy: a non-finite delay is outside the verified native timing",
        ));
    }
    let (id, go) = live_scene_target(e, vm, input, *wire)?;
    if *delay <= 0.0 {
        for component in before_queue(e, id, go, order)? {
            disable(e, vm, component)?;
        }
    }
    if !e.world()?.objects.contains_key(&id) {
        return Ok(None);
    }
    // The stock scheduler flags 0x43 select both fixed and render time.
    // Queue with the lesser stored clock, in double, plus the original f32
    // delay. Keep the existing Player's after-Update destruction phase.
    let clock = e.clock()?;
    let at = clock.fixed_time.min(clock.time) + f64::from(*delay);
    // Subsequent requests cannot keep the object alive beyond the earliest
    // deadline. Use one pending row per owner; no callback ever runs locked.
    let mut schedule = e.schedule()?;
    if let Some((_, due)) = schedule.destroy.iter_mut().find(|(owner, _)| *owner == id) {
        *due = due.min(at);
    } else {
        schedule
            .destroy
            .try_reserve(1)
            .map_err(|_| host("Unity deferred destruction queue"))?;
        schedule.destroy.push((id, at));
    }
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some((_, profile)) = installed(vm, e) else {
        return false;
    };
    if vm.has_any_binding(OWNER, BIND, 2, true) {
        return false;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(OWNER, BIND, &["System.IntPtr", "System.Single"], true),
        move |vm, args| run(&e, vm, args, profile.pre_disable),
    );
    true
}

#[cfg(test)]
#[path = "modern_object_destroy_tests.rs"]
mod tests;
