// SPDX-License-Identifier: MPL-2.0
//! Bind a closed Func<TResult> to a registered zero-argument method. Native
//! code and MethodInfo pointers remain guest values. The receiver is a traced
//! reference, including when its only remaining reference is the delegate.
use super::*;
use crate::{RuntimeMetadata, burst_delegate, code};

#[derive(Clone, Copy)]
struct DelegateCells {
    pointer: u32,
    info: u32,
    receiver: u32,
    static_adapter: Option<(u64, u64)>,
    bound_extra: Option<u64>,
}

impl ManagedObjects {
    /// The verified closed Action<Exception> constructor ignores the R9
    /// input and keeps the concrete allocation/registered MethodInfo identity.
    /// Its callback is not executed by construction.
    pub(crate) fn v29_exception_action_ctor(
        &self, vm: &mut ImageRuntime, types: &RegisteredTypes, metadata: &RuntimeMetadata,
        va: u64, class_slot: u32, target_slot: u32,
    ) -> Result<Option<MethodHandle>> {
        if types.metadata.version()!=29 || types.arch!=code::Architecture::Amd64
            || va.checked_sub(types.pe.image_base())!=Some(0xee2fa0)
            || class_slot!=0x4190268 || target_slot!=0x413fcb0 { return Ok(None); }
        let identity = RuntimeMetadata::describe(types, class_slot)?;
        let UsageIdentity::GenericClass { type_def, arguments } = &identity else {
            bail!("unregistered original closed Action<Exception>");
        };
        ensure!(super::action_v29::is_original_exception_action_allocation(types,*type_def,arguments)?,
            "unrecognized v29 exception Action allocation");
        let UsageIdentity::Method { method_def, class_arguments, method_arguments } =
            RuntimeMetadata::describe(types,target_slot)? else { bail!("missing original exception handler MethodInfo"); };
        let m = types.method_definition(method_def)?;
        let dispatcher = types.metadata.named_type("LitMotion","LitMotion","MotionDispatcher")?;
        ensure!(class_arguments.is_empty() && method_arguments.is_empty()
            && m.owner==dispatcher && m.token==0x060002b4 && m.name=="DefaultUnhandledExceptionHandler"
            && m.flags & 0x450==0x10 && m.parameters==*arguments && types.primitive(m.return_type)?==crate::types::Primitive::Void,
            "unrecognized original exception Action signature");
        let module = code::module_table(&types.pe, types.arch, m.image)?;
        let (entry, _) = code::method_body(&types.pe, module, m.image, m.token)?;
        ensure!(entry==0x22ec2b0,"unrecognized original exception Action method body");
        let ctor_hash = burst_delegate::executable(&types.pe,0xee2fa0,0xec)?.iter()
            .fold(0xcbf29ce484222325u64,|h, &b|(h^u64::from(b)).wrapping_mul(0x100000001b3));
        ensure!(ctor_hash==0x92e22c333da74855
            && burst_delegate::helper_target(&types.pe,0xee3059,&[0x48,0x8d,0x0d])?==0x3e40
            && burst_delegate::helper_target(&types.pe,0xee3079,&[0x48,0x8d,0x05])?==0x3db0
            && burst_delegate::executable(&types.pe,0x3e40,16)?==
                [0x48,0x8b,0xc2,0x4c,0x8b,0xc9,0x49,0x8b,0xd0,0x48,0x8b,0xc8,0x49,0xff,0x61,0x10],
            "changed original one-reference Action constructor or adapter");
        let base = types.pe.image_base();
        let obj = types.metadata.by_value_type_index("mscorlib","System","Object")?.1;
        let target_type=FieldTarget::read(types,obj)?;
        let live = metadata.clone();
        let linked=self.publish_delegate(vm,types,identity,DelegateCells{
            pointer:0x10,info:0x28,receiver:0x20,static_adapter:Some((base+0x3e40,base+0x3db0)), bound_extra:None,
        },target_type,true,move |_| {
            let info=live.resolved_slot(target_slot)
                .ok_or_else(||clr::Error::Host("unresolved exception handler MethodInfo".into()))?;
            Ok((entry,info))
        })?;
        Ok(Some(linked))
    }

