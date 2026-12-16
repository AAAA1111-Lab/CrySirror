// SPDX-License-Identifier: MPL-2.0
//! Registered v29 System.Action zero-argument, void dispatch. A physical
//! MethodInfo, target and invoke adapter become one typed guest operation;
//! native pointers are not host call targets.
use super::*;
use crate::{burst_delegate::executable, code, types::Primitive};

#[derive(Clone)]
pub(super) struct Binding {
    code: MethodHandle,
    instance: bool,
}

pub(crate) fn action_type(types: &RegisteredTypes, owner: u32) -> Result<bool> {
    Ok(types.metadata.version() == 29
        && types.arch == code::Architecture::Amd64
        && types.metadata.named_type("mscorlib", "System", "Action")? == owner)
}

pub(crate) fn validate_action(types: &RegisteredTypes, owner: u32) -> Result<u32> {
    ensure!(action_type(types,owner)?, "not registered v29 System.Action");
    let delegate = types.metadata.named_type("mscorlib", "System", "Delegate")?;
    let multi = types.metadata.named_type("mscorlib", "System", "MulticastDelegate")?;
    ensure!(types.class_definition(types.metadata.parent_type(owner)?)? == multi
        && types.class_definition(types.metadata.parent_type(multi)?)? == delegate,
        "unexpected v29 delegate ancestry");
    let layout = types.class_layout(delegate)?;
    for (name, off, tag) in [
        ("method_ptr",0x10,0x18), ("invoke_impl",0x18,0x18), ("m_target",0x20,0x1c),
        ("method",0x28,0x18), ("extra_arg",0x38,0x18), ("method_code",0x40,0x18),
    ] {
        ensure!(layout.fields.iter().any(|f| f.name == name
            && f.storage == (FieldStorage::Instance { offset: off })
            && f.width == Some(8) && f.type_modifiers == 0 && f.type_tag == tag),
            "unexpected registered delegate field {name}");
    }
    let index=crate::burst_delegate::only_method(&types.metadata,types,owner,"Invoke")?;
    let info=types.method_definition(index)?;
    ensure!(info.flags & 0x10 == 0 && info.parameters.is_empty()
        && types.primitive(info.return_type)? == Primitive::Void, "invalid v29 Action.Invoke signature");
    let module=code::module_table(&types.pe,types.arch,info.image)?;
    let (entry, _) = code::method_body(&types.pe,module,info.image,info.token)?;
    ensure!(executable(&types.pe,entry,15)? == [0x48,0x8b,0x51,0x28,0x48,0x8b,0xc1,0x48,0x8b,0x49,0x40,0x48,0xff,0x60,0x18],
        "unsupported v29 Action.Invoke ABI");
    Ok(delegate)
}

pub(crate) fn is_ctor(types: &RegisteredTypes, owner: u32, va: u64) -> Result<bool> {
    let i=crate::burst_delegate::only_method(&types.metadata,types,owner,".ctor")?;
    let f=types.method_definition(i)?;
    let module=code::module_table(&types.pe,types.arch,f.image)?;
    let (entry,_) = code::method_body(&types.pe,module,f.image,f.token)?;
    if va != types.pe.image_base()+u64::from(entry) { return Ok(false); }
    validate_action(types,owner)?;
    ensure!(f.parameters.len()==2 && f.flags&0x1810==0x1800
        && types.primitive(f.return_type)?==Primitive::Void,
        "invalid Action constructor metadata");
    for (index,tag) in f.parameters.iter().zip([0x1c,0x18]) {
        ensure!((crate::types::type_row(&types.pe,types.table,*index)?.1 >> 16)&0xff == tag,
            "unexpected Action constructor parameter");
    }
    let b=executable(&types.pe,entry,0x113)?;
    ensure!(b[0x21..0x25]==[0x49,0x8b,0x40,0x08]
        && b[0x2c..0x38]==[0x48,0x89,0x41,0x10,0x4c,0x89,0x41,0x28,0x4c,0x89,0x59,0x20]
        && b[0x81..0x96]==[0x41,0x0f,0xb6,0x50,0x52,0x4d,0x89,0x49,0x40,0x41,0x0f,0xb6,0x40,0x4c,0xc0,0xe8,0x04,0xa8,1,0x74,0x55]
        && b[0xeb..0xfa]==[0x4d,0x85,0xdb,0x74,0x23,0x49,0x8b,0x41,0x20,0x4d,0x8d,0x41,0x18,0x49,0x8b]
        && b[0x100..0x103]==[0x48,0x8d,0x05]
        && b[0x107..0x10e]==[0x49,0x89,0x08,0x49,0x89,0x41,0x38],
        "unsupported v29 Action constructor storage");
    let static_adapter=crate::burst_delegate::helper_target(&types.pe,entry+0xb7,&[0x48,0x8d,0x0d])?;
    ensure!(executable(&types.pe,static_adapter,10)? == [0x48,0x8b,0xc1,0x48,0x8b,0xca,0x48,0xff,0x60,0x10],
        "unsupported static Action adapter");
    Ok(true)
}

