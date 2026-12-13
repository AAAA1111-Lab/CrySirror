// SPDX-License-Identifier: MPL-2.0
//! Ordered CPU command-stream fences. Only unsubmitted markers require
//! storage. Completed serials are never reused in a player session.
use super::*;
use crate::native::math::{boolean, put};
const FENCE: &str = "UnityEngine.Rendering.GPUFence";
const G: &str = "UnityEngine.Graphics";
#[derive(Default)]
pub(super) struct Fences {
    serial: i32,
    pending: HashMap<isize, isize>,
}
impl Fences {
    fn create(&mut self, owner: Option<isize>) -> R<isize> {
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or_else(|| host("GPU fence serial exhausted"))?;
        let key = self.serial as isize;
        if let Some(id) = owner {
            self.pending.insert(key, id);
        }
        Ok(key)
    }
    fn version(&self, key: isize) -> R<i32> {
        if key <= 0 || key > self.serial as isize {
            return Err(host("unknown GPU fence"));
        }
        Ok(key as i32)
    }
    fn passed(&self, key: isize) -> R<bool> {
        self.version(key)?;
        Ok(!self.pending.contains_key(&key))
    }
    pub(super) fn signal(&mut self, key: isize) -> R<()> {
        self.version(key)?;
        self.pending.remove(&key);
        Ok(())
    }
    pub(super) fn clear(&mut self, id: isize) {
        self.pending.retain(|_, owner| *owner != id)
    }
    pub(super) fn wait(&self, key: isize) -> R<()> {
        if self.passed(key)? {
            Ok(())
        } else {
            Err(host(
                "GPU fence producer has not been submitted on the synchronous queue",
            ))
        }
    }
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, FENCE, &["GetVersionNumber"], 1, true, |e, _, a| {
        Ok(Some(Value::I32(
            e.buffers()?.fences.version(a[0].as_native_int()?)?,
        )))
    });
    on(
        vm,
        e,
        FENCE,
        &["HasFencePassed_Internal"],
        1,
        true,
        |e, _, a| Ok(boolean(e.buffers()?.fences.passed(a[0].as_native_int()?)?)),
    );
    for n in [1, 2] {
        on(vm, e, G, &["CreateGPUFenceImpl"], n, true, |e, _, _| {
            Ok(Some(Value::NativeInt(e.buffers()?.fences.create(None)?)))
        });
    }
    on(
        vm,
        e,
        G,
        &["INTERNAL_CALL_Internal_CreateGPUFence"],
        2,
        true,
        |e, vm, a| {
            let key = e.buffers()?.fences.create(None)?;
            put(vm, &a[1], Value::NativeInt(key))?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        G,
        &["WaitOnGPUFenceImpl", "WaitOnGPUFence_Internal"],
        2,
        true,
        |e, _, a| {
            e.buffers()?.fences.wait(a[0].as_native_int()?)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        CB,
        &["INTERNAL_CALL_CreateGPUFence_Internal"],
        3,
        true,
        |e, vm, a| {
            let id = ptr(vm, &a[0])?;
            if !e.buffers()?.lists.contains_key(&id) {
                return Err(host("released command buffer"));
            }
            let key = e.buffers()?.fences.create(Some(id))?;
            let value = Value::NativeInt(key);
            if let Err(err) = put(vm, &a[2], value.clone()) {
                e.buffers()?.fences.signal(key)?;
                return Err(err);
            }
            record(e, vm, &a[0], "SignalGPUFence", &[value])?;
            Ok(None)
        },
    );
}
#[test]
fn synchronous_queue_preserves_marker_order() -> anyhow::Result<()> {
    let mut f = Fences::default();
    let one = f.create(Some(1))?;
    let two = f.create(Some(2))?;
    assert!(f.wait(two).is_err());
    f.signal(one)?;
    assert!(f.passed(one)?);
    assert!(!f.passed(two)?);
    f.clear(2);
    f.wait(two)?;
    let global = f.create(None)?;
    assert!(f.passed(global)?);
    assert!(f.version(global + 1).is_err());
    assert!(f.pending.is_empty());
    Ok(())
}