    /// Unity 2021 UniTask PlayerLoopRunner's exact closed, bound
    /// Action<Exception> cache leaf. Construction does not invoke the target.
    pub(crate) fn v29_unitask_runner_exception_action(
        &self, vm:&mut ImageRuntime, types:&RegisteredTypes,
    )->Result<MethodHandle> {
        let identity=RuntimeMetadata::describe(types,0x4190268)?;
        let UsageIdentity::GenericClass{type_def,arguments}=&identity else {
            bail!("missing registered UniTask Action<Exception>");
        };
        ensure!(super::action_v29::is_original_exception_action_allocation(types,*type_def,arguments)?,
            "unrecognized UniTask Action<Exception> allocation");
        let UsageIdentity::Class{type_def:closure}=RuntimeMetadata::describe(types,0x419e990)? else {
            bail!("unregistered UniTask runner delegate owner");
        };
        let UsageIdentity::Method{method_def,class_arguments,method_arguments}=
            RuntimeMetadata::describe(types,0x419e998)? else {bail!("unregistered UniTask runner handler");};
        let m=types.method_definition(method_def)?;
        ensure!(m.owner==closure && m.image=="UniTask.dll" && m.class=="<>c"
            && m.name=="<.ctor>b__9_0" && m.token==0x060004a1 && m.parameters==*arguments
            && m.flags&(0x10|0x40|0x400)==0 && m.class_arity==0 && m.method_arity==0
            && types.primitive(m.return_type)?==crate::types::Primitive::Void
            && class_arguments.is_empty() && method_arguments.is_empty(),
            "unrecognized original UniTask exception handler");
        let table=code::module_table(&types.pe,types.arch,m.image)?;
        let (entry,_)=code::method_body(&types.pe,table,m.image,m.token)?;
        let pe=&types.pe;
        let tail=burst_delegate::executable(pe,0xee3121,0x28)?;
        ensure!(tail[..17]==[0x4d,0x85,0xdb,0x74,0x23,0x49,0x8b,0x41,0x20,0x49,0x8b,0x49,0x10,0x49,0x89,0x41,0x40]
            && tail[28..]==[0x48,0x89,0x0a,0x49,0x89,0x41,0x38,0x48,0x83,0xc4,0x28,0xc3]
            && burst_delegate::helper_target(pe,0xee3136,&[0x48,0x8d,0x05])?==0x3db0,
            "unverified UniTask bound-method delegate lanes");
        let meta=vm.metadata.clone();
        self.publish_delegate(vm,types,identity,DelegateCells{
            pointer:0x10,info:0x28,receiver:0x20,static_adapter:None,bound_extra:Some(pe.image_base()+0x3db0),
        }, FieldTarget::read(types,types.metadata.definition_byval(closure)?)?,false,move |_| {
            let info=meta.resolved_slot(0x419e998).ok_or_else(||clr::Error::Host("unresolved UniTask handler".into()))?;
            Ok((entry,info))
        })
    }

