// SPDX-License-Identifier: MPL-2.0
//! The reference-shared corlib List<T> allocates its own empty T[] in the
//! closed class initializer. Each default instance starts with that same array.
use super::*;
use crate::{RuntimeMetadata, array_empty::{ContextTable,open_argument,shared_reference_method}, burst_delegate::{check_generic_target,executable,generic_table,helper_target},class_statics::Initializer,code};

/// Only the original v29 URP display list is admitted by this extension.
pub(super) fn is_original_v29_display_list(
    types: &RegisteredTypes, owner: u32, arguments: &[u32],
) -> Result<bool> {
    if types.metadata.version() != 29 || types.arch != code::Architecture::Amd64 {
        return Ok(false);
    }
    let m = &types.metadata;
    let (image, namespace, name, _) = m.layout_owner(owner)?;
    if (image, namespace, name) != ("mscorlib.dll", "System.Collections.Generic", "List`1") {
        return Ok(false);
    }
    let Ok((display, element)) =
        m.by_value_type_index("UnityEngine.XRModule", "UnityEngine.XR", "XRDisplaySubsystem")
    else { return Ok(false); };
    if arguments != [element] {
        return Ok(false);
    }
    ensure!(
        m.runtime_class_token(display)? == 0x02000011
            && m.runtime_class_token(owner)? == 0x02000613
            && RuntimeMetadata::describe(types, 0x41740b0)? ==
                (UsageIdentity::GenericClass { type_def: owner, arguments: vec![element] }),
        "unverified v29 XR display list metadata"
    );
    Ok(true)
}

fn field(types:&RegisteredTypes, owner:u32,arg:u32,statics:bool) -> Result<ReferenceField>{
    let parameter=(0x13,types.metadata.sole_generic_parameter(owner,false)?);
    let name=if statics {if types.metadata.version()==29 {"s_emptyArray"} else {"_emptyArray"}} else {"_items"};
    let mut key=None;
    for i in types.metadata.layout_owner(owner)?.3 {
        let (n,ty,token)=types.metadata.layout_field(i)?;
        if n!=name {continue}
        open_argument(types,ty,None,parameter)?;
        let ( _,bits)=crate::types::type_row(&types.pe,types.table,ty)?;
        ensure!((bits&0x10!=0)==statics && key.replace(token).is_none(),"invalid list field");
    }
    let class=UsageIdentity::GenericClass{type_def:owner,arguments:vec![arg]};
    Ok(ReferenceField{receiver:(!statics).then_some(class),class_argument:Some(arg),key:(owner,key.context("missing list array field")?),target:FieldTarget{nominal:UsageIdentity::VectorClass{element:arg},array_element:Some((arg,ref_identity(types,arg)?,true))}})
}

