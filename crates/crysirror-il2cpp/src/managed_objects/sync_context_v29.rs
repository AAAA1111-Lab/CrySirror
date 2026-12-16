// SPDX-License-Identifier: MPL-2.0
//! Private domain representation of the verified UnitySynchronizationContext
//! constructor. Does not yet publish it as current or execute queued work.
use super::*;
use crate::clr::value::{FieldHandle, StructValue};

pub(crate) struct SyncContextCtor {
    store: Arc<Mutex<Store>>,
    context: Arc<Shape>,
    list: Arc<Shape>,
    work: TypeHandle,
    work_fields: [FieldHandle; 3],
}

impl ManagedObjects {
    pub(crate) fn original_v29_sync_context_ctor(
        &self,
        vm: &ImageRuntime,
        types: &RegisteredTypes,
        assembly: usize,
    ) -> Result<SyncContextCtor> {
        let m = &types.metadata;
        let core = "UnityEngine.CoreModule.dll";
        let (context, ctx_ref) =
            m.by_value_type_index(core, "UnityEngine", "UnitySynchronizationContext")?;
        let (work_def, index) = m.named_nested_type_v29(core, ctx_ref, "WorkRequest")?;
        let list = m.named_type("mscorlib", "System.Collections.Generic", "List`1")?;
        let object = m.named_type("mscorlib", "System", "Object")?;
        let list_identity = UsageIdentity::GenericClass {
            type_def: list,
            arguments: vec![index],
        };
        let ctx = types.class_layout(context)?;
        ensure!(ctx.instance_size == 48 && ctx.fields.len() == 4 && ctx.cctor.is_none());
        for (i, f) in ctx.fields.iter().enumerate() {
            let (name, offset, tag) = [
                ("m_AsyncWorkQueue", 24, 0x15),
                ("m_CurrentFrameWork", 32, 0x15),
                ("m_MainThreadID", 40, 0x08),
                ("m_TrackedCount", 44, 0x08),
            ][i];
            ensure!(
                f.name == name
                    && f.type_tag == tag
                    && f.type_modifiers == 0
                    && f.storage == FieldStorage::Instance { offset }
                    && f.width == Some(if i < 2 { 8 } else { 4 })
            );
            if i < 2 {
                ensure!(types.class_identity(f.type_index)? == list_identity);
            }
        }

        // Read the open List declaration's exact logical fields, not a ref-only
        // List<T> template. WorkRequest is a 24-byte value with three GC lanes.
        // Open generic registration offsets are not the inflated layout.
        // The original v29 constructor writes List._items at +0x10; Unity's
        // authored ExecuteTasks reads/writes _size at +0x18 and increments
        // _version at +0x1c. Verify those exact instruction lanes.
        let pe = &types.pe;
        let code = crate::burst_delegate::executable;
        ensure!(
            code(pe, 0x31c34fd, 4)? == [0x48, 0x89, 0x43, 0x10]
                && code(pe, 0x31c360c, 4)? == [0x48, 0x89, 0x43, 0x10]
                && code(pe, 0x31c3e70, 10)?
                    == [0xff, 0x41, 0x1c, 0x44, 0x8b, 0x41, 0x18, 0x89, 0x71, 0x18],
            "changed native WorkRequest List ABI"
        );
        let (_, _, _, field_range) = m.layout_owner(list)?;
        let mut fields = Vec::new();
        for row in field_range {
            let (name, ty, token) = m.layout_field(row)?;
            let (_, flags) = crate::types::type_row(&types.pe, types.table, ty)?;
            if flags & 0x0010 != 0 {
                continue;
            }
            let (offset, width, reference) = match name {
                "_items" if (flags >> 16) & 0xff == 0x1d => (16, 8, Some(0)),
                "_size" if (flags >> 16) & 0xff == 8 => (24, 4, None),
                "_version" if (flags >> 16) & 0xff == 8 => (28, 4, None),
                "_syncRoot" if (flags >> 16) & 0xff == 0x1c => (32, 8, Some(1)),
                other => bail!(
                    "unknown original v29 List<WorkRequest> declaration {other:?} flags {flags:#x}"
                ),
            };
            fields.push(Slot {
                owner: list,
                token,
                offset,
                width,
                reference,
            });
        }
        ensure!(
            fields.len() == 3 || fields.len() == 4,
            "wrong List<WorkRequest> layout"
        );
        let payload = fields
            .iter()
            .map(|f| ((f.offset + f.width) - HEADER) as usize)
            .max()
            .context("missing List<WorkRequest> fields")?
            .next_multiple_of(8);
        let references = fields.iter().filter(|f| f.reference.is_some()).count();
        let list = Arc::new(Shape {
            owner: list,
            assignable: [list_identity, UsageIdentity::Class { type_def: object }]
                .into_iter()
                .collect(),
            payload,
            charge: payload
                + HEADER as usize
                + references * std::mem::size_of::<Value>()
                + std::mem::size_of::<Instance>(),
            references,
            fields,
        });
        let ctx = Arc::new(Shape::read(types, context)?);
        let work = TypeHandle::new(assembly, index);
        let layout = types.class_layout(work_def)?;
        ensure!(layout.fields.len() == 3 && layout.instance_size == 40);
        let work_fields = std::array::from_fn(|i| {
            FieldHandle::new(assembly, layout.fields[i].token, work.clone())
        });
        self.bind_domain(vm.shared_runtime().lock()?.heap.id(), types)?;
        Ok(SyncContextCtor {
            store: self.store.clone(),
            context: ctx,
            list,
            work,
            work_fields,
        })
    }
}