impl ManagedObjects {
    pub(crate) fn bind_v29_action(
        &self, vm: &mut ImageRuntime, types: &RegisteredTypes, owner: u32, target_owner: u32,
        static_target: bool, code: MethodHandle, method_slot: u32, entry: u64,
    ) -> Result<MethodHandle> {
        let delegate = validate_action(types,owner)?;
        let object = types.metadata.by_value_type_index("mscorlib","System","Object")?.1;
        let target = FieldTarget::read(types, if static_target { object } else { types.metadata.definition_byval(target_owner)? })?;
        let state = vm.metadata.clone();
        let store = self.store.clone();
        Ok(vm.shared_runtime().lock()?.define_scalar_callback(2,false,Arc::new(move |rt,args|{
            let id=args[0].as_i32()?;
            let receiver=args[1].as_i32()?;
            if id==0 {
                return Err(clr::Error::Managed{type_name:"System.NullReferenceException".into(),message:"null Action constructor".into(),stack_trace:Vec::new()});
            }
            if !static_target && receiver==0 {
                return Err(clr::Error::Managed{type_name:"System.ArgumentException".into(),message:"instance Action needs a non-null target".into(),stack_trace:Vec::new()});
            }
            let method=state.resolved_slot(method_slot).ok_or_else(||clr::Error::Host("unresolved Action MethodInfo".into()))?;
            let mut st=lock(&store)?;
            if st.heap_id != Some(rt.heap.id()) || st.actions.contains_key(&id) {
                return Err(clr::Error::Host("foreign heap or already bound Action".into()));
            }
            let bound=target.checked(&st,receiver)?;
            st.actions.try_reserve(1).map_err(limit)?;
            let action=st.instances.get_mut(&id).filter(|o|o.shape.owner==owner)
                .ok_or_else(||clr::Error::Host("invalid v29 Action receiver".into()))?;
            let slot=action.shape.fields.iter().find(|f|f.owner==delegate && f.offset==0x20)
                .and_then(|f|f.reference).ok_or_else(||clr::Error::Host("missing traced Action target".into()))?;
            let ObjectData::Array{elements,..}=rt.heap.get_mut(action.root.object())? else {
                return Err(clr::Error::Host("invalid v29 Action backing".into()));
            };
            elements.set(slot,bound.map_or(Value::Null,Value::Object))?;
            for (offset,bits) in [(0x10u32,entry),(0x28,method)] {
                let start=(offset-HEADER) as usize;
                action.bytes[start..start+8].copy_from_slice(&bits.to_le_bytes());
            }
            st.actions.insert(id,Binding{code:code.clone(),instance:!static_target});
            Ok(None)
        }))?)
    }

    pub(crate) fn invoke_v29_action(&self, vm: &mut ImageRuntime, types: &RegisteredTypes, owner: u32) -> Result<MethodHandle> {
        self.invoke_v29_action_with_multicast(vm, types, owner, multicast_enabled())
    }

