// SPDX-License-Identifier: MPL-2.0
//! Native SpriteRenderer sort-point field on three exact Linux Mono
//! versions. Center uses the renderer's world AABB; pivot uses object origin.
use crate::managed::Value as Field;
use crate::native::{
    Engine, Shared,
    bind::props::{self, mono6},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const CLASS: i32 = 212;
const OWNER: &str = "UnityEngine.SpriteRenderer";
const SORT: &str = "UnityEngine.SpriteSortPoint";
const FIELD: &str = "m_SpriteSortPoint";
const GET: &str = "get_spriteSortPoint_Injected";
const SET: &str = "set_spriteSortPoint_Injected";

fn first(e: &Engine) -> Option<u32> {
    match e.unity_version.as_str() {
        "2023.2.22f1" => Some(0x0600_244f),
        "6000.0.85f2" => Some(0x0600_04b7),
        "6000.7.0f1" => Some(0x0600_0433),
        _ => None,
    }
}

fn assembly(e: &Engine, vm: &Runtime) -> Option<usize> {
    first(e)?;
    vm.assemblies().find_map(|(i, a)| {
        (a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id))
            .then_some(i)
    })
}

pub(crate) fn supported(e: &Engine, vm: &Runtime) -> bool {
    assembly(e, vm).is_some()
}

pub(crate) fn uses_center(class: i32, fields: &crate::managed::Fields) -> bool {
    class == CLASS
        && fields.int(FIELD) != Some(1)
        && fields.int("m_DrawMode").unwrap_or(0) == 0
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let (Some(asm), Some(token)) = (assembly(e, vm), first(e)) else {
        return;
    };
    let (Ok(owner), Ok(kind)) = (vm.find_type(asm, OWNER), vm.find_type(asm, SORT)) else {
        return;
    };
    let methods = [
        (
            GET,
            vec![TypeSig::I],
            TypeSig::ValueType(kind.token),
            &["System.IntPtr"][..],
        ),
        (
            SET,
            vec![TypeSig::I, TypeSig::ValueType(kind.token)],
            TypeSig::Void,
            &["System.IntPtr", SORT][..],
        ),
    ];
    if !methods
        .iter()
        .enumerate()
        .all(|(i, (name, params, ret, _))| {
            !vm.has_any_binding(OWNER, name, params.len(), true)
                && vm
                    .find_method(asm, OWNER, name, params.len())
                    .and_then(|h| vm.assembly(asm)?.method(h.token))
                    .is_ok_and(|d| {
                        d.owner == owner.token
                            && d.token == token + i as u32
                            && mono6::matches_call(d, params, ret)
                    })
        })
    {
        return;
    }
    for (name, _, _, names) in methods {
        let (engine, ty) = (e.clone(), owner.clone());
        vm.bind(MethodKey::new(OWNER, name, names, true), move |vm, args| {
            let Some((first, tail)) = args.split_first() else {
                return Err(host("missing SpriteRenderer sort point receiver"));
            };
            let object = mono6::component_receiver(&engine, vm, &ty, CLASS, first)?;
            let id = engine.world()?.id(&object)?;
            match (name, tail) {
                (GET, []) => Ok(Some(Value::I32(props::with_fields(
                    &engine,
                    id,
                    |f, _| {
                        f.int(FIELD)
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(0)
                    },
                )?))),
                (SET, [Value::I32(value)]) => {
                    props::update_fields(&engine, id, |f| {
                        props::set_field(f, FIELD, Field::Int(i64::from(*value)))
                    })?;
                    Ok(None)
                }
                _ => Err(host("unexpected SpriteRenderer sort point ABI")),
            }
        });
    }
}
