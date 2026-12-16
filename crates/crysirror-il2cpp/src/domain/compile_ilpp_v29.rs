// SPDX-License-Identifier: MPL-2.0
//! Registered IL2CPP v29 CompileILPPMethod2 portable disabled compiler profile.
//! It is a closed runtime method handle, not an Array.Empty<T> context argument.
use super::*;
use crate::{RuntimeMetadata, UsageIdentity, burst_delegate::{executable, helper_target}};

#[derive(Debug)]
struct CompileIlpp2 {
    method_def:u32,
    compiler:u32,
    fake_delegate:u32,
    method_info:u32,
    compile_rva:u32,
}

fn verified_compile_ilpp2(types:&RegisteredTypes, va:u64, slot:u32)->Result<Option<CompileIlpp2>>{
    let meta=&types.metadata;
    if meta.version()!=29 || types.arch!=il2cpp_code::Architecture::Amd64 {return Ok(None)}
    let pe=&types.pe;
    let image="Unity.Burst.dll";
    if meta.static_method_token_with_arity(image,"Unity.Burst","BurstCompiler","CompileILPPMethod2",1).is_err(){
        return Ok(None)
    }
    let module=il2cpp_code::module_table(pe,types.arch,image)?;
    let method_entry=|name:&str,n|->Result<u32>{
        let token=meta.static_method_token_with_arity(image,"Unity.Burst","BurstCompiler",name,n)?;
        Ok(il2cpp_code::method_body(pe,module,image,token)?.0)
    };
    let wrapper=method_entry("CompileILPPMethod2",1)?;
    if va!=pe.image_base()+u64::from(wrapper){return Ok(None)}
    let UsageIdentity::Method{method_def,class_arguments,method_arguments}=RuntimeMetadata::describe(types,slot)?
        else{anyhow::bail!("CompileILPPMethod2 needs a concrete MethodDef handle")};
    let input=types.method_definition(method_def)?;
    ensure!(class_arguments.is_empty() && method_arguments.is_empty() && input.flags&0x4110==0x10
        && input.class_arity==0 && input.method_arity==0,
        "unsupported RuntimeMethodHandle for v29 ILPP");
    let attribute=meta.named_type(image,"Unity.Burst","BurstCompileAttribute")?;
    ensure!(meta.attribute_constructors_v29(input.image,input.token)?.into_iter()
        .any(|ctor|types.method_definition(ctor).is_ok_and(|d|d.owner==attribute)),
        "v29 ILPP target lacks its original BurstCompileAttribute");
    let runtime_handle=meta.by_value_type_index("mscorlib","System","RuntimeMethodHandle")?.1;
    let core="mscorlib.dll";
    let core_module=il2cpp_code::module_table(pe,types.arch,core)?;
    let get_method=meta.static_method_token_with_arity(core,"System.Reflection","MethodBase","GetMethodFromHandle",1)?;
    let (handle_resolver,_)=il2cpp_code::method_body(pe,core_module,core,get_method)?;
    let owner=meta.named_type(core,"System.Reflection","MethodBase")?;
    ensure!(meta.owner_methods(owner)?.any(|i|types.method_definition(i as u32)
        .is_ok_and(|d|d.token==get_method && d.parameters==[runtime_handle])),
        "unverified v29 RuntimeMethodHandle resolver");
    let reflection=helper_target(pe,handle_resolver+0x7a,&[0xe8])?;
    ensure!(executable(pe,handle_resolver+0x6e,12)?==[0x48,0x8b,0x10,0x45,0x33,0xc9,0x41,0xb0,1,0x48,0x8b,0xcb]
        && executable(pe,reflection+0x13c,10)?==[0x48,0x8b,0x71,0x20,0x48,0x8b,0xd6,0x48,0x8b,0xcf]
        && helper_target(pe,reflection+0x146,&[0xe8])?
            ==helper_target(pe,pe.export_rva("il2cpp_method_get_object")?,&[0xe9])?,
        "unverified original declared-type method reflection factory");
    let compiler=meta.named_type(image,"Unity.Burst","BurstCompiler")?;
    let method_info=meta.named_type(core,"System.Reflection","MethodInfo")?;
    let intptr=meta.named_type(core,"System","IntPtr")?;
    let at=|off,n|executable(pe,wrapper.checked_add(off).context("CompileILPPMethod2 RVA overflow")?,n);
    let rel=|off,prefix:&[u8]|helper_target(pe,wrapper.checked_add(off).context("CompileILPPMethod2 RVA overflow")?,prefix);
    let class_slot=|off,prefix:&[u8],ty|->Result<()>{
        let slot=rel(off,prefix)?;
        ensure!(RuntimeMetadata::describe(types,slot)?==(UsageIdentity::Class{type_def:ty}),
            "CompileILPPMethod2 class at {off:#x} disagrees with original registration");
        Ok(())
    };
    class_slot(0x49,&[0x48,0x8b,0x05],intptr)?;
    class_slot(0x60,&[0x48,0x8b,0x05],compiler)?;
    class_slot(0xa5,&[0x48,0x8b,0x15],method_info)?;
    let UsageIdentity::Class{type_def:fake_delegate}=
        RuntimeMetadata::describe(types,rel(0xe0,&[0x48,0x8b,0x0d])?)?
        else{anyhow::bail!("CompileILPPMethod2 does not allocate a registered class")};
    let (fake_image,fake_ns,fake_name,_)=meta.layout_owner(fake_delegate)?;
    ensure!((fake_image,fake_ns,fake_name)==(image,"","FakeDelegate"),
        "CompileILPPMethod2 does not allocate the original nested FakeDelegate");
    ensure!(at(0x50,10)?==[0x48,0x8b,0x88,0xb8,0,0,0,0x48,0x3b,0x19]
        && rel(0x5a,&[0x0f,0x84])?==wrapper+0x18c
        && at(0x86,0x1a)?==[0x4c,0x8b,0x40,0x10,0x4d,0x85,0xc0,0x74,0x0c,0x49,0x8b,0x50,0x28,
            0x49,0x8b,0x48,0x40,0x41,0xff,0x50,0x18,0x33,0xd2,0x48,0x8b,0xcb]
        && rel(0xa0,&[0xe8])?==handle_resolver,
        "unsupported CompileILPPMethod2 handle/check/callback sequence");
    ensure!(crate::object_new::is_object_new(types,pe.image_base()+u64::from(rel(0xec,&[0xe8])?))
        && at(0x104,4)?==[0x48,0x89,0x58,0x10]
        && at(0x166,0x16)?==[0x41,0xb1,1,0x48,0xc7,0x44,0x24,0x20,0,0,0,0,0x45,0x0f,0xb6,0xc1,
            0x48,0x8b,0xd3,0x48,0x8b,0xcf],
        "unsupported CompileILPPMethod2 allocation or Compile argument setup");
    let compile_rva=method_entry("Compile",4)?;
    ensure!(rel(0x17c,&[0xe8])?==compile_rva
        && at(0x181,0xb)?==[0x48,0x8b,0x7c,0x24,0x48,0x48,0x83,0xc4,0x30,0x5b,0xc3],
        "unsupported CompileILPPMethod2 return path");
    let fake=types.class_layout(fake_delegate)?;
    ensure!(fake.fields.iter().any(|f|matches!(f.storage,crate::class_layout::FieldStorage::Instance{offset:16})
        && f.width==Some(8) && f.type_tag==0x12 && types.class_definition(f.type_index).ok()==Some(method_info)),
        "unrecognized FakeDelegate method field");
    Ok(Some(CompileIlpp2{method_def,compiler,fake_delegate,method_info,compile_rva}))
}