    fn invoke_v29_action_with_multicast(&self, vm: &mut ImageRuntime, types: &RegisteredTypes,
        owner: u32, enable_multicast: bool) -> Result<MethodHandle> {
        let delegate = validate_action(types, owner)?;
        let multi = if enable_multicast { Some(multicast_layout(types, owner)?) } else { None };
        let store = self.store.clone();
        Ok(vm.shared_runtime().lock()?.define_scalar_callback(1, false, Arc::new(move |rt, args| {
            let id = args[0].as_i32()?;
            if id == 0 {
                return Err(clr::Error::Managed { type_name: "System.NullReferenceException".into(),
                    message: "null Action".into(), stack_trace: Vec::new() });
            }
            fn call(rt: &mut Runtime, st: &Mutex<Store>, owner: u32, base: u32, id: i32) -> clr::Result<()> {
                let (binding, receiver) = {
                    let domain = lock(st)?;
                    let action = domain.instances.get(&id).filter(|o| o.shape.owner == owner && domain.heap_id == Some(rt.heap.id()))
                        .ok_or_else(|| clr::Error::Host("foreign or invalid v29 Action".into()))?;
                    let binding = domain.actions.get(&id).cloned().ok_or_else(||
                        clr::Error::Unsupported("unbound v29 Action invocation shape (including multicast)".into()))?;
                    let receiver = if binding.instance {
                        let field = action.shape.fields.iter().find(|f| f.owner == base && f.offset == 0x20)
                            .and_then(|f| f.reference).ok_or_else(|| clr::Error::Host("untraced Action receiver".into()))?;
                        let ObjectData::Array { elements, .. } = rt.heap.get(action.root.object())? else {
                            return Err(clr::Error::Host("invalid Action backing".into()));
                        };
                        let Some(Value::Object(obj)) = elements.get(field) else {
                            return Err(clr::Error::Host("missing bound Action target".into()));
                        };
                        Some(Value::I32(*domain.tickets.get(&obj).ok_or_else(|| clr::Error::Host("unowned bound Action target".into()))?))
                    } else { None };
                    (binding, receiver)
                };
                if rt.invoke_preserving_exception(binding.code, receiver.as_slice())?.is_some() {
                    return Err(clr::Error::InvalidProgram("non-void v29 Action dispatch".into()));
                }
                Ok(())
            }
            if let Some((multi, element)) = multi {
                let mut sequence = Vec::new();
                {
                    let domain = lock(&store)?;
                    members(rt, &domain, owner, multi, element, id, &mut sequence)?;
                }
                // Bindings and invocation list are immutable. Never hold the
                // store while executing a leaf; it can collect or reenter.
                for id in sequence { call(rt, &store, owner, delegate, id)?; }
            } else {
                call(rt, &store, owner, delegate, id)?;
            }
            Ok(None)
        }))?)
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires installed SAMABAKE_ROOT and registered Action ABI"]
    fn original_v29_action_dispatches_static_and_closed_targets_and_keeps_traces() -> Result<()> {
        let root=std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let mut bytes=std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let image=std::fs::read(root.join("GameAssembly.dll"))?;
        let dir=crate::metadata::player_directory::read(&mut bytes,&image)?.context("v29 metadata directory")?;
        let meta=dir.metadata(&bytes)?;
        let types=RegisteredTypes::parse(&meta,&image)?;
        let options=meta.named_type("Unity.Burst.dll","Unity.Burst","BurstCompilerOptions")?;
        let action=meta.named_type("mscorlib","System","Action")?;
        let method_index=crate::burst_delegate::only_method(&meta,&types,options,".cctor")?;
        assert!(is_ctor(&types,action,types.pe.image_base()+0x48a710)?);
        assert!(!is_ctor(&types,action,types.pe.image_base()+0x48a711)?);
        let mut objects=ManagedObjects::default();
        let mut vm=ImageRuntime::new(Default::default());
        // Synthetic target methods exercise the portable invocation in the
        // original registered v29 Action class. Not a claim those fixture
        // methods are original game code.
        let fixture_slot=0x1030;
        let info=vm.metadata.publish(&types.registration_id,fixture_slot,&UsageIdentity::Method {
            method_def:method_index,class_arguments:Vec::new(),method_arguments:Vec::new()
        })?.handle;
        let guard=vm.shared_runtime().lock()?.define_scalar_callback(0,false,Arc::new(|_,_|Ok(None)))?;
        let alloc_a=objects.allocator(&mut vm,&types,action,guard.clone())?;
        let alloc_t=objects.allocator(&mut vm,&types,options,guard)?;
        let receiver=vm.invoke(alloc_t,&[])?.unwrap().as_i32()?;
        let invoke=objects.invoke_v29_action(&mut vm,&types,action)?;
        let mut observed_ids=Vec::new();
        for static_target in [true,false] {
            let id=vm.invoke(alloc_a.clone(),&[])?.unwrap().as_i32()?;
            let store=objects.store.clone();
            let observed=Arc::new(Mutex::new(Vec::new()));
            let called=observed.clone();
            let target=vm.shared_runtime().lock()?.define_scalar_callback(usize::from(!static_target),false,Arc::new(move |rt,args|{
                // Nested work and the store are usable during callback. The
                // dispatch did not hold its lock across managed execution.
                rt.collect_garbage_minor()?;
                assert_eq!(lock(&store)?.heap_id,Some(rt.heap.id()));
                called.lock().unwrap().push(args.first().map(Value::as_i32).transpose()?);
                Ok(None)
            }))?;
            let entry=types.pe.image_base()+0x48a710;
            let ctor=objects.bind_v29_action(&mut vm,&types,action,options,static_target,target,fixture_slot,entry)?;
            assert!(vm.invoke(invoke.clone(),&[Value::I32(id)]).is_err());
            if !static_target {
                assert!(vm.invoke(ctor.clone(),&[Value::I32(id),Value::I32(0)]).is_err());
            }
            assert_eq!(vm.invoke(ctor,&[Value::I32(id),Value::I32(if static_target {0} else {receiver})])?,None);
            vm.shared_runtime().lock()?.collect_garbage()?;
            for _ in 0..3 {assert_eq!(vm.invoke(invoke.clone(),&[Value::I32(id)])?,None);}
            assert_eq!(*observed.lock().unwrap(),vec![(!static_target).then_some(receiver);3]);
            let st=lock(&objects.store)?;
            let o=&st.instances[&id];
            let from=0x28usize-HEADER as usize;
            assert_eq!(u64::from_le_bytes(o.bytes[from..from+8].try_into()?),info);
            observed_ids.push(id);
        }
        assert!(vm.invoke(invoke.clone(),&[Value::I32(0)]).is_err());
        assert!(vm.invoke(invoke,&[Value::I32(receiver)]).is_err());
        assert_ne!(observed_ids[0],observed_ids[1]);
        Ok(())
    }
}

/// The original MotionDispatcher constructor allocates Action<Exception> with
/// the concrete inherited MulticastDelegate layout. Allocation is distinct
/// from binding the one-argument constructor or dispatching the callback.
pub(super) fn is_original_exception_action_allocation(
    types: &RegisteredTypes, owner: u32, arguments: &[u32],
) -> Result<bool> {
    if types.metadata.version() != 29 || types.arch != code::Architecture::Amd64 {return Ok(false);}
    let m = &types.metadata;
    let (image, ns, name, _) = m.layout_owner(owner)?;
    if (image, ns, name) != ("mscorlib.dll", "System", "Action`1") {return Ok(false);}
    let exception = m.by_value_type_index("mscorlib", "System", "Exception")?.1;
    if arguments != [exception] {return Ok(false);}
    let original = UsageIdentity::GenericClass { type_def: owner, arguments: vec![exception] };
    ensure!(crate::RuntimeMetadata::describe(types, 0x4190268)? == original
        && types.metadata.class_initializer_index(owner)?.is_none(),
        "unrecognized original Action<Exception> class");
    let action = m.named_type("mscorlib", "System", "Action")?;
    validate_action(types, action)?;
    Ok(true)
}

/// Audited, opt-in same-type delegate combination for the installed v29 player.
/// Other delegate signatures, removal and reflection are independent paths.
pub(crate) fn multicast_enabled() -> bool {
    std::env::var_os("CRYSIRROR_V29_ACTION_MULTICAST_BRINGUP").is_some_and(|v| v == "1")
}

fn multicast_layout(types: &RegisteredTypes, owner: u32) -> Result<(u32, u32)> {
    let delegate = validate_action(types, owner)?;
    let m = &types.metadata;
    let pe = &types.pe;
    let multi = m.named_type("mscorlib", "System", "MulticastDelegate")?;
    let element = m.definition_byval(delegate)?;
    let field = types.class_layout(multi)?.fields.into_iter().find(|f| f.name == "delegates")
        .context("unregistered multicast invocation list")?;
    let expected = UsageIdentity::VectorClass { element };
    ensure!(
        field.token == 0x040007a2 && field.storage == (FieldStorage::Instance { offset: 0x78 })
            && field.type_tag == 0x1d && field.width == Some(8) && field.type_modifiers == 0
            && types.class_identity(field.type_index)? == expected
            && crate::RuntimeMetadata::describe(types, 0x417cd80)? == expected
            && crate::RuntimeMetadata::describe(types, 0x417c9f0)? == (UsageIdentity::Class { type_def: multi })
            && m.class_initializer_index(owner)?.is_none(),
        "unknown original multicast Action storage or initializer"
    );
    let body = types.method_definition(m.virtual_method(owner, 11)?)?;
    let module = code::module_table(pe, types.arch, body.image)?;
    let (entry, _) = code::method_body(pe, module, body.image, body.token)?;
    ensure!(body.token == 0x06001066 && body.owner == multi && body.name == "CombineImpl"
        && body.parameters.len() == 1
        && body.parameters.iter().chain(std::iter::once(&body.return_type))
            .all(|&p| types.class_definition(p).ok() == Some(delegate))
        && crate::burst_delegate::helper_target(pe, entry + 0x85, &[0xe8])? == 0x26f3540
        && entry == 0x26f9170, "unrecognized multicast Action CombineImpl slot");
    for (rva, count, hash) in [(entry, 0x394, 0x3a41672657f8dbcb),
        (0x26f3540, 0x7a, 0x07c8a02c45e1a475), (0x4100, 0x58, 0x4bacd2ff9016a44f)] {
        ensure!(executable(pe, rva, count)?.iter().fold(0xcbf29ce484222325u64, |h, &b|
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)) == hash,
            "changed multicast Action native body at {rva:#x}");
    }
    Ok((multi, element))
}

