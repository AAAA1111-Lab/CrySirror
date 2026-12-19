// SPDX-License-Identifier: MPL-2.0
//! Unity 5.5.6f1 Windows x64 standalone binds this editor-only API.
//! The original setter returns directly; the getter allocates a fresh,
//! typed empty array independently of the component's authoring fields.
use super::{on, Engine, Runtime, Shared, Value};
use crysirror_dotnet::clr::metadata::TypeSig;

const OWNER: &str = "UnityEngine.LightProbeGroup";
const MVID: [u8; 16] = [
    0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23,
    0xd8, 0x09,
];

fn verified(vm: &Runtime, e: &Engine) -> bool {
    if e.unity_version != "5.5.6f1" || e.build_target != Some(19) {
        return false;
    }
    let Some((id, module)) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine" && a.module_version_id == MVID)
    else {
        return false;
    };
    let (Ok(probe), Ok(vector)) = (
        vm.find_type(id, OWNER),
        vm.find_type(id, "UnityEngine.Vector3"),
    ) else {
        return false;
    };
    let array = TypeSig::SzArray(Box::new(TypeSig::ValueType(vector.token)));
    [
        (0x0600_0820, "get_probePositions", &[][..], &array),
        (0x0600_0821, "set_probePositions", std::slice::from_ref(&array), &TypeSig::Void),
    ]
    .into_iter()
    .all(|(token, name, params, result)| {
        module.method(token).is_ok_and(|m| {
            let s = &m.signature;
            m.owner == probe.token
                && m.name == name
                && m.body.is_none()
                && m.flags & (0x10 | 0x400 | 0x2000) == 0
                && m.impl_flags == 0x1000
                && s.has_this
                && !s.explicit_this
                && s.generic_arity == 0
                && s.calling_convention == 0
                && s.sentinel.is_none()
                && s.params == params
                && &s.return_type == result
        })
    })
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    if !verified(vm, e) {
        return false;
    }
    on(vm, e, OWNER, &["get_probePositions"], 0, false, |e, vm, _| {
        let vector = e.managed_type(vm, "UnityEngine.Vector3")?;
        Ok(Some(Value::Object(vm.new_array(vector, Vec::new())?)))
    });
    on(vm, e, OWNER, &["set_probePositions"], 1, false, |_, _, _| Ok(None));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use crate::managed::Value as Field;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "exact Win64 Unity 5.5.6f1 standalone probe group oracle; UNITY_555_PROBE_GROUP_ORACLE"]
    fn unity_555_probe_group_player_editor_only_matches_stock() -> anyhow::Result<()> {
        let fixture = PathBuf::from(
            std::env::var_os("UNITY_555_PROBE_GROUP_ORACLE").context("stock Win64 fixture")?,
        );
        let modules = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
        let stock = fs::read_to_string(fixture.join("stock-markers.txt"))?;
        let mut vm = Runtime::with_game_config(Default::default());
        let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
        assert!(!verified(&vm, &e));
        vm.load_assembly(&fs::read(modules.join("mscorlib.dll"))?)?;
        vm.load_assembly(&fs::read(modules.join("UnityEngine.dll"))?)?;
        let probe = vm.load_assembly(&fs::read(modules.join("Assembly-CSharp.dll"))?)?;
        for (version, target) in [("5.5.6f1", Some(5)), ("5.6.2f1", Some(19))] {
            let wrong = crate::native::session::empty_engine_for_target(version, [80, 45], target);
            assert!(!verified(&vm, &wrong));
        }
        assert!(verified(&vm, &e));
        let scene = e.world()?.new_scene("Light probe group", "OriginalGate.unity", 0);
        e.world()?.active_scene = scene;
        crate::native::bind::install(&mut vm, &e);
        assert!(vm.has_any_binding(OWNER, "set_probePositions", 1, false));
        vm.invoke_static(probe, "LifecycleSmoke", "Setup", &[])?;
        let group = vm.invoke_static(probe, "LifecycleSmoke", "Group", &[])?.context("group")?;
        let id = e.world()?.id(&group)?;
        // Host-authored metadata canary: Player methods neither expose nor
        // alter it. Native GET disassembly never inspects its receiver.
        let source = Field::Array(vec![Field::Floats(vec![20.0, 30.0, 40.0])]);
        crate::native::bind::props::update_fields(&e, id, |f| {
            crate::native::bind::props::set_field(f, "m_SourcePositions", source.clone());
        })?;
        let count = |vm: &mut Runtime, n| -> anyhow::Result<i32> {
            Ok(vm.invoke_static(probe, "LifecycleSmoke", "Count", &[Value::I32(n)])?
                .context("probe count")?.as_i32()?)
        };
        let mut rows = Vec::new();
        rows.push(format!("CRYSPROBE55:initial:{}:{}", count(&mut vm, 0)?, count(&mut vm, 1)?));
        for (i, label) in [(0, "nonempty"), (1, "empty"), (2, "null")] {
            vm.invoke_static(probe, "LifecycleSmoke", "Set", &[Value::I32(i)])?;
            let first = count(&mut vm, 0)?;
            if i == 2 {
                rows.push(format!("CRYSPROBE55:{label}:ok:{first}"));
            } else {
                rows.push(format!("CRYSPROBE55:{label}:{first}:{}", count(&mut vm, 1)?));
            }
        }
        let distinct = vm.invoke_static(probe, "LifecycleSmoke", "TwoArrays", &[])?
            .context("array copy identity")?.as_i32()? != 0;
        rows.push(format!("CRYSPROBE55:different:{}", if distinct { "True" } else { "False" }));
        assert_eq!(rows.join("\n") + "\n", stock);
        for row in rows { println!("{row}"); }
        let (fields, _) = crate::native::bind::props::component_fields(&e, id)?;
        let Some(Field::Array(points)) = crate::native::bind::props::field(&fields, "m_SourcePositions") else {
            anyhow::bail!("Player method changed editor metadata");
        };
        assert_eq!(points.len(), 1);
        assert_eq!(
            crate::native::bind::props::floats(points.first(), 3).unwrap(),
            vec![20.0, 30.0, 40.0],
        );
        Ok(())
    }
}
