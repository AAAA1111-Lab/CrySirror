// SPDX-License-Identifier: MPL-2.0
//! Il2CppReflectionType objects are interned per domain. Their _impl field
//! carries the domain's metadata handle, never an address in the host process.
use super::*;
use crate::{RuntimeMetadata, burst_delegate::{executable, helper_target}};

pub(crate) fn is_get_type(types: &RegisteredTypes, va: u64) -> bool {
    fn check(types: &RegisteredTypes, va: u64) -> Result<()> {
        let pe = &types.pe;
        ensure!(types.metadata.version() == 27 && types.arch == crate::code::Architecture::Amd64);
        let entry = u32::try_from(va.checked_sub(pe.image_base()).context("foreign entry")?)?;
        let glue = helper_target(pe, entry, &[0xe9])?;
        let reflect = helper_target(pe, glue, &[0x48,0x8b,0x09,0x48,0x83,0xc1,0x20,0xe9])?;
        ensure!(reflect == helper_target(pe, pe.export_rva("il2cpp_type_get_object")?, &[0xe9])?);
        let allocator = helper_target(pe,reflect+0xc5,&[0xe8])?;
        ensure!(crate::object_new::is_object_new(types, pe.image_base()+u64::from(allocator)));
        ensure!(executable(pe,reflect+0xca,7)? == [0x48,0x8b,0xf8,0x48,0x89,0x70,0x10]);
        Ok(())
    }
    check(types,va).is_ok()
}

/// Verified v29 Type.GetTypeFromHandle fast path for a registered, non-null
/// native type descriptor. Dynamic handles are not admitted by this path.
pub(crate) fn v29_type_from_registered_handle(
    types: &RegisteredTypes, entry: u32, index: u32,
) -> Result<u32> {
    ensure!(types.metadata.version()==29 && types.arch==crate::code::Architecture::Amd64);
    let pe = &types.pe;
    let body = |off,len| executable(pe,entry+off,len);
    let rel = |off,prefix:&[u8]| helper_target(pe,entry+off,prefix);
    ensure!(body(0,8)? == [0x40,0x53,0x48,0x83,0xec,0x20,0x80,0x3d]
        && body(0xc,6)? == [0,0x48,0x8b,0xd9,0x75,0x1f]
        && body(0x30,1)? == [1]
        && rel(6,&[0x80,0x3d])? == rel(0x2a,&[0xc6,0x05])?,
        "unverified v29 Type.GetTypeFromHandle metadata guard");
    let zero_slot = rel(0x12,&[0x48,0x8d,0x0d])?;
    let type_slot = rel(0x1e,&[0x48,0x8d,0x0d])?;
    for call in [0x19,0x25] {
        ensure!(crate::runtime_metadata::is_v29_initialize(types,pe.image_base()+u64::from(rel(call,&[0xe8])?)),
            "unverified Type.GetTypeFromHandle metadata helper");
    }
    let type_owner = types.metadata.named_type("mscorlib","System","Type")?;
    let intptr = types.metadata.named_type("mscorlib","System","IntPtr")?;
    ensure!(zero_slot==rel(0x31,&[0x48,0x8b,0x05])?
        && type_slot==rel(0x44,&[0x48,0x8b,0x0d])?
        && RuntimeMetadata::describe(types,zero_slot)?==(UsageIdentity::Class{type_def:intptr})
        && RuntimeMetadata::describe(types,type_slot)?==(UsageIdentity::Class{type_def:type_owner}),
        "unverified Type.GetTypeFromHandle registered owner");
    let intptr_layout=types.class_layout(intptr)?;
    let field=intptr_layout.static_field_at(0)?;
    ensure!(field.name=="Zero" && field.attributes&0x30==0x30
        && types.integral_qword(field)? && intptr_layout.cctor.is_none(),
        "Type.GetTypeFromHandle requires the verified zero-initialized readonly IntPtr.Zero");
    ensure!(body(0x38,12)? == [0x48,0x8b,0x88,0xb8,0,0,0,0x48,0x3b,0x19,0x74,0x2d]
        && body(0x4b,9)? == [0x83,0xb9,0xe0,0,0,0,0,0x75,5]
        && pe.image_base()+u64::from(rel(0x54,&[0xe8])?)==crate::class_init::helper_va(types)?
        && body(0x59,5)? == [0xb2,1,0x48,0x8b,0xcb]
        && body(0x63,9)? == [0x48,0x8d,0x48,0x20,0x48,0x83,0xc4,0x20,0x5b]
        && body(0x71,8)? == [0x33,0xc0,0x48,0x83,0xc4,0x20,0x5b,0xc3],
        "unverified v29 registered type conversion sequence");
    let canonicalizer = pe.export_rva("il2cpp_class_from_type")?;
    ensure!(rel(0x5e,&[0xe8])?==helper_target(pe,canonicalizer,&[0xb2,1,0xe9])?,
        "unexpected registered type canonicalizer");
    let reflector = rel(0x6c,&[0xe9])?;
    ensure!(reflector==helper_target(pe,pe.export_rva("il2cpp_type_get_object")?,&[0xe9])?
        && executable(pe,reflector+0x25,15)? == [0x84,0xc0,0x74,0x0b,0x48,0x8b,0x44,0x24,0x38,0x48,0x83,0xc4,0x20,0x5b,0xc3]
        && crate::object_new::is_object_new(types,pe.image_base()+u64::from(helper_target(pe,reflector+0x3b,&[0xe8])?))
        && executable(pe,reflector+0x48,5)?==[0x48,0x89,0x58,0x10,0xe8],
        "unexpected v29 reflection object factory");
    let UsageIdentity::Class{type_def}=types.class_identity(index)? else {
        bail!("unsupported constructed reflection type handle")
    };
    let canonical=types.metadata.definition_byval(type_def)?;
    ensure!(types.metadata.type_generic_arity(type_def)?==0
        && types.table.get(index as usize)==types.table.get(canonical as usize)
        && types.table.get(index as usize).is_some_and(|address|address!=0),
        "reflection type handle is not the canonical registered class");
    Ok(canonical)
}

