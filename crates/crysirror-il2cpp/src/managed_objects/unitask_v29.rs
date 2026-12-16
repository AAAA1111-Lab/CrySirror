// SPDX-License-Identifier: MPL-2.0
//! Exact v29 native closed MinimumQueue<IPlayerLoopItem> backing for
//! UniTask's original runner constructor. No queue operation is implied.
use super::*;

impl ManagedObjects {
    pub(crate) fn original_v29_runner_wait_queue(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        element: u32,
        array: MethodHandle,
    ) -> Result<MethodHandle> {
        let (item, registered) = types.metadata.by_value_type_index(
            "UniTask",
            "Cysharp.Threading.Tasks",
            "IPlayerLoopItem",
        )?;
        let owner = types.metadata.named_type(
            "UniTask",
            "Cysharp.Threading.Tasks.Internal",
            "MinimumQueue`1",
        )?;
        let info = crate::RuntimeMetadata::describe(types, 0x419e980)?;
        let UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
        } = info
        else {
            bail!("missing original MinimumQueue constructor MethodInfo");
        };
        let ctor = types.method_definition(method_def)?;
        let object = types.metadata.named_type("mscorlib", "System", "Object")?;
        let identity = UsageIdentity::GenericClass {
            type_def: owner,
            arguments: vec![element],
        };
        ensure!(
            types.metadata.version() == 29
                && registered == element
                && crate::RuntimeMetadata::describe(types, 0x419e978)? == identity
                && types.class_definition(element)? == item
                && class_arguments == vec![element]
                && method_arguments.is_empty()
                && ctor.token == 0x06000493
                && ctor.owner == owner
                && ctor.name == ".ctor"
                && ctor.parameters.len() == 1
                && types.primitive(ctor.parameters[0])? == crate::types::Primitive::I32
                && types.primitive(ctor.return_type)? == crate::types::Primitive::Void
                && types.metadata.parent_type(owner)? == types.metadata.definition_byval(object)?
                && types.metadata.class_initializer_index(owner)?.is_none(),
            "unverified MinimumQueue<IPlayerLoopItem> identity"
        );
        // Open generic metadata lists zero placeholders, not storage offsets.
        // The original PlayerLoopRunner folded ctor fills these exact lanes.
        let pe = &types.pe;
        use crate::burst_delegate::executable as bytes;
        ensure!(
            bytes(pe, 0x2df082b, 4)? == [0x48, 0x89, 0x43, 0x10]
                && bytes(pe, 0x2df0881, 7)? == [0x48, 0x89, 0x43, 0x1c, 0x89, 0x43, 0x18],
            "changed MinimumQueue field placement"
        );
        let parameter = types.metadata.sole_generic_parameter(owner, false)?;
        let (_, _, _, entries) = types.metadata.layout_owner(owner)?;
        let mut fields = vec![];
        for (i, row) in entries.enumerate() {
            let (name, ty, token) = types.metadata.layout_field(row)?;
            let (name_expected, offset) = ["array", "head", "tail", "size"]
                .get(i)
                .zip([16, 24, 28, 32].get(i))
                .context("extra MinimumQueue field")?;
            ensure!(name == *name_expected && types.field_offset(owner, i)? == 0);
            if i == 0 {
                super::closed_reference::check_array_field(types, ty, parameter, element)?;
            } else {
                ensure!(types.primitive(ty)? == crate::types::Primitive::I32);
            }
            fields.push(Slot {
                owner,
                token,
                offset: *offset,
                width: if i == 0 { 8 } else { 4 },
                reference: (i == 0).then_some(0),
            });
        }
        ensure!(fields.len() == 4, "missing MinimumQueue fields");
        let payload = 24;
        let shape = Arc::new(Shape {
            owner,
            assignable: [identity, UsageIdentity::Class { type_def: object }]
                .into_iter()
                .collect(),
            payload,
            fields,
            references: 1,
            charge: payload
                + HEADER as usize
                + std::mem::size_of::<Value>()
                + std::mem::size_of::<Instance>(),
        });
        let storage = self.store.clone();
        let shared = vm.shared_runtime();
        let mut rt = shared.lock()?;
        self.bind_domain(rt.heap.id(), types)?;
        Ok(rt.define_scalar_callback(
            0,
            true,
            Arc::new(move |rt, _| {
                // Native caller allocates the closed queue before allocating its
                // backing array. Empty head/tail/size are the original zero lanes.
                let queue = allocate(rt, &storage, &shape, None)?;
                let array_id = rt
                    .invoke_preserving_exception(array.clone(), &[Value::I32(16)])?
                    .ok_or_else(|| clr::Error::Host("missing MinimumQueue vector".into()))?
                    .as_i32()?;
                let st = lock(&storage)?;
                let item = st
                    .vectors
                    .get(&array_id)
                    .filter(|v| v.element == Some(element))
                    .ok_or_else(|| clr::Error::Host("invalid MinimumQueue vector".into()))?;
                let queue_object = st
                    .instances
                    .get(&queue)
                    .ok_or_else(|| clr::Error::Host("invalid MinimumQueue".into()))?;
                let ObjectData::Array { elements, .. } =
                    rt.heap.get_mut(queue_object.root.object())?
                else {
                    return Err(clr::Error::Host("untraced MinimumQueue slots".into()));
                };
                elements.set(0, Value::Object(item.root.object()))?;
                Ok(Some(Value::I32(queue)))
            }),
        )?)
    }
}
