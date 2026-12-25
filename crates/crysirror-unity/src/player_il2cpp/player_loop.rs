// SPDX-License-Identifier: MPL-2.0
//! `UnityEngine.LowLevel.PlayerLoop` over arrays in guest memory. The array
//! is the preorder walk of the tree; `numSubSystems` counts descendants.
use crate::native::bind::playerloop::PHASES;
use crysirror_guest_x64::{
    Machine, Out, Res,
    il2cpp::{Handle, Il2Cpp, Outcome},
};
use std::{cell::Cell, rc::Rc, sync::Arc};

const NAMESPACES: [(&str, &str); 2] = [
    ("UnityEngine.LowLevel", "UnityEngine.PlayerLoop"),
    (
        "UnityEngine.Experimental.LowLevel",
        "UnityEngine.Experimental.PlayerLoop",
    ),
];

struct Layout {
    class: u64,
    ty: u64,
    delegate: u64,
    function: u64,
    children: u64,
}

pub(super) struct PlayerLoop {
    vm: Arc<Il2Cpp>,
    layout: Layout,
    phases: &'static str,
    /// The array the game set; the default loop applies until then.
    custom: Cell<Option<Handle>>,
}

impl PlayerLoop {
    /// Binds the engine calls; `None` when the player stripped the API.
    pub(super) fn install(m: &mut Machine, vm: &Arc<Il2Cpp>) -> Res<Option<Rc<Self>>> {
        for (api, phases) in NAMESPACES {
            let Some(class) = vm.class(m, api, "PlayerLoopSystemInternal")? else {
                continue;
            };
            let layout = Layout {
                class,
                ty: vm.value_offset(m, class, "type")?,
                delegate: vm.value_offset(m, class, "updateDelegate")?,
                function: vm.value_offset(m, class, "updateFunction")?,
                children: vm.value_offset(m, class, "numSubSystems")?,
            };
            let this = Rc::new(Self {
                vm: vm.clone(),
                layout,
                phases,
                custom: Cell::new(None),
            });
            let own = this.clone();
            vm.provide(
                m,
                &format!("{api}.PlayerLoop::GetDefaultPlayerLoopInternal"),
                Arc::new(move |m| Ok(Out::Ret(own.default(m)?))),
            )?;
            let own = this.clone();
            vm.provide(
                m,
                &format!("{api}.PlayerLoop::GetCurrentPlayerLoopInternal"),
                Arc::new(move |m| {
                    Ok(Out::Ret(match own.custom.get() {
                        Some(set) => own.vm.target(m, set)?,
                        None => own.default(m)?,
                    }))
                }),
            )?;
            let own = this.clone();
            vm.provide(
                m,
                &format!("{api}.PlayerLoop::SetPlayerLoopInternal"),
                Arc::new(move |m| {
                    let array = m.arg(0)?;
                    let set = if array == 0 {
                        None
                    } else {
                        Some(own.vm.retain(m, array)?)
                    };
                    if let Some(old) = own.custom.replace(set) {
                        own.vm.release(m, old)?;
                    }
                    Ok(Out::Ret(0))
                }),
            )?;
            return Ok(Some(this));
        }
        Ok(None)
    }

    fn default(&self, m: &mut Machine) -> Res<u64> {
        // (type, has a native step, descendants)
        let mut entries = vec![(0, false, 0)];
        for phase in PHASES {
            let Some(class) = self.vm.class(m, self.phases, phase)? else {
                continue;
            };
            let systems = self.vm.nested(m, class)?;
            entries.push((self.vm.type_object(m, class)?, false, systems.len() as u32));
            for (_, system) in systems {
                entries.push((self.vm.type_object(m, system)?, true, 0));
            }
        }
        entries[0].2 = entries.len() as u32 - 1;
        let array = self
            .vm
            .new_array(m, self.layout.class, entries.len() as u64)?;
        let held = self.vm.retain(m, array)?;
        let (data, _, size) = self.vm.array(m, array)?;
        for (i, (ty, native, children)) in entries.into_iter().enumerate() {
            let at = data + size * i as u64;
            if ty != 0 {
                self.vm.set_reference(m, array, at + self.layout.ty, ty)?;
            }
            m.w64(at + self.layout.function, native.into())?;
            m.w32(at + self.layout.children, children)?;
        }
        self.vm.release(m, held)?;
        Ok(array)
    }

    /// Runs the managed systems of one frame in order, reporting exceptions.
    pub(super) fn frame(&self, m: &mut Machine, failed: &mut Vec<String>) -> Res<usize> {
        let Some(set) = self.custom.get() else {
            return Ok(0);
        };
        let array = self.vm.target(m, set)?;
        // A system may set another loop; this frame finishes the old one.
        let held = self.vm.retain(m, array)?;
        let (data, length, size) = self.vm.array(m, array)?;
        let mut ran = 0;
        for i in 0..length {
            let delegate = m.r64(data + size * i + self.layout.delegate)?;
            if delegate == 0 {
                continue;
            }
            ran += 1;
            if let Outcome::Threw { message, .. } = self.vm.invoke_delegate(m, delegate)? {
                failed.push(format!(
                    "player loop system {i}: {}",
                    message.lines().next().unwrap_or("")
                ));
            }
        }
        self.vm.release(m, held)?;
        Ok(ran)
    }
}