pub(crate) fn v29_runtime_type_cast_failure(
    types:&RegisteredTypes, slot:u32, owner:u32, throw:u32,
) -> Result<bool> {
    if types.metadata.version()!=29 || types.arch!=crate::code::Architecture::Amd64
        || owner!=types.metadata.named_type("mscorlib","System","RuntimeType")? {
        return Ok(false)
    }
    if RuntimeMetadata::describe(types,slot)?!=(UsageIdentity::Class{type_def:owner}) {
        return Ok(false)
    }
    let pe=&types.pe;
    let helper=helper_target(pe,throw,&[0x49,0x8b,0xc8,0xe8])?;
    ensure!(executable(pe,throw+8,1)?==[0xcc]
        && executable(pe,helper,0x13)?==[0x48,0x83,0xec,0x48,0x4c,0x8b,0xc2,0x48,0x8b,0x11,
            0x48,0x8b,0x52,0x40,0x48,0x8d,0x4c,0x24,0x20]
        && executable(pe,helper+0x2b,5)?==[0x33,0xd2,0x48,0x8b,0xc8]
        && executable(pe,helper+0x35,1)?==[0xcc],
        "unverified v29 RuntimeType cast exception path");
    let raise=helper_target(pe,helper+0x30,&[0xe8])?;
    let raiser=helper_target(pe,raise+0x1c,&[0xe8])?;
    let api=pe.export_rva("il2cpp_raise_exception")?;
    ensure!(raiser==helper_target(pe,api,&[0x48,0x83,0xec,0x28,0x33,0xd2,0xe8])?
        && executable(pe,raise+0x21,1)?==[0xcc],
        "unverified v29 RuntimeType cast raiser");
    Ok(true)
}

pub(crate) struct BurstMethodLookup {
    reflected_type: u32,
    descriptor: u32,
    method: u32,
    literal: u32,
    pub(crate) result: u32,
}

