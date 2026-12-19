// SPDX-License-Identifier: MPL-2.0
//! Deferred standalone Windows Mono quit. UnityPlayer sends the legacy object
//! message before testing the veto, then calls the managed quitting event
//! only on the accepted branch (see the dated native evidence).
use crate::native::{
    Engine, R, host, lifecycle,
    world::{Kind, PERSISTENT_SCENE},
};
use crysirror_dotnet::clr::{Runtime, Value};

#[derive(Clone, Copy)]
pub(super) enum Profile {
    Legacy,
    Events,
}

impl Profile {
    pub(super) fn for_player(version: &str, build_target: i32) -> Option<Self> {
        match (build_target, version) {
            (19, "5.5.6f1" | "2017.4.24f1") => Some(Self::Legacy),
            (19, "2018.2.21f1" | "2019.4.9f1") => Some(Self::Events),
            _ => None,
        }
    }
}

fn call_event(e: &Engine, vm: &mut Runtime, name: &str) -> R<Option<Value>> {
    let application = e.managed_type(vm, "UnityEngine.Application")?;
    let callback = vm.find_method(application.assembly, "UnityEngine.Application", name, 0)?;
    lifecycle::guarded(e, vm, name, |vm| vm.invoke(callback, &[]))
}

pub(super) fn finish(e: &Engine, vm: &mut Runtime, profile: Profile) -> R<Option<i32>> {
    let code = {
        let settings = e.settings()?;
        if !settings.quit_requested {
            return Ok(None);
        }
        settings.quit_exit_code
    };
    for id in lifecycle::all_scripts(e)? {
        let live_active = {
            let w = e.world()?;
            match w.objects.get(&id).map(|o| &o.kind) {
                Some(Kind::Script(script)) => script.go.is_some_and(|go| {
                    w.go(go).is_ok_and(|object| {
                        (object.scene == PERSISTENT_SCENE
                            || w.scene(object.scene).is_some_and(|s| s.loaded))
                            && w.active_in_hierarchy(go)
                    })
                }),
                _ => false,
            }
        };
        if live_active {
            // Disabled behaviours on active GameObjects still receive it.
            lifecycle::send(e, vm, id, "OnApplicationQuit")?;
        }
    }

    if matches!(profile, Profile::Events) {
        match call_event(e, vm, "Internal_ApplicationWantsToQuit")? {
            Some(Value::I32(0)) | None => e.settings()?.quit_requested = false,
            Some(Value::I32(_)) => {}
            Some(_) => return Err(host("Application quit veto did not return Boolean")),
        }
    }
    if !std::mem::take(&mut e.settings()?.quit_requested) {
        // A veto is not a shutdown; subsequent requests are new attempts.
        return Ok(None);
    }
    if matches!(profile, Profile::Events) {
        call_event(e, vm, "Internal_ApplicationQuit")?;
    }
    let roots = {
        let w = e.world()?;
        w.scenes
            .iter()
            .filter(|s| s.loaded)
            .flat_map(|s| s.roots.iter())
            .chain(w.persistent_roots.iter())
            .copied()
            .collect::<Vec<_>>()
    };
    for root in roots {
        lifecycle::destroy_now(e, vm, root)?;
    }
    let mut w = e.world()?;
    w.scenes.clear();
    w.active_scene = 0;
    Ok(Some(code))
}
