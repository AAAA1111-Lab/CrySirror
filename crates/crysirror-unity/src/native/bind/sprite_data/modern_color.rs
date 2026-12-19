// SPDX-License-Identifier: MPL-2.0
//! SpriteRenderer's native tint uses a full four-float copy on the exact
//! Linux Mono builds below. The CPU-packet path reads this same field.
use crate::managed::Value as Field;
use crate::native::{
    Engine, Shared,
    bind::props::{self, mono6},
    host, render,
};
use crysirror_dotnet::clr::{Runtime, metadata::TypeSig, runtime::MethodKey};

const CLASS: i32 = 212;
const OWNER: &str = "UnityEngine.SpriteRenderer";
const COLOR: &str = "UnityEngine.Color";
const FIELD: &str = "m_Color";
const GET: &str = "get_color_Injected";
const SET: &str = "set_color_Injected";

fn first(e: &Engine) -> Option<u32> {
    match e.unity_version.as_str() {
        "2023.2.22f1" => Some(0x0600_2447),
        "6000.0.85f2" => Some(0x0600_04af),
        "6000.7.0f1" => Some(0x0600_042b),
        _ => None,
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(token) = first(e) else { return };
    let Some(asm) = vm.assemblies().find_map(|(i, a)| {
        (a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id))
            .then_some(i)
    }) else {
        return;
    };
    let (Ok(owner), Ok(color)) = (vm.find_type(asm, OWNER), vm.find_type(asm, COLOR)) else {
        return;
    };
    let signature = [
        TypeSig::I,
        TypeSig::ByRef(Box::new(TypeSig::ValueType(color.token))),
    ];
    let names = [GET, SET];
    if !names.iter().enumerate().all(|(i, &name)| {
        !vm.has_any_binding(OWNER, name, 2, true)
            && vm
                .find_method(asm, OWNER, name, 2)
                .and_then(|h| vm.assembly(asm)?.method(h.token))
                .is_ok_and(|d| {
                    d.owner == owner.token
                        && d.token == token + i as u32
                        && mono6::matches_call(d, &signature, &TypeSig::Void)
                })
    }) {
        return;
    }
    for (i, name) in names.into_iter().enumerate() {
        let (e, owner, color) = (e.clone(), owner.clone(), color.clone());
        vm.bind(
            MethodKey::new(OWNER, name, &["System.IntPtr", "UnityEngine.Color&"], true),
            move |vm, args| {
                let [raw_owner, value] = args else {
                    return Err(host("unexpected SpriteRenderer tint ABI"));
                };
                let target = mono6::component_receiver(&e, vm, &owner, CLASS, raw_owner)?;
                if !mono6::valid_reference(vm, value, Some(&color))? {
                    return Err(host(
                        "SpriteRenderer tint requires an owned Color reference",
                    ));
                }
                let id = e.world()?.id(&target)?;
                if i == 0 {
                    let rgba = props::with_fields(&e, id, |f, _| {
                        render::rgba_color(f, FIELD, [1.; 4]).to_array()
                    })?;
                    e.layouts.put_color(vm, value, rgba)?;
                } else {
                    let rgba = e.layouts.color(vm, value)?;
                    props::update_fields(&e, id, |f| {
                        props::set_field(f, FIELD, Field::Floats(rgba.to_vec()))
                    })?;
                }
                Ok(None)
            },
        );
    }
}