/// The actual v29 Burst bootstrap asks for one exact, declared non-public
/// static name with no binder/type/modifier override. Validate both sides of
/// that ABI before admitting this subset of reflection; not a general binder.
pub(crate) fn v29_burst_method_lookup(
    types:&RegisteredTypes, call:u32, receiver:u32, name:u32, slot:usize,
) -> Result<Option<BurstMethodLookup>> {
    let meta=&types.metadata;
    if meta.version()!=29 || types.arch!=crate::code::Architecture::Amd64
        || receiver!=meta.named_type("mscorlib","System","RuntimeType")?
        || name!=meta.named_type("mscorlib","System","String")? {return Ok(None)}
    let pe=&types.pe;
    let (target,descriptor)=meta.by_value_type_index("Unity.Burst","Unity.Burst","BurstCompiler")?;
    let mut ctor=None;
    for i in meta.owner_methods(target)? {
        let m=types.method_definition(i as u32)?;
        if m.name==".cctor" && m.parameters.is_empty() && m.flags&0x10!=0 {
            ensure!(ctor.replace(m.token).is_none(),"duplicate Burst initializer");
        }
    }
    let burst=crate::code::module_table(pe,types.arch,"Unity.Burst")?;
    let (entry,body)=crate::code::method_body(pe,burst,"Unity.Burst",ctor.context("missing Burst initializer")?)?;
    if call.checked_sub(entry).is_none_or(|pc|pc as usize>=body.len()) {return Ok(None)}
    let virtual_def=types.method_definition(meta.virtual_method(receiver,slot)?)?;
    let (_, method_info)=meta.by_value_type_index("mscorlib","System.Reflection","MethodInfo")?;
    ensure!(virtual_def.owner==receiver && virtual_def.name=="GetMethodImpl"
        && virtual_def.flags&0x450==0x40 && virtual_def.parameters.len()==6
        && virtual_def.class_arity==0 && virtual_def.method_arity==0
        && virtual_def.return_type==method_info,"unexpected registered v29 reflection virtual slot");
    let vtable=helper_target(pe,pe.export_rva("il2cpp_object_get_virtual_method")?,&[0xe9])?;
    ensure!(executable(pe,vtable+0x39,18)?==[0x0f,0xb7,0x4b,0x50,0x49,0x8b,3,0x48,0x83,0xc1,0x14,
        0x48,0x03,0xc9,0x4c,0x8b,0x04,0xc8],"unrecognized v29 reflection vtable ABI");
    let corlib=crate::code::module_table(pe,types.arch,"mscorlib")?;
    let (impl_rva,_) = crate::code::method_body(pe,corlib,"mscorlib",virtual_def.token)?;
    ensure!(executable(pe,impl_rva+0x37,9)?==[0x45,0x8b,0xc8,0x41,0xb8,0xff,0xff,0xff,0xff],
        "unverified v29 GetMethodImpl generic count");
    let common=helper_target(pe,impl_rva+0x40,&[0xe8])?;
    let candidates=helper_target(pe,common+0xbd,&[0xe8])?;
    ensure!(executable(pe,common+0xd5,8)?==[0x8b,0x44,0x24,0x60,0x85,0xc0,0x0f,0x84]
        && executable(pe,common+0x12f,5)?==[0x83,0xf8,1,0x0f,0x84],
        "unverified v29 reflection empty/unique cases");
    let methods=helper_target(pe,candidates+0xef,&[0xe8])?;
    let factory=helper_target(pe,methods+0x1ad,&[0xe8])?;
    ensure!(factory==helper_target(pe,pe.export_rva("il2cpp_method_get_object")?,&[0xe9])?
        && executable(pe,factory+0xe8,4)?==[0x48,0x89,0x58,0x10]
        && executable(pe,factory+0x120,7)?==[0x48,0x8d,0x56,0x20,0x48,0x89,2],
        "unverified v29 RuntimeMethodInfo mhandle/reftype writes");
    let name_slot=helper_target(pe,call.checked_sub(16).context("reflection name address")?,&[0x48,0x8b,0x15])?;
    let UsageIdentity::StringLiteral{index:literal}=RuntimeMetadata::describe(types,name_slot)? else {
        bail!("reflection name is not a verified literal")
    };
    let text=meta.string_literal(literal)?;
    ensure!(!text.is_empty() && !text.contains(['*','\0']) && !text.starts_with('.'),
        "unsupported v29 reflection name");
    let mut selected=None;
    for i in meta.owner_methods(target)? {
        let def=types.method_definition(i as u32)?;
        // No inherited static methods without FlattenHierarchy. Restrict
        // this implementation to the one declared, ordinary private target.
        if def.name==text && def.flags&0x10!=0 && def.flags&7!=6 {
            ensure!(def.flags&0x17==0x11 && def.flags&0x440==0
                && def.class_arity==0 && def.method_arity==0
                && selected.replace(i as u32).is_none(),"unsupported v29 reflection overload");
        }
    }
    let method=selected.context("no unique original private static reflection method")?;
    let result=meta.named_type("mscorlib","System.Reflection","RuntimeMethodInfo")?;
    Ok(Some(BurstMethodLookup{reflected_type:receiver,descriptor,method,literal,result}))
}

impl ManagedObjects {
    pub(crate) fn link_v29_disabled_ilpp(
        &mut self, vm:&mut ImageRuntime, types:&RegisteredTypes,
        fake_owner:u32, method_info_type:u32, constructor:MethodHandle, reflect:MethodHandle,
        hook:MethodHandle, invoke_hook:MethodHandle, read_options:MethodHandle, read_enabled:MethodHandle,
    )->Result<MethodHandle>{
        let shape=Arc::new(Shape::read(types,fake_owner)?);
        ensure!(types.metadata.version()==29 && shape.references==1 && shape.payload==8,
            "unsupported v29 FakeDelegate layout");
        let method_slot=shape.fields.iter().find(|s|s.owner==fake_owner && s.offset==16)
            .and_then(|s|s.reference).context("untraced v29 FakeDelegate method")?;
        let store=self.store.clone();
        let shared=vm.shared_runtime();
        let mut rt=shared.lock()?;
        self.bind_domain(rt.heap.id(),types)?;
        Ok(rt.define_scalar_callback(0,false,Arc::new(move |rt,_|{
            let read=|rt:&mut Runtime,method:&MethodHandle,args:&[Value]|->clr::Result<i32>{
                rt.invoke_preserving_exception(method.clone(),args)?
                    .ok_or_else(||clr::Error::Host("missing registered ILPP result".into()))?.as_i32()
            };
            let notify=read(rt,&hook,&[])?;
            if notify!=0 {rt.invoke_preserving_exception(invoke_hook.clone(),&[Value::I32(notify)])?;}
            let method=read(rt,&reflect,&[])?;
            let reference={
                let st=lock(&store)?;
                st.instances.get(&method).filter(|m|m.shape.assignable.contains(&UsageIdentity::Class{type_def:method_info_type})
                    && st.heap_id==Some(rt.heap.id())).map(|m|m.root.object())
                    .ok_or_else(||clr::Error::Managed{type_name:"System.InvalidCastException".into(),message:"ILPP reflected method".into(),stack_trace:Vec::new()})?
            };
            let ticket=allocate(rt,&store,&shape,Some(&constructor))?;
            let operation=(||{
                {
                    let st=lock(&store)?;
                    let Some(instance)=st.instances.get(&ticket) else{return Err(clr::Error::Host("missing FakeDelegate ticket".into()))};
                    let ObjectData::Array{elements,..}=rt.heap.get_mut(instance.root.object())? else {
                        return Err(clr::Error::Host("untraced FakeDelegate".into()))
                    };
                    elements.set(method_slot,Value::Object(reference))?;
                }
                let options=read(rt,&read_options,&[])?;
                if options==0{ return Err(clr::Error::Managed{type_name:"System.NullReferenceException".into(),message:"BurstCompiler.Options".into(),stack_trace:Vec::new()}); }
                if read(rt,&read_enabled,&[Value::I32(options)])?!=0 {
                    return Err(clr::Error::Unsupported("native v29 Burst compiler is not connected".into()))
                }
                // Checked in the original Compile body: with isILPP set,
                // disabled Options reaches IntPtr.Zero without a native call.
                Ok(None)
            })();
            // The private FakeDelegate is not passed to managed callbacks or
            // retained by the original disabled route. Its ticket cannot
            // escape, so remove the transient root and accounting charge.
            {
                let mut st=lock(&store)?;
                let instance=st.instances.remove(&ticket).ok_or_else(||clr::Error::Host("lost FakeDelegate ticket".into()))?;
                st.tickets.remove(&instance.root.object());
                st.bytes-=shape.charge;
            }
            operation
        }))?)
    }

