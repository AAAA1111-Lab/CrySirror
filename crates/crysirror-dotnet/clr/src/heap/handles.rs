//! Explicitly freed GCHandle registrations. Their lifetime is independent of
//! any managed copy of the small GCHandle value, as on the CLR.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

fn next_handle_id() -> Result<usize> {
    // Same relaxed, non-reusing allocation as fetch_update, using the older
    // stable CAS API instead of the newly renamed Rust 1.100 API.
    let mut candidate = NEXT_HANDLE.load(Ordering::Relaxed);
    loop {
        if candidate >= isize::MAX as usize {
            return Err(Error::ResourceLimit(
                "GCHandle identity space exhausted".into(),
            ));
        }
        match NEXT_HANDLE.compare_exchange_weak(
            candidate,
            candidate + 1,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(id) => return Ok(id),
            Err(current) => candidate = current,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GcHandleKind {
    Weak,
    WeakTrackResurrection,
    Normal,
    Pinned,
}

#[derive(Debug)]
enum StrongRegistration {
    Root { _root: RootedObject },
    Pin { _pin: PinnedObject },
}

#[derive(Debug)]
pub(super) struct NativeHandle {
    pub kind: GcHandleKind,
    pub target: Option<ObjectRef>,
    _strong: Option<StrongRegistration>,
}

fn invalid_handle() -> Error {
    Error::Managed {
        type_name: "System.InvalidOperationException".into(),
        message: "handle is uninitialized, freed, or belongs to another runtime".into(),
        stack_trace: vec![],
    }
}

impl Heap {
    fn handle_registration(
        &self,
        kind: GcHandleKind,
        target: Option<ObjectRef>,
    ) -> Result<Option<StrongRegistration>> {
        let Some(target) = target else {
            return Ok(None);
        };
        self.index(target)?;
        Ok(match kind {
            GcHandleKind::Normal => Some(StrongRegistration::Root {
                _root: self.root(target)?,
            }),
            GcHandleKind::Pinned => Some(StrongRegistration::Pin {
                _pin: self.pin(target)?,
            }),
            _ => None,
        })
    }

    pub(crate) fn allocate_gc_handle(
        &mut self,
        kind: GcHandleKind,
        target: Option<ObjectRef>,
        layout: Option<NativeObjectLayout>,
    ) -> Result<isize> {
        self.gc_handles
            .try_reserve(1)
            .map_err(|e| Error::ResourceLimit(e.to_string()))?;
        let strong = self.handle_registration(kind, target)?;
        let id = next_handle_id()?;
        if kind == GcHandleKind::Pinned {
            if let Some(target) = target {
                self.attach_native_pin(
                    target,
                    layout.ok_or_else(|| Error::InvalidProgram("missing pinned layout".into()))?,
                )?;
            }
        }
        self.gc_handles.insert(
            id as isize,
            NativeHandle {
                kind,
                target,
                _strong: strong,
            },
        );
        Ok(id as isize)
    }

    pub(crate) fn gc_handle_kind(&self, id: isize) -> Result<GcHandleKind> {
        Ok(self.gc_handles.get(&id).ok_or_else(invalid_handle)?.kind)
    }

    pub(crate) fn gc_handle_target(&self, id: isize) -> Result<Option<ObjectRef>> {
        Ok(self.gc_handles.get(&id).ok_or_else(invalid_handle)?.target)
    }

    pub(crate) fn set_gc_handle_target(
        &mut self,
        id: isize,
        target: Option<ObjectRef>,
        layout: Option<NativeObjectLayout>,
    ) -> Result<()> {
        let kind = self.gc_handle_kind(id)?;
        let old = self.gc_handle_target(id)?;
        if old == target {
            return Ok(());
        }
        let strong = self.handle_registration(kind, target)?;
        if kind == GcHandleKind::Pinned {
            if let Some(target) = target {
                self.attach_native_pin(
                    target,
                    layout.ok_or_else(|| Error::InvalidProgram("missing pinned layout".into()))?,
                )?;
            }
        }
        let entry = self.gc_handles.get_mut(&id).expect("validated handle");
        entry.target = target;
        entry._strong = strong;
        if kind == GcHandleKind::Pinned {
            if let Some(old) = old {
                self.detach_native_pin(old);
            }
        }
        Ok(())
    }

    pub(crate) fn free_gc_handle(&mut self, id: isize) -> Result<()> {
        let entry = self.gc_handles.remove(&id).ok_or_else(invalid_handle)?;
        if entry.kind == GcHandleKind::Pinned {
            if let Some(target) = entry.target {
                self.detach_native_pin(target);
            }
        }
        Ok(())
    }

    pub(crate) fn gc_handle_address(&mut self, id: isize) -> Result<isize> {
        if self.gc_handle_kind(id)? != GcHandleKind::Pinned {
            return Err(Error::Managed {
                type_name: "System.InvalidOperationException".into(),
                message: "handle is not pinned".into(),
                stack_trace: vec![],
            });
        }
        let Some(target) = self.gc_handle_target(id)? else {
            return Ok(0);
        };
        let index = self.index(target)?;
        let storage = self
            .native_pins
            .get_mut(&target)
            .expect("pinned target storage");
        storage.write_from_managed(
            self.slots[index]
                .data
                .as_deref()
                .expect("live pinned target"),
        )?;
        Ok(storage.address() as isize)
    }
}