impl SyncContextCtor {
    fn list(&self, rt: &mut Runtime) -> clr::Result<i32> {
        let mut empty = StructValue::new(self.work.clone());
        for field in &self.work_fields {
            empty.fields.insert(field.clone(), Value::Null);
        }
        let capacity = 20;
        let array = rt.heap.allocate(ObjectData::Array {
            element_type: self.work.clone(),
            lengths: vec![capacity],
            lower_bounds: vec![0],
            elements: vec![Value::Struct(Box::new(empty)); capacity].into(),
        })?;
        let keep = rt.root(array)?;
        let id = allocate(rt, &self.store, &self.list, None)?;
        let st = lock(&self.store)?;
        let list = st
            .instances
            .get(&id)
            .ok_or_else(|| clr::Error::Host("unpublished WorkRequest list".into()))?;
        let ObjectData::Array { elements, .. } = rt.heap.get_mut(list.root.object())? else {
            return Err(clr::Error::Host("invalid WorkRequest storage".into()));
        };
        elements.set(0, Value::Object(keep.object()))?;
        Ok(id)
    }

    pub(crate) fn construct(&self, rt: &mut Runtime) -> clr::Result<i32> {
        let thread = i32::try_from(rt.managed_thread_id()).map_err(limit)?;
        let current = self.list(rt)?;
        let staged = self.list(rt)?;
        let id = allocate(rt, &self.store, &self.context, None)?;
        let mut st = lock(&self.store)?;
        let staged = st
            .instances
            .get(&staged)
            .ok_or_else(|| clr::Error::Host("missing staged WorkRequest list".into()))?
            .root
            .object();
        let current = st
            .instances
            .get(&current)
            .ok_or_else(|| clr::Error::Host("missing current WorkRequest list".into()))?
            .root
            .object();
        let context = st
            .instances
            .get_mut(&id)
            .ok_or_else(|| clr::Error::Host("unpublished UnitySynchronizationContext".into()))?;
        let ObjectData::Array { elements, .. } = rt.heap.get_mut(context.root.object())? else {
            return Err(clr::Error::Host(
                "invalid Unity synchronization context storage".into(),
            ));
        };
        for (offset, r) in [(24, staged), (32, current)] {
            let slot = context
                .shape
                .fields
                .iter()
                .find(|f| f.offset == offset)
                .and_then(|f| f.reference)
                .ok_or_else(|| clr::Error::Host("missing traced synchronization queue".into()))?;
            elements.set(slot, Value::Object(r))?;
        }
        context.bytes[24..28].copy_from_slice(&thread.to_le_bytes());
        Ok(id)
    }
}

#[cfg(test)]
impl SyncContextCtor {
    pub(crate) fn verify(&self, rt: &mut Runtime, id: i32) -> Result<()> {
        let st = lock(&self.store)?;
        let ctx = st
            .instances
            .get(&id)
            .context("missing constructed context")?;
        let expected = i32::try_from(rt.managed_thread_id())?;
        assert_eq!(i32::from_le_bytes(ctx.bytes[24..28].try_into()?), expected);
        assert_eq!(&ctx.bytes[28..32], &[0; 4]);
        let ObjectData::Array { elements, .. } = rt.heap.get(ctx.root.object())? else {
            bail!("missing context backing")
        };
        let mut work_arrays = Vec::new();
        for offset in [24, 32] {
            let slot = ctx
                .shape
                .fields
                .iter()
                .find(|f| f.offset == offset)
                .and_then(|f| f.reference)
                .context("missing queue")?;
            let Some(Value::Object(list)) = elements.get(slot) else {
                bail!("missing exact WorkRequest list")
            };
            let li = st
                .instances
                .get(st.tickets.get(&list).context("unregistered list")?)
                .context("missing list")?;
            assert!(li.bytes.iter().all(|&b| b == 0));
            let ObjectData::Array { elements, .. } = rt.heap.get(li.root.object())? else {
                bail!("missing list backing")
            };
            let Some(Value::Object(work)) = elements.get(0) else {
                bail!("missing exact WorkRequest buffer")
            };
            work_arrays.push(work);
        }
        assert_ne!(work_arrays[0], work_arrays[1]);
        drop(st);
        rt.collect_garbage()?;
        for work in work_arrays {
            let ObjectData::Array {
                element_type,
                lengths,
                elements,
                ..
            } = rt.heap.get(work)?
            else {
                bail!("missing WorkRequest value buffer")
            };
            assert_eq!(element_type, &self.work);
            assert_eq!(lengths, [20].as_slice());
            for row in elements.iter() {
                let Value::Struct(row) = row else {
                    bail!("non-struct WorkRequest")
                };
                assert!(
                    self.work_fields
                        .iter()
                        .all(|f| row.fields.get(f) == Some(&Value::Null))
                );
            }
        }
        Ok(())
    }
}