impl ManagedObjects{
    pub(crate) fn list_initializer(&mut self,vm:&mut ImageRuntime,types:&RegisteredTypes,owner:u32,args:&[u32])->Result<Option<MethodHandle>>{
        let v29=is_original_v29_display_list(types,owner,args)?;
        if (types.metadata.version()!=27 && !v29) || types.arch!=code::Architecture::Amd64 || owner!=types.metadata.named_type("mscorlib","System.Collections.Generic","List`1")? {return Ok(None)}
        let [arg]=*args else {bail!("invalid List arity")};
        let class=UsageIdentity::GenericClass{type_def:owner,arguments:vec![arg]};
        if let Some(m)=self.list_initializers.get(&class){return Ok(Some(m.clone()))}
        let module=code::module_table(&types.pe,types.arch,"mscorlib.dll")?;
        let generic=generic_table(&types.metadata,types,module)?;
        let ctor=types.metadata.class_initializer_index(owner)?.context("missing list initializer")?;
        let entry=shared_reference_method(types,generic,ctor,arg)?;
        let context=ContextTable::for_image(types,module,"mscorlib.dll")?;
        let token=types.metadata.runtime_class_token(owner)?;
        let p=(0x13,types.metadata.sole_generic_parameter(owner,false)?);
        let pe=&types.pe;
        if v29 {
            let [list, vector]=context.verified_v29_class_prefix::<2>(types,token,50)?;
            open_argument(types,list,Some(owner),p)?;
            open_argument(types,vector,None,p)?;
            ensure!(entry==0x14da070
                && executable(pe,entry+0x22,11)?==[0x48,0x8b,0x80,0xc0,0,0,0,0x48,0x8b,0x40,0x08]
                && executable(pe,entry+0x3e,5)?==[0x33,0xd2,0x48,0x8b,0xc8]
                && helper_target(pe,entry+0x43,&[0xe8])?==0x311680
                && executable(pe,entry+0x7b,10)?==[0x48,0x8b,0x80,0xb8,0,0,0,0x48,0x89,0x38],
                "changed v29 shared display list initializer");
        } else {
            let rows=context.entries::<43>(token)?;
            ensure!(rows[0].0==2 && rows[1].0==2);
            open_argument(types,rows[0].1,Some(owner),p)?;
            open_argument(types,rows[1].1,None,p)?;
            ensure!(executable(pe,entry+0x27,11)?==[0x48,0x8b,0x83,0xc0,0,0,0,0x48,0x8b,0x58,8]
                && executable(pe,entry+0x43,5)?==[0x33,0xd2,0x48,0x8b,0xcb]
                && helper_target(pe,helper_target(pe,entry+0x48,&[0xe8])?,&[0x8b,0xd2,0xe9])?==helper_target(pe,pe.export_rva("il2cpp_array_new_specific")?,&[0xe9])?
                && executable(pe,entry+0x80,13)?==[0x48,0x8b,0x8b,0xb8,0,0,0,0x48,0x8b,0xd7,0x48,0x89,0x39]
                && crate::array_empty::is_write_barrier(types,pe.image_base()+u64::from(helper_target(pe,entry+0x9c,&[0xe9])?)), "unknown List<T> initialization");
        }
        let storage=field(types,owner,arg,true)?;
        let new=self.link_vector(vm,types,arg,VectorOp::New)?;
        let store=self.store.clone();
        let init=vm.shared_runtime().lock()?.define_scalar_runtime_action(move |rt|{
            let array=rt.invoke_preserving_exception(new.clone(),&[Value::I32(0)])?.ok_or_else(||clr::Error::Host("missing list backing vector".into()))?;
            storage.access(rt,&store,&[array],true)?;
            Ok(())
        })?;
        let guard=Initializer::new(vm)?;
        guard.begin_link()?.context("duplicate list initializer")?.finish_link(Ok(init))?;
        self.list_initializers.insert(class,guard.method.clone());
        Ok(Some(guard.method))
    }
    pub(crate) fn list_constructor(&mut self,vm:&mut ImageRuntime,types:&RegisteredTypes,va:u64,class:u32,slot:u32)->Result<Option<MethodHandle>>{
        let UsageIdentity::GenericClass{type_def:owner,arguments}=RuntimeMetadata::describe(types,class)? else{return Ok(None)};
        if owner!=types.metadata.named_type("mscorlib","System.Collections.Generic","List`1")? {return Ok(None)}
        let UsageIdentity::Method{method_def,class_arguments,method_arguments}=RuntimeMetadata::describe(types,slot)? else{return Ok(None)};
        let m=types.method_definition(method_def)?;
        if m.owner!=owner || m.name!=".ctor" || !m.parameters.is_empty(){return Ok(None)}
        let [arg]=arguments[..]else{bail!("invalid list arity")};
        ensure!(class_arguments==arguments && method_arguments.is_empty());
        let v29=is_original_v29_display_list(types,owner,&arguments)?;
        if types.metadata.version()==29 && !v29 {return Ok(None);}
        let module=code::module_table(&types.pe,types.arch,m.image)?;
        let generic=generic_table(&types.metadata,types,module)?;
        let pe=&types.pe;
        let rva=u32::try_from(va.checked_sub(pe.image_base()).context("invalid list entry")?)?;
        if v29 {
            ensure!(class==0x41740b0 && slot==0x41740a0 && rva==0x14d7410
                && shared_reference_method(types,generic,method_def,arg)?==rva
                && executable(pe,rva+0x66,14)?==[0x48,0x8b,0x80,0xb8,0,0,0,0x48,0x8b,0x08,0x48,0x89,0x4f,0x10],
                "unsupported original v29 URP List constructor");
        } else {
            check_generic_target(types,generic,slot,rva)?;
            ensure!(executable(pe,rva+0xbb,17)?==[0x48,0x8b,0x83,0xb8,0,0,0,0x48,0x8d,0x4e,0x10,0x48,0x8b,0x10,0x48,0x89,0x11]
                && crate::array_empty::is_write_barrier(types,pe.image_base()+u64::from(helper_target(pe,rva+0xdb,&[0xe9])?)),"unknown default List constructor");
        }
        let static_field=field(types,owner,arg,true)?;
        let items=field(types,owner,arg,false)?;
        let store=self.store.clone();
        let init=self.list_initializer(vm,types,owner,&arguments)?.context("missing list initializer")?;
        Ok(Some(vm.shared_runtime().lock()?.define_scalar_callback(1,false,Arc::new(move |rt,args|{
            rt.invoke_preserving_exception(init.clone(),&[])?;
            let array=static_field.access(rt,&store,&[],false)?.ok_or_else(||clr::Error::Host("missing initialized list array".into()))?;
            items.access(rt,&store,&[args[0].clone(),array],true)
        }))?))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT installed Win64 v29 player"]
fn installed_v29_urp_display_list_preserves_shared_typed_empty_array() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = crate::metadata::player_directory::read(&mut metadata, &image)?
        .context("missing original v29 directory")?;
    let m = directory.metadata(&metadata)?;
    let types = RegisteredTypes::parse(&m, &image)?;
    let (_, element) =
        m.by_value_type_index("UnityEngine.XRModule", "UnityEngine.XR", "XRDisplaySubsystem")?;
    let owner = m.named_type("mscorlib", "System.Collections.Generic", "List`1")?;
    assert!(!is_original_v29_display_list(
        &types, owner, &[m.by_value_type_index("mscorlib", "System", "Object")?.1],
    )?);
    let mut objects = ManagedObjects::default();
    let mut vm = ImageRuntime::new(Default::default());
    let init = objects.list_initializer(&mut vm, &types, owner, &[element])?
        .context("missing original XR list class initializer")?;
    let identity = UsageIdentity::GenericClass { type_def: owner, arguments: vec![element] };
    let alloc = objects.allocator_for(&mut vm, &types, identity, Some(init))?;
    let ctor = objects.list_constructor(
        &mut vm, &types, types.pe.image_base() + 0x14d7410, 0x41740b0, 0x41740a0,
    )?.context("original XR list constructor was not admitted")?;
    let mut ids = Vec::new();
    let mut first = None;
    for _ in 0..2 {
        let list_id=vm.invoke(alloc.clone(),&[])?.context("XR List object")?.as_i32()?;
        assert!(!ids.contains(&list_id));
        ids.push(list_id);
        vm.invoke(ctor.clone(), &[Value::I32(list_id)])?;
        let shared = vm.shared_runtime();
        let mut rt = shared.lock()?;
        rt.collect_garbage()?;
        let snap = objects.inspect(&rt,list_id)?;
        assert_eq!(snap.type_def,owner);
        let FieldValue::Reference(Some(array))=snap.fields.iter()
            .find(|f|f.offset==16).context("XR List _items")?.value else {
                bail!("missing XR List backing vector")
            };
        assert_eq!(objects.vector(array)?, (element,0));
        assert!(rt.heap.is_live(array));
        assert_eq!(snap.fields.iter().find(|f|f.offset==24).unwrap().value, FieldValue::Scalar(vec![0;4]));
        assert_eq!(snap.fields.iter().find(|f|f.offset==28).unwrap().value, FieldValue::Scalar(vec![0;4]));
        assert_eq!(snap.fields.iter().find(|f|f.offset==32).unwrap().value, FieldValue::Reference(None));
        if let Some(prior) = first { assert_eq!(array,prior); }
        first=Some(array);
    }
    Ok(())
}