/// Return a checked copy of the invocation list. CLR leaves have closed typed
/// bindings; wrapper objects must refer to the rooted original Delegate[] field.
fn members(
    rt: &Runtime,
    st: &Store,
    owner: u32,
    multi: u32,
    element: u32,
    id: i32,
    out: &mut Vec<i32>,
) -> clr::Result<()> {
    let wrapper = st.instances.get(&id).filter(|o| o.shape.owner == owner && st.heap_id == Some(rt.heap.id()))
        .ok_or_else(|| clr::Error::Host("foreign or invalid v29 Action".into()))?;
    let field = wrapper.shape.fields.iter().find(|f| f.owner == multi && f.offset == 0x78)
        .and_then(|f| f.reference).ok_or_else(|| clr::Error::Host("untraced multicast invocation list".into()))?;
    let ObjectData::Array { elements, .. } = rt.heap.get(wrapper.root.object())? else {
        return Err(clr::Error::Host("invalid Action backing".into()));
    };
    match elements.get(field) {
        Some(Value::Null) if st.actions.contains_key(&id) => {
            out.try_reserve(1).map_err(limit)?;
            out.push(id);
        }
        Some(Value::Object(list)) if !st.actions.contains_key(&id) => {
            let vector = st.tickets.get(&list).and_then(|ticket| st.vectors.get(ticket))
                .filter(|v| v.element == Some(element) && v.root.object() == list)
                .ok_or_else(|| clr::Error::Host("invalid Action Delegate[]".into()))?;
            let ObjectData::Array { elements, .. } = rt.heap.get(vector.root.object())? else {
                return Err(clr::Error::Host("invalid Action Delegate[] backing".into()));
            };
            if elements.len() < 2 {
                return Err(clr::Error::Host("invalid short multicast invocation list".into()));
            }
            out.try_reserve(elements.len()).map_err(limit)?;
            for value in elements.iter() {
                let Value::Object(obj) = value else {
                    return Err(clr::Error::Host("invalid null multicast leaf".into()));
                };
                let ticket = st.tickets.get(&obj).copied().filter(|ticket| st.actions.contains_key(ticket)
                    && st.instances.get(ticket).is_some_and(|o| o.root.object() == obj && o.shape.owner == owner))
                    .ok_or_else(|| clr::Error::Host("invalid nested multicast leaf".into()))?;
                out.push(ticket);
            }
        }
        _ => return Err(clr::Error::Unsupported("unbound v29 Action invocation shape".into())),
    }
    Ok(())
}