    pub(crate) fn link_delegate(
        &mut self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        metadata: &RuntimeMetadata,
        va: u64,
        class_slot: u32,
        ctor_slot: u32,
        target_slot: u32,
    ) -> Result<Option<MethodHandle>> {
        let identity = RuntimeMetadata::describe(types, class_slot)?;
        let UsageIdentity::GenericClass {
            type_def,
            arguments,
        } = &identity
        else {
            return Ok(None);
        };
        let (image,_,_,_)=types.metadata.layout_owner(*type_def)?;
        let (_, multicast)=types.metadata.by_value_type_index("mscorlib","System","MulticastDelegate")?;
        if types.metadata.parent_type(*type_def)?!=multicast{return Ok(None)}
        let UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
        } = RuntimeMetadata::describe(types, ctor_slot)?
        else {
            return Ok(None);
        };
        let ctor = types.method_definition(method_def)?;
        if ctor.name != ".ctor" {
            return Ok(None);
        }
        let (_, obj) = types
            .metadata
            .by_value_type_index("mscorlib", "System", "Object")?;
        let (_, intptr) = types
            .metadata
            .by_value_type_index("mscorlib", "System", "IntPtr")?;
        let (_, void) = types
            .metadata
            .by_value_type_index("mscorlib", "System", "Void")?;
        let (_, multicast) =
            types
                .metadata
                .by_value_type_index("mscorlib", "System", "MulticastDelegate")?;
        ensure!(
            ctor.owner == *type_def
                && &class_arguments == arguments
                && method_arguments.is_empty()
                && ctor.parameters == [obj, intptr]
                && ctor.return_type == void
                && ctor.flags & 0x1c10 == 0x1800
                && types.metadata.parent_type(*type_def)? == multicast,
            "invalid delegate constructor signature"
        );
        let module = code::module_table(&types.pe, types.arch, image)?;
        let table = burst_delegate::generic_table(&types.metadata, types, module)?;
        let base = types.pe.image_base();
        let rva = u32::try_from(
            va.checked_sub(base)
                .context("delegate entry outside image")?,
        )?;
        burst_delegate::check_generic_target(types, table, ctor_slot, rva)?;
        let UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
        } = RuntimeMetadata::describe(types, target_slot)?
        else {
            bail!("invalid delegate target")
        };
        let target = types.method_definition(method_def)?;
        let parameters=types.metadata.generic_parameter_range(*type_def,false)?;
        let substituted=|idx:u32| -> Result<(u64,u32)> {
            let (payload,bits)=crate::types::type_row(&types.pe,types.table,idx)?;
            if bits>>16==0x13 {
                let p=usize::try_from(payload)?;
                ensure!(parameters.contains(&p),"foreign delegate type parameter");
                let arg=arguments.get(p-parameters.start).context("missing delegate type argument")?;
                let (v,b)=crate::types::type_row(&types.pe,types.table,*arg)?;
                Ok((v,b>>16))
            } else {Ok((payload,bits>>16))}
        };
        let invokes=types.metadata.owner_methods(*type_def)?.map(|i|types.method_definition(i as u32)).collect::<Result<Vec<_>>>()?;
        let invoke=invokes.iter().find(|m|m.name=="Invoke").context("missing delegate Invoke")?;
        ensure!(parameters.len()==arguments.len() && target.parameters.len()==invoke.parameters.len() && target.flags&0x400==0 && class_arguments.is_empty() && method_arguments.is_empty() && substituted(invoke.return_type)?==substituted(target.return_type)?,"incompatible delegate target");
        for (&formal,&actual) in invoke.parameters.iter().zip(&target.parameters){ensure!(substituted(formal)?==substituted(actual)?,"incompatible delegate parameter")}
        let is_static = target.flags & 16 != 0;
        let target_type = FieldTarget::read(types, types.metadata.definition_byval(target.owner)?)?;
        let module = code::module_table(&types.pe, types.arch, target.image)?;
        let (entry, _) = code::method_body(&types.pe, module, target.image, target.token)?;
        let metadata = metadata.clone();
        let method = self.delegate_binding(
            vm,
            types,
            identity,
            rva,
            entry,
            target_type,
            is_static,
            move || {
                metadata
                    .resolved_slot(target_slot)
                    .ok_or_else(|| clr::Error::Host("unresolved delegate MethodInfo".into()))
            },
        )?;
        Ok(Some(method))
    }

    pub(super) fn delegate_binding(
        &self,
        vm: &mut ImageRuntime,
        types: &RegisteredTypes,
        identity: UsageIdentity,
        rva: u32,
        entry: u32,
        target_type: FieldTarget,
        is_static: bool,
        method_info: impl Fn() -> clr::Result<u64> + Send + Sync + 'static,
    ) -> Result<MethodHandle> {
        self.resolved_delegate_binding(vm,types,identity,rva,target_type,is_static,move |_| Ok((entry,method_info()?)))
    }

    pub(crate) fn ordinary_delegate(&self, vm:&mut ImageRuntime, types:&RegisteredTypes, va:u64, delegate:u32, target_slot:u32)->Result<Option<MethodHandle>>{
        let (_,multicast)=types.metadata.by_value_type_index("mscorlib","System","MulticastDelegate")?;
        if types.metadata.parent_type(delegate)?!=multicast {return Ok(None)}
        let methods=types.metadata.owner_methods(delegate)?.map(|i|types.method_definition(i as u32)).collect::<Result<Vec<_>>>()?;
        let (_,obj)=types.metadata.by_value_type_index("mscorlib","System","Object")?;
        let (_,intptr)=types.metadata.by_value_type_index("mscorlib","System","IntPtr")?;
        let ctor=methods.iter().find(|m|m.name==".ctor" && m.parameters==[obj,intptr]).context("missing delegate constructor")?;
        let table=code::module_table(&types.pe,types.arch,ctor.image)?;
        let (rva,_)=code::method_body(&types.pe,table,ctor.image,ctor.token)?;
        if va!=types.pe.image_base()+u64::from(rva){return Ok(None)}
        let UsageIdentity::Method{method_def,class_arguments,method_arguments}=RuntimeMetadata::describe(types,target_slot)? else {bail!("invalid delegate method slot")};
        let target=types.method_definition(method_def)?;
        let invoke=methods.iter().find(|m|m.name=="Invoke").context("missing delegate Invoke")?;
        let same_type=|a,b|->Result<bool>{let (ap,af)=crate::types::type_row(&types.pe,types.table,a)?;let (bp,bf)=crate::types::type_row(&types.pe,types.table,b)?;Ok(ap==bp && af>>16==bf>>16)};
        ensure!(class_arguments.is_empty() && method_arguments.is_empty() && target.class_arity==0 && target.method_arity==0 && target.flags & 0x400==0 && same_type(target.return_type,invoke.return_type)? && invoke.parameters.len()==target.parameters.len(),"incompatible ordinary delegate signature");
        for (&formal,&actual) in invoke.parameters.iter().zip(&target.parameters){ensure!(same_type(formal,actual)?,"incompatible delegate parameter")}
        let table=code::module_table(&types.pe,types.arch,target.image)?;
        let (entry,_)=code::method_body(&types.pe,table,target.image,target.token)?;
        let target_type=FieldTarget::read(types,types.metadata.definition_byval(target.owner)?)?;
        let metadata=vm.metadata.clone();
        let method_info = move || metadata.resolved_slot(target_slot).ok_or_else(||clr::Error::Host("unresolved delegate MethodInfo".into()));
        let identity = UsageIdentity::Class { type_def: delegate };
        let method = if types.metadata.version() == 29
            && types.metadata.named_type("mscorlib", "System.Reflection", "MemberFilter")? == delegate
        {
            let filter_owner = types.metadata.named_type("mscorlib", "System", "Type")?;
            let (_, member) = types.metadata.by_value_type_index("mscorlib", "System.Reflection", "MemberInfo")?;
            let (_, boolean) = types.metadata.by_value_type_index("mscorlib", "System", "Boolean")?;
            ensure!(target.owner == filter_owner && target.image == "mscorlib.dll"
                && target.flags & 0x50 == 0x10 && matches!(target.name,
                    "FilterAttributeImpl" | "FilterNameImpl" | "FilterNameIgnoreCaseImpl")
                && same_type(invoke.return_type, boolean)?
                && invoke.parameters.len() == 2 && same_type(invoke.parameters[0], member)?
                && same_type(invoke.parameters[1], obj)?,
                "unsupported v29 MemberFilter target");
            let cells = v29_static_member_filter(types, rva, invoke.token)?;
            self.publish_delegate(vm, types, identity, cells, target_type, true,
                move |_| Ok((entry, method_info()?)))?
        } else {
            self.delegate_binding(vm,types,identity,rva,entry,target_type,target.flags&16!=0,method_info)?
        };
        Ok(Some(method))
    }

    pub(crate) fn virtual_delegate(&self, vm:&mut ImageRuntime, types:&RegisteredTypes, va:u64, delegate:u32, receiver:u32, slot:usize) -> Result<Option<MethodHandle>> {
        let (_, multicast) = types.metadata.by_value_type_index("mscorlib","System","MulticastDelegate")?;
        if types.metadata.parent_type(delegate)? != multicast {return Ok(None)}
        let (image,_,_,_)=types.metadata.layout_owner(delegate)?;
        let table=code::module_table(&types.pe,types.arch,image)?;
        let (_,object)=types.metadata.by_value_type_index("mscorlib","System","Object")?;
        let (_,intptr)=types.metadata.by_value_type_index("mscorlib","System","IntPtr")?;
        let methods=types.metadata.owner_methods(delegate)?.map(|i|types.method_definition(i as u32)).collect::<Result<Vec<_>>>()?;
        let Some(ctor)=methods.iter().find(|m|m.name==".ctor" && m.parameters==[object,intptr]) else {return Ok(None)};
        let (rva,_)=code::method_body(&types.pe,table,image,ctor.token)?;
        if types.pe.image_base()+u64::from(rva)!=va {return Ok(None)}
        let invoke=methods.iter().find(|m|m.name=="Invoke").context("missing delegate Invoke")?;
        let mut targets=HashMap::new();
        for owner in types.metadata.concrete_hierarchy(receiver)? {
            let index=types.metadata.virtual_method(owner,slot)?;
            let target=types.method_definition(index)?;
            ensure!(target.flags & 0x50 == 0x40 && target.method_arity==0 && target.class_arity==0 && target.parameters==invoke.parameters && target.return_type==invoke.return_type,"incompatible virtual delegate target");
            if target.flags & 0x400!=0 {continue}
            let module=code::module_table(&types.pe,types.arch,target.image)?;
            let (entry,_)=code::method_body(&types.pe,module,target.image,target.token)?;
            targets.insert(owner,(entry,UsageIdentity::Method{ method_def:index, class_arguments:Vec::new(),method_arguments:Vec::new()}));
        }
        let metadata=vm.metadata.clone();
        let registration=types.registration_id.clone();
        let field_type=FieldTarget::read(types,types.metadata.definition_byval(receiver)?)?;
        let method=self.resolved_delegate_binding(vm,types,UsageIdentity::Class{type_def:delegate},rva,field_type,false,move |actual|{
            let (rva,identity)=actual.and_then(|owner|targets.get(&owner)).ok_or_else(||clr::Error::Host("unknown virtual delegate receiver".into()))?;
            Ok((*rva,metadata.intern_context_method(&registration,identity).map_err(|e|clr::Error::Host(e.to_string()))?))
        })?;
        Ok(Some(method))
    }

    fn resolved_delegate_binding(&self, vm:&mut ImageRuntime, types:&RegisteredTypes, identity:UsageIdentity, rva:u32, target_type:FieldTarget, is_static:bool, resolve:impl Fn(Option<u32>)->clr::Result<(u32,u64)>+Send+Sync+'static) ->Result<MethodHandle> {
        let base = types.pe.image_base();
        let mut reader = burst_delegate::Reader {
            base: rva,
            bytes: burst_delegate::executable(&types.pe, rva, 23)?,
            pc: 0,
        };
        reader.take(&[0x49, 0x8b, 0x00, 0x48, 0x89, 0x41])?;
        let ptr = u32::from(reader.byte()?);
        reader.take(&[0x4c, 0x89, 0x41])?;
        let info = u32::from(reader.byte()?);
        reader.take(&[0x48, 0x83, 0xc1])?;
        let receiver = u32::from(reader.byte()?);
        reader.take(&[0x48, 0x89, 0x11])?;
        ensure!(
            crate::array_empty::is_write_barrier(
                types,
                base + u64::from(reader.rel(&[0xe9], &[])?)
            ),
            "invalid delegate publication barrier"
        );
        self.publish_delegate(vm, types, identity, DelegateCells {
            pointer: ptr, info, receiver, static_adapter: None, bound_extra:None,
        }, target_type, is_static, resolve)
    }

    fn publish_delegate(&self, vm:&mut ImageRuntime, types:&RegisteredTypes, identity:UsageIdentity,
        cells:DelegateCells, target_type:FieldTarget, is_static:bool,
        resolve:impl Fn(Option<u32>)->clr::Result<(u32,u64)>+Send+Sync+'static) ->Result<MethodHandle> {
        let base = types.pe.image_base();
        let DelegateCells { pointer: ptr, info, receiver, static_adapter, bound_extra } = cells;
        ensure!(bound_extra.is_none() || (!is_static && static_adapter.is_none()),
            "unexpected bound delegate adapter");
        let delegate = types
            .metadata
            .named_type("mscorlib", "System", "Delegate")?;
        let layout = types.class_layout(delegate)?;
        for (name, offset, ty) in [
            ("method_ptr", ptr, 0x18),
            ("method", info, 0x18),
            ("m_target", receiver, 0x1c),
        ] {
            ensure!(
                layout.fields.iter().any(|f| f.name == name
                    && f.storage == (FieldStorage::Instance { offset })
                    && f.width == Some(8)
                    && f.type_tag == ty),
                "delegate field mismatch: {name}"
            );
        }
        if static_adapter.is_some() || bound_extra.is_some() {
            for (name, offset) in [("invoke_impl", 0x18), ("extra_arg", 0x38), ("method_code", 0x40)] {
                ensure!(layout.fields.iter().any(|f| f.name == name
                    && f.storage == (FieldStorage::Instance { offset })
                    && f.width == Some(8) && f.type_modifiers == 0 && f.type_tag == 0x18),
                    "v29 delegate field mismatch: {name}");
            }
        }
        let store = self.store.clone();
        Ok(vm.shared_runtime().lock()?.define_scalar_callback(
            2,
            false,
            Arc::new(move |rt, args| {
                let mut st = lock(&store)?;
                let receiver_id = args[1].as_i32()?;
                if st.heap_id != Some(rt.heap.id()) || (receiver_id == 0) != is_static {
                    return Err(clr::Error::Host("incompatible delegate receiver".into()));
                }
                let bound = target_type.checked(&st, receiver_id)?;
                let (entry,handle) = resolve(st.instances.get(&receiver_id).map(|o|o.shape.owner))?;
                let self_id = args[0].as_i32()?;
                // The domain issues I4 tickets with the high bit set.
                // Preserve all 32 bits in the wider guest lane.
                let method_code = u64::from(self_id as u32);
                let inst = st
                    .instances
                    .get_mut(&self_id)
                    .filter(|o| o.shape.assignable.contains(&identity))
                    .ok_or_else(|| clr::Error::Host("invalid delegate instance".into()))?;
                let field = inst
                    .shape
                    .fields
                    .iter()
                    .find(|f| f.offset == receiver && f.owner == delegate)
                    .and_then(|f| f.reference)
                    .ok_or_else(|| clr::Error::Host("missing delegate target slot".into()))?;
                let ObjectData::Array { elements, .. } = rt.heap.get_mut(inst.root.object())?
                else {
                    return Err(clr::Error::Host("invalid delegate storage".into()));
                };
                elements.set(field, bound.map_or(Value::Null, Value::Object))?;
                for (offset, value) in [(ptr, base + u64::from(entry)), (info, handle)] {
                    let start = (offset - HEADER) as usize;
                    inst.bytes[start..start + 8].copy_from_slice(&value.to_le_bytes());
                }
                if let Some((thunk, extra)) = static_adapter {
                    // The two adapters are guest code identities, never
                    // callable host pointers; the native method_code lane is
                    // a self-reference in this specific static delegate.
                    for (offset, value) in [(0x18, thunk), (0x38, extra), (0x40, method_code)] {
                        let start = (offset - HEADER) as usize;
                        inst.bytes[start..start + 8].copy_from_slice(&value.to_le_bytes());
                    }
                }
                if let Some(extra) = bound_extra {
                    for (offset,value) in [(0x18,base+u64::from(entry)),(0x38,extra),
                        (0x40,u64::from(receiver_id as u32))] {
                        let start=(offset-HEADER) as usize;
                        inst.bytes[start..start+8].copy_from_slice(&value.to_le_bytes());
                    }
                }
                Ok(None)
            }),
        )?)
    }
}