fn verify_portable_compile_profile(types:&RegisteredTypes,plan:&CompileIlpp2)->Result<(u32,u32)> {
    let pe=&types.pe;
    let m=&types.metadata;
    let r=plan.compile_rva;
    let at=|off,n|executable(pe,r.checked_add(off).context("Burst Compile RVA overflow")?,n);
    let rel=|off,prefix:&[u8]|helper_target(pe,r.checked_add(off).context("Burst Compile RVA overflow")?,prefix);
    let runtime_type=m.named_type("mscorlib","System","RuntimeType")?;
    let runtime_info=m.named_type("mscorlib","System.Reflection","RuntimeMethodInfo")?;
    for (owner,off,slot,name) in [
        (runtime_type,0xef,40,"get_IsGenericType"),
        (runtime_info,0x117,17,"get_Attributes"),
        (runtime_info,0x135,26,"get_IsGenericMethod"),
    ]{
        let lane=0x138+16*slot;
        ensure!(u32::from_le_bytes(at(off,4)?.try_into()?)==lane
            && types.method_definition(m.virtual_method(owner,slot as usize)?)?.name==name,
            "unverified Burst Compile validation vtable lane");
    }
    ensure!(at(0x124,3)?==[0xa8,0x10,0x0f]
        && at(0x153,5)?==[0x40,0x84,0xed,0x0f,0x85]
        && rel(0x156,&[0x0f,0x85])?==r+0x25e,
        "unverified Burst Compile static/ILPP checks");
    let image="Unity.Burst.dll";
    let mod_table=il2cpp_code::module_table(pe,types.arch,image)?;
    let attr=m.static_method_token_with_arity(image,"Unity.Burst","BurstCompilerOptions","GetBurstCompileAttribute",1)?;
    let (original_attr,_)=il2cpp_code::method_body(pe,mod_table,image,attr)?;
    ensure!(rel(0x367,&[0xe8])?==original_attr
        && at(0x37b,6)?==[0x48,0x83,0x7c,0x24,0x40,0]
        && rel(0x381,&[0x0f,0x84])?==r+0x59d,
        "unverified Burst attribute null check");
    let options=m.named_type(image,"Unity.Burst","BurstCompilerOptions")?;
    let compiler_layout=types.class_layout(plan.compiler)?;
    let f=compiler_layout.static_field_at(8)?;
    let hook=compiler_layout.static_field_at(16)?;
    let action=m.named_type("mscorlib","System","Action")?;
    ensure!(hook.name=="OnCompileILPPMethod2" && hook.width==Some(8)
        && hook.type_tag==0x12 && types.class_definition(hook.type_index).ok()==Some(action),
        "unverified v29 ILPP notification field {} (type index {})",hook.name,hook.type_index);
    let layout=types.class_layout(options)?;
    ensure!(f.name=="Options" && f.width==Some(8) && f.type_tag==0x12
        && types.class_definition(f.type_index).ok()==Some(options)
        && layout.fields.iter().any(|f|f.name=="_enableBurstCompilation"
            && f.storage==(crate::class_layout::FieldStorage::Instance{offset:16})
            && f.width==Some(1) && f.type_tag==2),
        "unverified portable Burst options layout");
    ensure!(RuntimeMetadata::describe(types,rel(0x387,&[0x48,0x8b,0x05])?)?
        ==(UsageIdentity::Class{type_def:plan.compiler})
        && at(0x3a6,8)?==[0x48,0x8b,0x80,0xb8,0,0,0,0x48]
        && at(0x3b0,7)?==[0x08,0x48,0x85,0xc9,0x0f,0x84,0x80]
        && at(0x3ba,4)?==[0x80,0x79,0x10,0]
        && at(0x3be,2)?==[0x74,0x53]
        && at(0x413,3)?==[0x40,0x84,0xed]
        && at(0x416,2)?==[0x75,0x68]
        && at(0x480,25)?==[0x33,0xc0,0x4c,0x8b,0x74,0x24,0x48,0x4c,0x8b,0x7c,0x24,0x50,
            0x48,0x8b,0x5c,0x24,0x58,0x48,0x83,0xc4,0x20,0x5f,0x5e,0x5d,0xc3],
        "unverified disabled-options zero return in original ILPP branch");
    Ok((options,action))
}