    pub(crate) fn link_v29_reflected_method_handle(
        &mut self, vm:&mut ImageRuntime, types:&RegisteredTypes, method_def:u32,
        owner_type:MethodHandle, method_initializer:MethodHandle,
    )->Result<MethodHandle>{
        let method=types.method_definition(method_def)?;
        ensure!(types.metadata.version()==29 && method.class_arity==0 && method.method_arity==0
            && method.flags&0x10!=0,"unsupported v29 closed RuntimeMethodHandle");
        let index=types.metadata.definition_byval(method.owner)?;
        let runtime_type=types.metadata.named_type("mscorlib","System","RuntimeType")?;
        let result=types.metadata.named_type("mscorlib","System.Reflection","RuntimeMethodInfo")?;
        let (shape,reflected)=v29_method_shape(types,result)?;
        let metadata=vm.metadata.clone();
        let registration=types.registration_id.clone();
        let store=self.store.clone();
        let identity=UsageIdentity::Method{method_def,class_arguments:vec![],method_arguments:vec![]};
        let shared=vm.shared_runtime();
        let mut rt=shared.lock()?;
        self.bind_domain(rt.heap.id(),types)?;
        Ok(rt.define_scalar_callback(0,true,Arc::new(move |rt,_|{
            let owner=rt.invoke_preserving_exception(owner_type.clone(),&[])?.ok_or_else(||clr::Error::Host("missing declaring RuntimeType".into()))?.as_i32()?;
            let key=(method_def,owner);
            let reflected_type={
                let st=lock(&store)?;
                let object=st.instances.get(&owner).filter(|o|o.shape.owner==runtime_type
                    && st.heap_id==Some(rt.heap.id()) && st.reflection_types.get(&index)==Some(&owner))
                    .ok_or_else(||clr::Error::Unsupported("unverified declaring RuntimeType for v29 RuntimeMethodHandle".into()))?;
                if let Some(&id)=st.reflection_methods.get(&key){return Ok(Some(Value::I32(id)))}
                object.root.object()
            };
            let handle=metadata.intern_context_method(&registration,&identity).map_err(|e|clr::Error::Host(e.to_string()))?;
            let id=v29_method_object(rt,&store,&shape,reflected,&method_initializer,key,reflected_type,handle)?;
            Ok(Some(Value::I32(id)))
        }))?)
    }

    pub(crate) fn link_v29_burst_method_lookup(
        &mut self, vm:&mut ImageRuntime, types:&RegisteredTypes, plan:BurstMethodLookup,
        initializer:MethodHandle,
    ) -> Result<MethodHandle> {
        let (shape,reflected)=v29_method_shape(types,plan.result)?;
        let identity=UsageIdentity::Method{method_def:plan.method,class_arguments:vec![],method_arguments:vec![]};
        let registration=types.registration_id.clone();
        let metadata=vm.metadata.clone();
        let store=self.store.clone();
        let shared=vm.shared_runtime();
        let mut runtime=shared.lock()?;
        self.bind_domain(runtime.heap.id(),types)?;
        Ok(runtime.define_scalar_callback(2,true,Arc::new(move |rt,args| {
            let receiver=args[0].as_i32()?;
            let name=args[1].as_i32()?;
            let key=(plan.method,receiver);
            let receiver_root={
                let st=lock(&store)?;
                let ob=st.instances.get(&receiver).filter(|o|o.shape.owner==plan.reflected_type
                    && st.heap_id==Some(rt.heap.id()) && st.reflection_types.get(&plan.descriptor)==Some(&receiver))
                    .ok_or_else(||clr::Error::Unsupported("unverified v29 reflected type for Burst name lookup".into()))?;
                if st.literal_indices.get(&plan.literal)!=Some(&name) || !st.literals.contains_key(&name){
                    return Err(clr::Error::Unsupported("unverified v29 reflection name".into()));
                }
                if let Some(&id)=st.reflection_methods.get(&key){return Ok(Some(Value::I32(id)))}
                ob.root.object()
            };
            let method=metadata.intern_context_method(&registration,&identity).map_err(|e|clr::Error::Host(e.to_string()))?;
            let id=v29_method_object(rt,&store,&shape,reflected,&initializer,key,receiver_root,method)?;
            Ok(Some(Value::I32(id)))
        }))?)
    }