impl ManagedObjects {
    pub(crate) fn link_v29_litmotion_static_exchange(
        &self, vm: &mut ImageRuntime, types: &RegisteredTypes, owner: u32, offset: u32,
    ) -> Result<MethodHandle> {
        let field=types.class_layout(owner)?.static_field_at(offset)?.clone();
        let action=types.metadata.named_type("mscorlib","System","Action")?;
        ensure!(types.metadata.version()==29
            && owner==types.metadata.named_type("LitMotion","LitMotion","PlayerLoopHelper")?
            && offset<=0x38 && offset%8==0 && field.width==Some(8)
            && field.type_modifiers==0 && types.class_definition(field.type_index)?==action,
            "unverified v29 PlayerLoop static increment");
        let target=FieldTarget::read(types,field.type_index)?;
        let key=(owner,field.token,None);
        let store=self.store.clone();
        let runtime=vm.shared_runtime();
        let mut rt=runtime.lock()?;
        self.bind_domain(rt.heap.id(),types)?;
        Ok(rt.define_scalar_callback(2,true,Arc::new(move|rt,args|{
            let expected=args[0].as_i32()?;
            let replacement=args[1].as_i32()?;
            let mut state=lock(&store)?;
            if state.heap_id!=Some(rt.heap.id()) {
                return Err(clr::Error::Host("foreign PlayerLoop event domain".into()));
            }
            let expected_object=target.checked(&state,expected)?;
            let replacement=target.checked(&state,replacement)?;
            let actual=state.statics.get(&key).map(|root|root.object());
            let previous=actual.map(|object| state.tickets.get(&object).copied()
                .ok_or_else(||clr::Error::Host("untracked v29 PlayerLoop event".into())))
                .transpose()?.unwrap_or(0);
            if actual==expected_object {
                if let Some(object)=replacement {
                    let root=rt.root(object)?;
                    state.statics.try_reserve(1).map_err(limit)?;
                    state.statics.insert(key,root);
                } else {
                    state.statics.remove(&key);
                }
            }
            Ok(Some(Value::I32(previous)))
        }))?)
    }
}