impl Domain<'_, '_> {
    pub(super) fn portable_v29_ilpp_method(&mut self,va:u64,slot:u32,callers:&mut Vec<(String,u32)>)->Result<Option<MethodHandle>>{
        let Some(plan)=verified_compile_ilpp2(&self.types,va,slot)? else{return Ok(None)};
        let (options,action)=verify_portable_compile_profile(&self.types,&plan)?;
        let owner=self.types.method_definition(plan.method_def)?.owner;
        let descriptor=self.metadata.definition_byval(owner)?;
        let runtime_type=self.metadata.named_type("mscorlib","System","RuntimeType")?;
        let runtime_method=self.metadata.named_type("mscorlib","System.Reflection","RuntimeMethodInfo")?;
        let runtime_type=self.link_initializer(runtime_type,callers)?.method;
        let runtime_method=self.link_initializer(runtime_method,callers)?.method;
        let constructor=self.link_initializer(plan.fake_delegate,callers)?.method;
        let owner_type=self.objects.object_get_type(&mut self.vm,&self.types,runtime_type,Some(descriptor))?;
        let reflect=self.objects.link_v29_reflected_method_handle(&mut self.vm,&self.types,plan.method_def,owner_type,runtime_method)?;
        let hook=self.objects.link_ref_field(&mut self.vm,&self.types,plan.compiler,16,true,false)?;
        let invoke=self.objects.invoke_v29_action(&mut self.vm,&self.types,action)?;
        let read_options=self.objects.link_ref_field(&mut self.vm,&self.types,plan.compiler,8,true,false)?;
        let read_enabled=self.objects.scalar_field(&mut self.vm,&self.types,options,16,1,false)?;
        Ok(Some(self.objects.link_v29_disabled_ilpp(&mut self.vm,&self.types,plan.fake_delegate,plan.method_info,
            constructor,reflect,hook,invoke,read_options,read_enabled)?))
    }
}

