// SPDX-License-Identifier: MPL-2.0
//! Sprite owns a list of local-space paths independent of its render mesh.
//! The managed wrapper validates *all* input arrays before changing the
//! path count, then calls the static setter once for each path.
use super::*;
use managed::Value as Field;

const SP: &str = "UnityEngine.Sprite";
const SHAPES: &str = "m_PhysicsShape";

fn paths(fields: &Fields) -> R<&[Field]> {
    match fields.get(SHAPES) {
        None => Ok(&[]),
        Some(Field::Array(v)) => Ok(v),
        _ => Err(host("invalid sprite physics shape array")),
    }
}

fn path(fields: &Fields, index: usize) -> R<&[Field]> {
    match paths(fields)?.get(index) {
        Some(Field::Array(v)) => Ok(v),
        _ => Err(host("invalid sprite physics shape index or path")),
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, SP, &["GetPhysicsShapeCount"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let count = props::with_fields(e, id, |f, _| paths(f).map(<[_]>::len))??;
        Ok(Some(Value::I32(count as i32)))
    });
    on(
        vm,
        e,
        SP,
        &["Internal_GetPhysicsShapePointCount"],
        1,
        false,
        |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let i = a[1].as_i32()? as usize;
            let n = props::with_fields(e, id, |f, _| path(f, i).map(<[_]>::len))??;
            Ok(Some(Value::I32(n as i32)))
        },
    );
    on(vm, e, SP, &["GetPhysicsShapeImpl"], 3, true, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let i = a[1].as_i32()? as usize;
        let points = props::with_fields(e, id, |f, _| {
            path(f, i)?
                .iter()
                .map(|value| {
                    let p = props::floats(Some(value), 2)
                        .filter(|p| p.len() == 2)
                        .ok_or_else(|| host("invalid sprite physics vertex"))?;
                    Ok(Vec2::new(p[0], p[1]))
                })
                .collect::<R<Vec<_>>>()
        })??;
        let values = points
            .into_iter()
            .map(|p| e.layouts.new_vec2(vm, p))
            .collect::<R<_>>()?;
        vm.list_assign(a[2].as_object()?, values)?;
        Ok(None)
    });
    on(
        vm,
        e,
        SP,
        &["OverridePhysicsShapeCount"],
        2,
        true,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let count =
                usize::try_from(a[1].as_i32()?).map_err(|_| host("negative sprite path count"))?;
            if vm
                .resource_limits()
                .max_native_allocation_bytes
                .is_some_and(|limit| count > limit / std::mem::size_of::<Field>())
            {
                return Err(host("sprite paths exceed the native allocation limit"));
            }
            let mut next = Vec::new();
            next.try_reserve_exact(count)
                .map_err(|_| host("sprite path allocation failed"))?;
            next.resize_with(count, || Field::Array(Vec::new()));
            props::update_fields(e, id, |fields| {
                fields.0.retain(|(name, _)| name != SHAPES);
                fields.0.push((SHAPES.into(), Field::Array(next)));
            })?;
            Ok(None)
        },
    );
    on(vm, e, SP, &["OverridePhysicsShape"], 3, true, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let index = a[2].as_i32()? as usize;
        let vertices = vm.array_values(&a[1])?;
        if vertices.len() < 3 {
            return Err(host("sprite path needs three vertices"));
        }
        let points = vertices
            .iter()
            .map(|v| Ok(Field::Floats(e.layouts.vec2(vm, v)?.to_array().to_vec())))
            .collect::<R<Vec<_>>>()?;
        let mut replaced = false;
        props::update_fields(e, id, |fields| {
            if let Some((_, Field::Array(paths))) =
                fields.0.iter_mut().find(|(name, _)| name == SHAPES)
                && let Some(slot) = paths.get_mut(index)
            {
                *slot = Field::Array(points);
                replaced = true;
            }
        })?;
        if !replaced {
            return Err(host("invalid sprite physics shape index"));
        }
        Ok(None)
    });
}
