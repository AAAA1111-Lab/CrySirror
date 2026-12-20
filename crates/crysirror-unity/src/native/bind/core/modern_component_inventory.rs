// SPDX-License-Identifier: MPL-2.0
//! A live GameObject's owned ordered component array, not a second registry.
use super::*;

#[derive(Clone, Copy)]
enum Access {
    Count,
    At,
    FindIndex,
    OwnIndex,
}

pub(super) fn install(
    vm: &mut Runtime,
    e: &Shared,
    asm: crysirror_dotnet::clr::value::AssemblyId,
    go_ty: &TypeHandle,
    component_ty: &TypeHandle,
) {
    // Where present on the exact core MVID, all these native methods
    // use a cached receiver and the modern object-returning GCHandle ABI.
    for (owner, name, access) in [
        (GAME_OBJECT, "GetComponentCount_Injected", Access::Count),
        (GAME_OBJECT, "QueryComponentAtIndex_Injected", Access::At),
        (GAME_OBJECT, "GetComponentIndex_Injected", Access::FindIndex),
        (COMPONENT, "GetComponentIndex_Injected", Access::OwnIndex),
    ] {
        let (params, names, ret): (&[TypeSig], &[&str], TypeSig) = match access {
            Access::At => (
                &[TypeSig::I, TypeSig::I4],
                &["System.IntPtr", "System.Int32"],
                TypeSig::I,
            ),
            Access::FindIndex => (
                &[TypeSig::I, TypeSig::I],
                &["System.IntPtr", "System.IntPtr"],
                TypeSig::I4,
            ),
            Access::Count | Access::OwnIndex => (&[TypeSig::I], &["System.IntPtr"], TypeSig::I4),
        };
        let Ok(method) = vm.find_method(asm, owner, name, names.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(method.token)) else {
            continue;
        };
        if !matches_call(def, params, &ret) || vm.has_any_binding(owner, name, names.len(), true) {
            continue;
        }
        let (e, go_ty, component_ty) = (e.clone(), go_ty.clone(), component_ty.clone());
        vm.bind(MethodKey::new(owner, name, names, true), move |vm, args| {
            let raw = args
                .first()
                .ok_or_else(|| host("missing component-inventory receiver"))?;
            let (go, own) = if matches!(access, Access::OwnIndex) {
                let (id, go) = live_component(&e, vm, &component_ty, raw)?;
                (go, Some(id))
            } else {
                (game_object(&e, vm, &go_ty, raw)?, None)
            };
            match (access, args) {
                (Access::Count, [_]) => {
                    let n = e.world()?.go(go)?.components.len();
                    Ok(Some(Value::I32(
                        i32::try_from(n).map_err(|_| host("too many components"))?,
                    )))
                }
                (Access::At, [_, Value::I32(index)]) => {
                    // Original public CIL checks the range before reaching
                    // this private operation. Keep independently checked access here.
                    let id = {
                        let w = e.world()?;
                        let i = usize::try_from(*index)
                            .map_err(|_| host("negative component index"))?;
                        *w.go(go)?
                            .components
                            .get(i)
                            .ok_or_else(|| host("component index out of range"))?
                    };
                    result(&e, vm, false, Some(id))
                }
                (Access::FindIndex, [_, Value::NativeInt(0)]) => Ok(Some(Value::I32(-1))),
                (Access::FindIndex, [_, raw]) => {
                    let (id, actual_go) = live_component(&e, vm, &component_ty, raw)?;
                    index_of(&e, go, (go == actual_go).then_some(id))
                }
                (Access::OwnIndex, [_]) => index_of(&e, go, own),
                _ => Err(host("unexpected component-inventory call shape")),
            }
        });
    }
}

fn index_of(e: &Engine, owner: i32, needle: Option<i32>) -> R<Option<Value>> {
    let w = e.world()?;
    let list = &w.go(owner)?.components;
    let found = needle.and_then(|id| list.iter().position(|x| *x == id));
    let index = found
        .map(i32::try_from)
        .transpose()
        .map_err(|_| host("component index overflow"))?
        .unwrap_or(-1);
    Ok(Some(Value::I32(index)))
}