#[test]
#[ignore = "requires SAMABAKE_ROOT and original CompileILPPMethod2 PE/metadata"]
fn installed_compile_ilpp2_uses_method_handle_not_generic_instantiation()->Result<()> {
    let root=std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
    let image=std::fs::read(root.join("GameAssembly.dll"))?;
    let mut bytes=std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let d=crate::metadata::player_directory::read(&mut bytes,&image)?.context("installed v29 data")?;
    let m=d.metadata(&bytes)?;
    let t=RegisteredTypes::parse(&m,&image)?;
    let at=t.pe.image_base()+0x2e1ffd0;
    let plan=verified_compile_ilpp2(&t,at,0x41a8cb0)?.context("verified ILPP route")?;
    verify_portable_compile_profile(&t,&plan)?;
    let method=t.method_definition(plan.method_def)?;
    assert_eq!((method.class,method.name,method.token),("StackAllocator","Try",0x06000059));
    assert_eq!((plan.compiler,plan.fake_delegate,plan.method_info,plan.compile_rva),(18588,18586,6488,0x2e20490));
    assert!(verified_compile_ilpp2(&t,at+1,0x41a8cb0)?.is_none());
    assert!(verified_compile_ilpp2(&t,at,0x41a8e00).is_err());
    let result=m.named_type("mscorlib","System","RuntimeType")?;
    let m_info=m.named_type("mscorlib","System.Reflection","RuntimeMethodInfo")?;
    for (class,slot) in [(result,40),(m_info,17),(m_info,26)] {
        let native=t.method_definition(m.virtual_method(class,slot)?)?;
        eprintln!("original Compile prelude virtual slot {slot}: {}::{}",native.class,native.name);
    }
    Ok(())
}