/// Exact registered v29 AMD64 two-argument, non-generic static construction.
/// This publishes the delegate. It does not pre-execute its filter method.
fn v29_static_member_filter(types:&RegisteredTypes, ctor:u32, invoke_token:u32) -> Result<DelegateCells> {
    ensure!(types.metadata.version() == 29 && types.arch == code::Architecture::Amd64,
        "unsupported MemberFilter architecture");
    let pe = &types.pe;
    let code = |off,len| burst_delegate::executable(pe,ctor+off,len);
    let rel = |off,prefix:&[u8]| burst_delegate::helper_target(pe,ctor+off,prefix);
    let (flag, bitmap) = crate::vector_code::v29_card_state(types)?.context("missing delegate GC profile")?;
    ensure!(code(0,0x13)? == [0x48,0x83,0xec,0x28,0x41,0xf6,0x40,0x53,2,0x4c,0x8b,0xda,0x4c,0x8b,0xc9,0x74,0x10,0x48,0x83]
        && code(0x21,4)? == [0x49,0x8b,0x40,0x08]
        && rel(0x25,&[0x83,0x3d])?.checked_add(1)==Some(flag)
        && code(0x2b,0x18)? == [0,0x48,0x89,0x41,0x10,0x4c,0x89,0x41,0x28,0x4c,0x89,0x59,0x20,
            0x74,0x47,0x4c,0x8d,0x51,0x20,0x49,0xc1,0xea,0x0c,0x48]
        && rel(0x42,&[0x48,0x8d,0x0d])?==bitmap
        && code(0x49,0x38)? == [0x41,0x81,0xe2,0xff,0xff,0x1f,0,0x41,0x8b,0xc2,0x48,0xc1,0xe8,6,
            0x41,0x83,0xe2,0x3f,0x48,0x8d,0x14,0xc1,0x0f,0x0d,0x0a,0x0f,0x1f,0x40,0,
            0x66,0x66,0x0f,0x1f,0x84,0,0,0,0,0,0x48,0x8b,2,0x48,0x8b,0xc8,0x4c,0x0f,0xab,0xd1,
            0xf0,0x48,0x0f,0xb1,0x0a,0x75,0xef],
        "unverified v29 MemberFilter store or GC profile");
    ensure!(code(0x81,0x1f)? == [0x41,0x0f,0xb6,0x50,0x52,0x4d,0x89,0x49,0x40,0x41,0x0f,0xb6,0x40,0x4c,0xc0,0xe8,4,
        0xa8,1,0x74,0x56,0x41,0xf6,0x40,0x53,0x10,0x74,0x17,0x80,0xfa,2]
        && code(0xb4,5)? == [0x80,0xfa,2,0x75,9]
        && code(0xc0,2)? == [0xeb,0x0c]
        && code(0xce,11)? == [0xb8,0x18,0,0,0,0x49,0x8b,0xd1,0x48,0x03,0xd0]
        && code(0xe0,12)? == [0x48,0x89,0x0a,0x49,0x89,0x41,0x38,0x48,0x83,0xc4,0x28,0xc3],
        "unverified v29 static two-reference delegate constructor path");
    let thunk = rel(0xb9,&[0x48,0x8d,0x0d])?;
    let extra = rel(0xd9,&[0x48,0x8d,0x05])?;
    ensure!(burst_delegate::executable(pe,thunk,22)? == [0x48,0x8b,0x41,0x10,0x4d,0x8b,0xd0,0x4c,0x8b,0xda,0x4d,
        0x8b,0xc1,0x49,0x8b,0xd2,0x49,0x8b,0xcb,0x48,0xff,0xe0], "unverified static MemberFilter adapter");
    ensure!(burst_delegate::executable(pe,extra,30)? == [0x48,0x89,0x5c,0x24,8,0x48,0x89,0x6c,0x24,0x10,
        0x48,0x89,0x74,0x24,0x18,0x48,0x89,0x7c,0x24,0x20,0x41,0x56,0x48,0x83,0xec,0x20,0x48,0x8b,0x41,0x78],
        "unverified MemberFilter multicast thunk identity");
    let corlib = code::module_table(pe, types.arch, "mscorlib")?;
    let (invoke, _) = code::method_body(pe, corlib, "mscorlib", invoke_token)?;
    ensure!(burst_delegate::executable(pe,invoke,15)? == [0x48,0x8b,0x41,0x18,0x4c,0x8b,0x49,0x28,0x48,0x8b,0x49,0x40,0x48,0xff,0xe0],
        "unverified MemberFilter.Invoke ABI");
    Ok(DelegateCells {
        pointer: 0x10, info: 0x28, receiver: 0x20,
        static_adapter: Some((pe.image_base()+u64::from(thunk), pe.image_base()+u64::from(extra))),
        bound_extra: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires SAMABAKE_ROOT; installed v29 MemberFilter registrations"]
    fn installed_v29_type_filters_preserve_distinct_static_method_info() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let image = std::fs::read(root.join("GameAssembly.dll"))?;
        let mut bytes = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let directory = crate::metadata::player_directory::read(&mut bytes,&image)?.context("installed v29 metadata")?;
        let meta = directory.metadata(&bytes)?;
        let types = RegisteredTypes::parse(&meta,&image)?;
        let owner = meta.named_type("mscorlib","System.Reflection","MemberFilter")?;
        let mut vm = ImageRuntime::new(Default::default());
        let mut objects = ManagedObjects::default();
        assert!(meta.owner_methods(owner)?.all(|i|types.method_definition(i as u32).is_ok_and(|m|m.name!=".cctor")));
        let guard = vm.shared_runtime().lock()?.define_scalar_callback(0,false,Arc::new(|_,_|Ok(None)))?;
        let factory = objects.allocator_for(&mut vm,&types,UsageIdentity::Class{type_def:owner},Some(guard))?;
        let base = types.pe.image_base();
        let mut created = Vec::new();
        assert!(objects.ordinary_delegate(&mut vm,&types,base+0x1f55a41,owner,0x4178a58)?.is_none());
        assert!(objects.ordinary_delegate(&mut vm,&types,base+0x1f55a40,owner,0x4178968).is_err());
        for (slot, rva) in [(0x4178a58,0x26af440),(0x4178a78,0x26af7e0),(0x4178a70,0x26afa90)] {
            let target = vm.metadata.resolve(&types,slot)?;
            let id = vm.invoke(factory.clone(),&[])?.context("allocated MemberFilter")?;
            let ctor = objects.ordinary_delegate(&mut vm,&types,base+0x1f55a40,owner,slot)?
                .context("registered MemberFilter constructor")?;
            assert!(vm.invoke(ctor.clone(),&[id.clone(),id.clone()]).is_err());
            vm.invoke(ctor,&[id.clone(),Value::I32(0)])?;
            created.push((id.as_i32()?, target.handle, rva));
        }
        let shared = vm.shared_runtime();
        let mut rt = shared.lock()?;
        rt.collect_garbage()?;
        assert_ne!(created[0].1,created[1].1);
        assert_ne!(created[1].1,created[2].1);
        for (id,handle,rva) in created {
            let snapshot = objects.inspect(&rt,id)?;
            let field = |offset| &snapshot.fields.iter().find(|f|f.offset==offset).unwrap().value;
            for (offset,value) in [(0x10,base+rva),(0x18,base+0x224b0),(0x28,handle),(0x38,base+0x22400),(0x40,u64::from(id as u32))] {
                assert_eq!(field(offset),&FieldValue::Scalar(value.to_le_bytes().to_vec()));
            }
            assert_eq!(field(0x20),&FieldValue::Reference(None));
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT; installed Func<MethodInfo> closure and PE"]
    fn installed_closed_delegate_preserves_target_and_method_identity() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var("ROOM_GIRL_ROOT")?);
        let bytes =
            std::fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let image = std::fs::read(root.join("GameAssembly.dll"))?;
        let meta = crate::Metadata::parse(&bytes)?;
        let types = RegisteredTypes::parse(&meta, &image)?;
        let metadata = RuntimeMetadata::default();
        let factory_class = RuntimeMetadata::describe(&types, 0x34e17d8)?;
        let UsageIdentity::Class { type_def: closure } =
            RuntimeMetadata::describe(&types, 0x349de98)?
        else {
            bail!("expected closure")
        };
        let target_slot = 0x349aca8;
        let target = metadata.resolve(&types, target_slot)?;
        let UsageIdentity::Method { method_def, .. } = target.identity else {
            bail!("expected MethodDef")
        };
        let method = types.method_definition(method_def)?;
        assert_eq!(method.owner, closure);
        let module = code::module_table(&types.pe, types.arch, method.image)?;
        let base = types.pe.image_base();
        let entry =
            base + u64::from(code::method_body(&types.pe, module, method.image, method.token)?.0);
        let mut objects = ManagedObjects::default();
        let mut vm = ImageRuntime::new(Default::default());
        let factory = objects.allocator_for(&mut vm, &types, factory_class, None)?;
        let func = vm.invoke(factory, &[])?.unwrap();
        let guard = vm.shared_runtime().lock()?.define_scalar_callback(
            0,
            false,
            Arc::new(|_, _| Ok(None)),
        )?;
        let closure_factory = objects.allocator(&mut vm, &types, closure, guard)?;
        let receiver = vm.invoke(closure_factory, &[])?.unwrap();
        let ctor = objects
            .link_delegate(
                &mut vm,
                &types,
                &metadata,
                base + 0x4c7790,
                0x34e17d8,
                0x34bfb08,
                target_slot,
            )?
            .context("delegate constructor")?;
        assert!(
            vm.invoke(ctor.clone(), &[func.clone(), Value::I32(0)])
                .is_err()
        );
        vm.invoke(ctor, &[func.clone(), receiver.clone()])?;
        let shared = vm.shared_runtime();
        let mut rt = shared.lock()?;
        rt.collect_garbage()?;
        let snap = objects.inspect(&rt, func.as_i32()?)?;
        let fields = |offset| {
            &snap
                .fields
                .iter()
                .find(|f| f.offset == offset)
                .unwrap()
                .value
        };
        assert_eq!(
            fields(16),
            &FieldValue::Scalar(entry.to_le_bytes().to_vec())
        );
        assert_eq!(
            fields(40),
            &FieldValue::Scalar(target.handle.to_le_bytes().to_vec())
        );
        let receiver_object = lock(&objects.store)?.instances[&receiver.as_i32()?]
            .root
            .object();
        assert_eq!(fields(32), &FieldValue::Reference(Some(receiver_object)));
        assert_eq!(fields(104), &FieldValue::Reference(None));
        Ok(())
    }
}