impl ManagedObjects {
    pub(crate) fn combine_v29_action(
        &mut self, vm: &mut ImageRuntime, types: &RegisteredTypes, owner: u32,
    ) -> Result<MethodHandle> {
        let (multi, element) = multicast_layout(types, owner)?;
        let shape = Arc::new(Shape::read(types, owner)?);
        let new = self.link_vector(vm, types, element, VectorOp::New)?;
        let put = self.link_vector(vm, types, element, VectorOp::Store)?;
        let set_list = self.link_ref_field(vm, types, multi, 0x78, false, true)?;
        let store = self.store.clone();
        fn ticket(rt: &mut Runtime, method: MethodHandle, values: &[Value]) -> clr::Result<i32> {
            rt.invoke_preserving_exception(method, values)?
                .ok_or_else(|| clr::Error::InvalidProgram("missing v29 multicast vector ticket".into()))?.as_i32()
        }
        Ok(vm.shared_runtime().lock()?.define_scalar_callback(2, true, Arc::new(move |rt, args| {
            let l = args[0].as_i32()?;
            let r = args[1].as_i32()?;
            if l == 0 || r == 0 {
                return Ok(Some(Value::I32(if l == 0 { r } else { l })));
            }
            let mut all = Vec::new();
            {
                let domain = lock(&store)?;
                members(rt, &domain, owner, multi, element, l, &mut all)?;
                members(rt, &domain, owner, multi, element, r, &mut all)?;
            }
            let n = i32::try_from(all.len()).map_err(limit)?;
            // No guest callback runs during a checked concrete Action allocation
            // or a typed array write, matching the original same-type branch.
            let action = allocate(rt, &store, &shape, None)?;
            let list = ticket(rt, new.clone(), &[Value::I32(n)])?;
            for (index, leaf) in all.into_iter().enumerate() {
                rt.invoke_preserving_exception(put.clone(), &[Value::I32(list), Value::I32(index as i32), Value::I32(leaf)])?;
            }
            rt.invoke_preserving_exception(set_list.clone(), &[Value::I32(action), Value::I32(list)])?;
            Ok(Some(Value::I32(action)))
        }))?)
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_v29_action_dispatches_typed_multicast_order_and_exception_prefix() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut metadata = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = crate::metadata::player_directory::read(&mut metadata, &image)?.context("native v29 metadata")?;
    let m = directory.metadata(&metadata)?;
    let types = RegisteredTypes::parse(&m, &image)?;
    let owner = m.named_type("mscorlib", "System", "Action")?;
    let (multi, element) = multicast_layout(&types, owner)?;
    let mut vm = ImageRuntime::new(Default::default());
    let mut objects = ManagedObjects::default();
    let combine = objects.combine_v29_action(&mut vm, &types, owner)?;
    let dispatch = objects.invoke_v29_action_with_multicast(&mut vm, &types, owner, true)?;
    let shared = vm.shared_runtime();
    let guard = shared.lock()?.define_scalar_action(|| Ok(()))?;
    let allocate_action = objects.allocator(&mut vm, &types, owner, guard)?;
    let capture = Arc::new(Mutex::new(Vec::<usize>::new()));
    let mut ids = Vec::new();
    for tag in [1, 2, 3, 4] {
        let id = vm.invoke(allocate_action.clone(), &[])?.unwrap().as_i32()?;
        let capture = capture.clone();
        let store = objects.store.clone();
        let leaf = shared.lock()?.define_scalar_callback(0, false, Arc::new(move |rt, _| {
            { let _check_no_held_lock = store.try_lock()
                .map_err(|_| clr::Error::Host("multicast call retained managed object lock".into()))?; }
            rt.collect_garbage()?;
            capture.lock().map_err(|_| clr::Error::Host("fixture trace poisoned".into()))?.push(tag);
            if tag == 4 {
                return Err(clr::Error::Managed { type_name: "System.InvalidOperationException".into(),
                    message: "fixture stop after original exception prefix".into(), stack_trace: Vec::new() });
            }
            Ok(None)
        }))?;
        if tag != 3 {
            lock(&objects.store)?.actions.insert(id, Binding { code: leaf, instance: false });
        }
        ids.push(id);
    }
    let [a, b, unbound, error] = ids[..] else { unreachable!() };
    let pair = |vm: &mut ImageRuntime, l: i32, r: i32| -> Result<i32> {
        Ok(vm.invoke(combine.clone(), &[Value::I32(l), Value::I32(r)])?.unwrap().as_i32()?)
    };
    assert_eq!(pair(&mut vm, a, 0)?, a);
    assert_eq!(pair(&mut vm, 0, b)?, b);
    assert!(pair(&mut vm, a, unbound).is_err());
    let ab = pair(&mut vm, a, b)?;
    let ba = pair(&mut vm, b, a)?;
    let abba = pair(&mut vm, ab, ba)?;
    let with_error = pair(&mut vm, a, error)?;
    let error_prefix = pair(&mut vm, with_error, abba)?;
    assert_ne!(ab, ba);
    assert_ne!(abba, ab);
    assert_ne!(abba, ba);
    {
        let rt = shared.lock()?;
        let st = lock(&objects.store)?;
        let mut list = Vec::new();
        members(&rt, &st, owner, multi, element, abba, &mut list)?;
        assert_eq!(list, [a,b,b,a]);
    }
    vm.invoke(dispatch.clone(), &[Value::I32(abba)])?;
    assert_eq!(capture.lock().unwrap().drain(..).collect::<Vec<_>>(), [1,2,2,1]);
    let got = vm.invoke(dispatch.clone(), &[Value::I32(error_prefix)]).expect_err("managed exception");
    assert!(got.to_string().contains("System.InvalidOperationException"), "{got:#}");
    assert_eq!(capture.lock().unwrap().drain(..).collect::<Vec<_>>(), [1,4]);
    vm.invoke(dispatch.clone(), &[Value::I32(ab)])?;
    assert_eq!(capture.lock().unwrap().drain(..).collect::<Vec<_>>(), [1,2]);
    assert!(vm.invoke(dispatch, &[Value::I32(unbound)]).is_err());
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_dispatcher_exception_action_allocates_inherited_traced_fields() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let native = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut data = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = crate::metadata::player_directory::read(&mut data, &native)?.context("v29 player directory")?;
    let meta = directory.metadata(&data)?;
    let types = RegisteredTypes::parse(&meta, &native)?;
    let identity = crate::RuntimeMetadata::describe(&types, 0x4190268)?;
    let UsageIdentity::GenericClass{type_def: owner, arguments} = &identity else { bail!("original Action<Exception> not inflated"); };
    assert!(is_original_exception_action_allocation(&types, *owner, arguments)?);
    let string = meta.by_value_type_index("mscorlib","System","String")?.1;
    assert!(!is_original_exception_action_allocation(&types, *owner, &[string])?);
    assert!(super::closed_reference::instance_shape(&types, *owner, arguments, true).is_err());
    let mut vm = ImageRuntime::new(Default::default());
    let mut objects = ManagedObjects::default();
    let alloc = objects.allocator_for(&mut vm, &types, identity.clone(), None)?;
    let l = vm.invoke(alloc.clone(), &[])?.unwrap().as_i32()?;
    let r = vm.invoke(alloc, &[])?.unwrap().as_i32()?;
    assert_ne!(l, r);
    let shared = vm.shared_runtime();
    let mut rt = shared.lock()?;
    rt.collect_garbage()?;
    for id in [l,r] {
        let fields = objects.inspect(&rt, id)?;
        assert_eq!(fields.type_def, *owner);
        use super::FieldValue::*;
        assert_eq!(fields.fields.iter().find(|f|f.offset==0x10).map(|f|&f.value), Some(&Scalar(vec![0;8])));
        assert_eq!(fields.fields.iter().find(|f|f.offset==0x20).map(|f|&f.value), Some(&Reference(None)));
        assert_eq!(fields.fields.iter().find(|f|f.offset==0x78).map(|f|&f.value), Some(&Reference(None)));
    }
    drop(rt);
    let original = crate::RuntimeMetadata::default();
    let va = types.pe.image_base()+0xee2fa0;
    let ctor = objects.v29_exception_action_ctor(&mut vm,&types,&original,va,0x4190268,0x413fcb0)?
        .context("original exception Action constructor")?;
    assert!(objects.v29_exception_action_ctor(&mut vm,&types,&original,va+1,0x4190268,0x413fcb0)?.is_none());
    assert!(vm.invoke(ctor.clone(),&[Value::I32(l),Value::I32(0)]).is_err());
    let handle = original.resolve(&types,0x413fcb0)?.handle;
    assert!(vm.invoke(ctor.clone(),&[Value::I32(l),Value::I32(r)]).is_err(), "static receiver must be null");
    vm.invoke(ctor,&[Value::I32(l),Value::I32(0)])?;
    let rt = shared.lock()?;
    let snapshot = objects.inspect(&rt,l)?;
    for (offset,bits) in [(0x10,types.pe.image_base()+0x22ec2b0),
        (0x18,types.pe.image_base()+0x3e40), (0x28,handle),
        (0x38,types.pe.image_base()+0x3db0),(0x40,u64::from(l as u32))] {
        assert_eq!(snapshot.fields.iter().find(|f|f.offset==offset).map(|f|&f.value),
            Some(&super::FieldValue::Scalar(bits.to_le_bytes().to_vec())));
    }
    assert_eq!(snapshot.fields.iter().find(|f|f.offset==0x20).map(|f|&f.value),Some(&super::FieldValue::Reference(None)));
    Ok(())
}