    pub(crate) fn object_get_type(&mut self, vm:&mut ImageRuntime, types:&RegisteredTypes, initializer:MethodHandle, from_handle:Option<u32>) -> Result<MethodHandle> {
        let shape=runtime_type_shape(types)?;
        let definitions=(0..if from_handle.is_none(){types.metadata.type_count()}else{0}).map(|i| {
            let def=i as u32;
            Ok((types.metadata.type_generic_arity(def)?==0).then_some(types.metadata.definition_byval(def)?))
        }).collect::<Result<Vec<_>>>()?;
        let cache=vm.metadata.clone();
        let registration=types.registration_id.clone();
        let store=self.store.clone();
        let shared=vm.shared_runtime();
        let mut rt=shared.lock()?;
        self.bind_domain(rt.heap.id(),types)?;
        Ok(rt.define_scalar_callback(usize::from(from_handle.is_none()),true,Arc::new(move |rt,args| {
            let index=if let Some(index)=from_handle {index} else {
            let receiver=args[0].as_i32()?;
            if receiver==0 {return Err(clr::Error::Managed{type_name:"System.NullReferenceException".into(),message:"null GetType receiver".into(),stack_trace:Vec::new()})}
            {
                let st=lock(&store)?;
                let obj=st.instances.get(&receiver).filter(|_|st.heap_id==Some(rt.heap.id())).ok_or_else(||clr::Error::Unsupported("GetType on a non-instance IL2CPP representation".into()))?;
                definitions.get(obj.shape.owner as usize).copied().flatten().ok_or_else(||clr::Error::Unsupported("GetType requires a closed type descriptor".into()))?
            }};
            let id=type_object(rt,&store,&shape,&initializer,&cache,&registration,index)?;
            Ok(Some(Value::I32(id)))
        }))?)
    }
}

fn v29_method_shape(types:&RegisteredTypes,result:u32)->Result<(Arc<Shape>,usize)> {
    let shape=Arc::new(Shape::read(types,result)?);
    let layout=types.class_layout(result)?;
    let field=|name,offset| layout.fields.iter().find(|f| f.name==name && f.type_modifiers==0
        && f.storage==(FieldStorage::Instance{offset}) && f.width==Some(8));
    let handle=field("mhandle",0x10).context("missing RuntimeMethodInfo.mhandle")?;
    let type_def=types.metadata.named_type("mscorlib","System","Type")?;
    ensure!(handle.type_tag==0x18 && types.integral_qword(handle)?
        && field("name",0x18).is_some_and(|f|f.type_tag==0x0e)
        && field("reftype",0x20).is_some_and(|f|f.type_tag==0x12
            && types.class_definition(f.type_index).ok()==Some(type_def)),
        "unexpected v29 RuntimeMethodInfo shape");
    let reflected=shape.fields.iter().find(|s|s.offset==0x20 && s.owner==result)
        .and_then(|field|field.reference).context("untraced RuntimeMethodInfo reflected type")?;
    Ok((shape,reflected))
}

fn v29_method_object(
    rt:&mut Runtime,store:&Mutex<Store>,shape:&Arc<Shape>,reflected:usize,initializer:&MethodHandle,
    key:(u32,i32),receiver:clr::ObjectRef,method:u64,
)->clr::Result<i32>{
    let id=allocate(rt,store,shape,Some(initializer))?;
    let mut st=lock(store)?;
    if let Some(&existing)=st.reflection_methods.get(&key){return Ok(existing)}
    st.reflection_methods.try_reserve(1).map_err(limit)?;
    let ob=st.instances.get_mut(&id).ok_or_else(||clr::Error::Host("unpublished RuntimeMethodInfo".into()))?;
    let ObjectData::Array{elements,..}=rt.heap.get_mut(ob.root.object())? else {
        return Err(clr::Error::Host("missing RuntimeMethodInfo reference backing".into()))
    };
    elements.set(reflected,Value::Object(receiver))?;
    ob.bytes[..8].copy_from_slice(&method.to_le_bytes());
    st.reflection_methods.insert(key,id);
    Ok(id)
}

pub(super) type TypeFactory = dyn Fn(&mut Runtime,u32) -> clr::Result<clr::ObjectRef> + Send + Sync;

fn runtime_type_shape(types: &RegisteredTypes) -> Result<Arc<Shape>> {
    let runtime_type = types.metadata.named_type("mscorlib","System","RuntimeType")?;
    let base = types.metadata.named_type("mscorlib","System","Type")?;
    let handle_class = types.metadata.named_type("mscorlib","System","RuntimeTypeHandle")?;
    let shape = Arc::new(Shape::read(types,runtime_type)?);
        let layout = types.class_layout(base)?;
        let implementation = layout.fields.iter().find(|f| f.name=="_impl" && f.width==Some(8)
            && f.storage==(FieldStorage::Instance{offset:16}) && types.class_definition(f.type_index).ok()==Some(handle_class))
            .context("invalid reflection type handle field")?;
        if types.metadata.version()==29 {
            let handle = types.class_layout(handle_class)?;
            let mut fields=handle.fields.iter().filter(|f| matches!(f.storage,FieldStorage::Instance{..}));
            let value=fields.next().context("missing RuntimeTypeHandle value")?;
            ensure!(implementation.type_modifiers==0 && implementation.type_tag==0x11 && fields.next().is_none()
                && handle.instance_size==24 && value.name=="value" && value.storage==(FieldStorage::Instance{offset:16})
                && value.type_tag==0x18 && types.integral_qword(value)?,
                "unsupported v29 RuntimeTypeHandle payload");
        }
    Ok(shape)
}

impl ManagedObjects {
    pub(super) fn runtime_type_factory(
        &self, vm:&ImageRuntime, types:&RegisteredTypes, initializer:MethodHandle,
    ) -> Result<Arc<TypeFactory>> {
        let shape=runtime_type_shape(types)?;
        let cache=vm.metadata.clone();
        let registration=types.registration_id.clone();
        let store=self.store.clone();
        self.bind_domain(vm.shared_runtime().lock()?.heap.id(),types)?;
        Ok(Arc::new(move |rt,index| {
            let id=type_object(rt,&store,&shape,&initializer,&cache,&registration,index)?;
            lock(&store)?.instances.get(&id).map(|row|row.root.object())
                .ok_or_else(||clr::Error::Host("unpublished reflected RuntimeType".into()))
        }))
    }
}

fn type_object(rt:&mut Runtime, store:&Mutex<Store>, shape:&Arc<Shape>, guard:&MethodHandle, metadata:&RuntimeMetadata, registration:&Arc<()>, index:u32) -> clr::Result<i32> {
    if let Some(&id)=lock(store)?.reflection_types.get(&index){return Ok(id)}
    let id=allocate(rt,store,shape,Some(guard))?;
    let mut st=lock(store)?;
    // The class initializer may already have requested the very same type.
    if let Some(&existing)=st.reflection_types.get(&index){return Ok(existing)}
    st.reflection_types.try_reserve(1).map_err(limit)?;
    let handle=metadata.intern_type(registration,index).map_err(|e|clr::Error::Host(e.to_string()))?;
    let obj=st.instances.get_mut(&id).ok_or_else(||clr::Error::Host("unpublished reflection object".into()))?;
    obj.bytes[..8].copy_from_slice(&handle.to_le_bytes());
    st.reflection_types.insert(index,id);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires SAMABAKE_ROOT; actual closed v29 RuntimeMethodHandle"]
    fn v29_method_handle_interns_reflection_for_exact_declaring_type_across_gc()->Result<()>{
        let root=std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let image=std::fs::read(root.join("GameAssembly.dll"))?;
        let mut bytes=std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let d=crate::metadata::player_directory::read(&mut bytes,&image)?.context("installed v29 data")?;
        let m=d.metadata(&bytes)?;
        let types=RegisteredTypes::parse(&m,&image)?;
        let UsageIdentity::Method{method_def,..}=RuntimeMetadata::describe(&types,0x41a8cb0)?
            else {bail!("installed ILPP method handle")};
        let method=types.method_definition(method_def)?;
        let nominal=m.definition_byval(method.owner)?;
        let mut vm=ImageRuntime::new(Default::default());
        let mut objects=ManagedObjects::default();
        let guard=vm.shared_runtime().lock()?.define_scalar_action(||Ok(()))?;
        let correct=objects.object_get_type(&mut vm,&types,guard.clone(),Some(nominal))?;
        let unrelated=m.by_value_type_index("mscorlib","System","String")?.1;
        let wrong=objects.object_get_type(&mut vm,&types,guard.clone(),Some(unrelated))?;
        let factory=objects.link_v29_reflected_method_handle(&mut vm,&types,method_def,correct.clone(),guard.clone())?;
        let mismatched=objects.link_v29_reflected_method_handle(&mut vm,&types,method_def,wrong,guard)?;
        assert!(vm.invoke(mismatched,&[]).is_err());
        let id=vm.invoke(factory.clone(),&[])?.context("original MethodInfo")?.as_i32()?;
        let ty=vm.invoke(correct,&[])?.context("original declaring Type")?.as_i32()?;
        vm.shared_runtime().lock()?.collect_garbage()?;
        assert_eq!(vm.invoke(factory.clone(),&[])?,Some(Value::I32(id)));
        let instance_budget={
            let owners=lock(&objects.store)?;
            assert_eq!(owners.reflection_methods.get(&(method_def,ty)),Some(&id));
            assert_eq!(owners.reflection_methods.len(),1);
            assert_ne!(u64::from_le_bytes(owners.instances[&id].bytes[..8].try_into()?),0);
            (owners.instances.len(),owners.tickets.len(),owners.bytes)
        };
        use std::sync::atomic::{AtomicI32,Ordering};
        let mode=Arc::new(AtomicI32::new(0));
        let seen=Arc::new(AtomicI32::new(0));
        let shared=vm.shared_runtime();
        let (constructor,hook,invoke,options,enabled)={
            let mut rt=shared.lock()?;
            let count=seen.clone();
            let value=mode.clone();
            (
                rt.define_scalar_action(||Ok(()))?,
                rt.define_scalar_callback(0,true,Arc::new(|_,_|Ok(Some(Value::I32(4)))))?,
                rt.define_scalar_callback(1,false,Arc::new(move|_,a|{
                    if a[0].as_i32()?!=4{return Err(clr::Error::Host("incorrect optional callback receiver".into()))}
                    count.fetch_add(1,Ordering::Relaxed);Ok(None)
                }))?,
                rt.define_scalar_callback(0,true,Arc::new(|_,_|Ok(Some(Value::I32(9)))))?,
                rt.define_scalar_callback(1,true,Arc::new(move|_,a|{
                    if a[0].as_i32()?!=9{return Err(clr::Error::Host("incorrect registered options receiver".into()))}
                    Ok(Some(Value::I32(value.load(Ordering::Relaxed))))
                }))?,
            )
        };
        let UsageIdentity::Class{type_def:fake}=RuntimeMetadata::describe(&types,0x41a6610)?
            else{bail!("missing FakeDelegate")};
        let method_info=m.named_type("mscorlib","System.Reflection","MethodInfo")?;
        let compiled=objects.link_v29_disabled_ilpp(&mut vm,&types,fake,method_info,constructor,factory,hook,invoke,options,enabled)?;
        for i in 0..129{
            mode.store(i%2,Ordering::Relaxed);
            if i%2==0 {assert_eq!(vm.invoke(compiled.clone(),&[])?,None);}
            else {assert!(vm.invoke(compiled.clone(),&[]).is_err());}
            if i%7==0{vm.shared_runtime().lock()?.collect_garbage()?;}
            let current=lock(&objects.store)?;
            assert_eq!((current.instances.len(),current.tickets.len(),current.bytes),instance_budget);
        }
        assert_eq!(seen.load(Ordering::Relaxed),129);
        Ok(())
    }

    #[test]
    #[ignore = "requires SAMABAKE_ROOT; checks registered PE bytes and portable reflection factory"]
    fn installed_v29_burst_type_handle_builds_one_reflection_identity() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let image = std::fs::read(root.join("GameAssembly.dll"))?;
        let mut bytes = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let dir = crate::metadata::player_directory::read(&mut bytes,&image)?.context("installed v29 metadata")?;
        let meta = dir.metadata(&bytes)?;
        let types = RegisteredTypes::parse(&meta,&image)?;
        let UsageIdentity::Type{type_index}=RuntimeMetadata::describe(&types,0x41a65e0)? else {
            bail!("original BurstCompiler argument is not a type descriptor");
        };
        let expected=meta.by_value_type_index("Unity.Burst","Unity.Burst","BurstCompiler")?.1;
        let idx=v29_type_from_registered_handle(&types,0x26b1f70,type_index)?;
        assert_eq!(idx,expected);
        assert!(v29_type_from_registered_handle(&types,0x26b1f71,type_index).is_err());
        assert!(v29_type_from_registered_handle(&types,0x26b1f70,u32::MAX).is_err());
        let type_idx=meta.by_value_type_index("mscorlib","System","Type")?.1;
        assert_eq!(v29_type_from_registered_handle(&types,0x26b1f70,type_idx)?,type_idx);
        let (typed_ref, typed_ref_idx)=meta.by_value_type_index("mscorlib","System","TypedReference")?;
        assert_eq!(RuntimeMetadata::describe(&types,0x417a598)?,UsageIdentity::Type{type_index:typed_ref_idx});
        assert_eq!(types.class_identity(typed_ref_idx)?,UsageIdentity::Class{type_def:typed_ref});
        assert_eq!(v29_type_from_registered_handle(&types,0x26b1f70,typed_ref_idx)?,typed_ref_idx);
        assert!(types.class_definition(typed_ref_idx).is_err());
        let runtime_type=meta.named_type("mscorlib","System","RuntimeType")?;
        for reject in (0x26e68a4..0x26e6910).step_by(9) {
            assert!(v29_runtime_type_cast_failure(&types,0x417d330,runtime_type,reject)?);
        }
        assert!(!v29_runtime_type_cast_failure(&types,0x4199620,runtime_type,0x26e68a4)?);
        assert!(v29_runtime_type_cast_failure(&types,0x417d330,runtime_type,0x26e68a5).is_err());
        let mut objects=ManagedObjects::default();
        let mut vm=ImageRuntime::new(Default::default());
        let guard=vm.shared_runtime().lock()?.define_scalar_callback(0,false,Arc::new(|_,_|Ok(None)))?;
        let burst=objects.object_get_type(&mut vm,&types,guard.clone(),Some(idx))?;
        let type_lookup=objects.object_get_type(&mut vm,&types,guard.clone(),Some(type_idx))?;
        let typed_ref_lookup=objects.object_get_type(&mut vm,&types,guard,Some(typed_ref_idx))?;
        let id=vm.invoke(burst.clone(),&[])?.context("first reflection object")?.as_i32()?;
        vm.shared_runtime().lock()?.collect_garbage()?;
        let same=vm.invoke(burst,&[])?.context("cached reflection object")?.as_i32()?;
        let other=vm.invoke(type_lookup,&[])?.context("distinct reflection object")?.as_i32()?;
        let other_typed_ref=vm.invoke(typed_ref_lookup,&[])?.context("TypedReference reflection object")?.as_i32()?;
        assert_eq!(id,same);
        assert_ne!(id,other);
        assert_ne!(id,other_typed_ref);
        assert_ne!(other,other_typed_ref);
        let handle=vm.metadata.intern_type(&types.registration_id,idx)?;
        let shared=vm.shared_runtime();
        let rt=shared.lock()?;
        let snap=objects.inspect(&rt,id)?;
        let impl_handle=snap.fields.iter().find(|f| f.offset==0x10).context("RuntimeType._impl storage")?;
        assert_eq!(impl_handle.value,FieldValue::Scalar(handle.to_le_bytes().to_vec()));
        Ok(())
    }

    #[test]
    #[ignore = "requires SAMABAKE_ROOT; actual v29 reflected MethodDef and object layout"]
    fn installed_v29_burst_lookup_returns_real_rooted_method_info() -> Result<()> {
        let root=std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let image=std::fs::read(root.join("GameAssembly.dll"))?;
        let mut bytes=std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let dir=crate::metadata::player_directory::read(&mut bytes,&image)?.context("installed v29 metadata")?;
        let meta=dir.metadata(&bytes)?;
        let types=RegisteredTypes::parse(&meta,&image)?;
        let runtime_type=meta.named_type("mscorlib","System","RuntimeType")?;
        let string=meta.named_type("mscorlib","System","String")?;
        let plan=v29_burst_method_lookup(&types,0x2e20e17,runtime_type,string,98)?.context("verified v29 Burst lookup")?;
        let method=types.method_definition(plan.method)?;
        assert_eq!((method.name,method.token),("DummyMethod",0x0600000f));
        assert!(v29_burst_method_lookup(&types,0x2e20e17,runtime_type,string,97).is_err());
        assert!(v29_burst_method_lookup(&types,0x2e20e17,string,string,98)?.is_none());
        let mut objects=ManagedObjects::default();
        let mut vm=ImageRuntime::new(Default::default());
        let guard=vm.shared_runtime().lock()?.define_scalar_callback(0,false,Arc::new(|_,_|Ok(None)))?;
        let ret=objects.object_get_type(&mut vm,&types,guard.clone(),Some(plan.descriptor))?;
        let (lit,_) = objects.literal(&mut vm,&types,0x41a65d8,plan.literal,true)?;
        let reflected=vm.invoke(ret,&[])?.context("RuntimeType result")?;
        let name=vm.invoke(lit,&[])?.context("Burst literal result")?;
        let method_def=plan.method;
        let lookup=objects.link_v29_burst_method_lookup(&mut vm,&types,plan,guard)?;
        assert!(vm.invoke(lookup.clone(),&[reflected.clone(),Value::I32(0)]).is_err());
        let args=[reflected.clone(),name];
        let m=vm.invoke(lookup.clone(),&args)?.context("RuntimeMethodInfo result")?;
        vm.shared_runtime().lock()?.collect_garbage()?;
        assert_eq!(vm.invoke(lookup,&args)?.context("cached RuntimeMethodInfo")?.as_i32()?,m.as_i32()?);
        let shared=vm.shared_runtime();
        let rt=shared.lock()?;
        let view=objects.inspect(&rt,m.as_i32()?)?;
        let ref_object=lock(&objects.store)?.instances[&reflected.as_i32()?].root.object();
        let field=|offset| &view.fields.iter().find(|f|f.offset==offset).unwrap().value;
        let FieldValue::Scalar(handle)=field(0x10) else{bail!("missing MethodInfo identity")};
        let handle=u64::from_le_bytes(handle.as_slice().try_into()?);
        assert_eq!(vm.metadata.lookup(handle)?.identity,
            UsageIdentity::Method{method_def,class_arguments:vec![],method_arguments:vec![]});
        assert_eq!(field(0x18),&FieldValue::Reference(None));
        assert_eq!(field(0x20),&FieldValue::Reference(Some(ref_object)));
        Ok(())
    }
}
