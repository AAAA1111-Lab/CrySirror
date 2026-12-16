// SPDX-License-Identifier: MPL-2.0
//! Original v29 LitMotion reference dictionary instance layout.
//! This only provides allocation: constructors and lookup retain independent
//! method/identity checks and must not assume that a zeroed object is initialized.
use super::*;
use crate::{RuntimeMetadata, array_empty::{ContextTable,context_method,open_argument,shared_reference_class_method,shared_reference_method},
    burst_delegate::{executable,generic_table,helper_target},code};

pub(super) fn litmotion_layout(
    types:&RegisteredTypes,owner:u32,args:&[u32],has_initializer:bool,
)->Result<Option<Shape>>{
    if types.metadata.version()!=29 || types.arch!=code::Architecture::Amd64{return Ok(None)}
    let m=&types.metadata;
    let (image,namespace,name,fields)=m.layout_owner(owner)?;
    if (image,namespace,name)!=("mscorlib.dll","System.Collections.Generic","Dictionary`2"){return Ok(None)}
    let [key,value]=args else{bail!("unsupported v29 Dictionary arity")};
    let key_def=m.named_type("Unity.TextMeshPro","TMPro","TMP_Text")?;
    let value_def=m.named_type("LitMotion.Extensions","LitMotion.Extensions","TextMeshProMotionAnimator")?;
    if types.class_definition(*key)?!=key_def || types.class_definition(*value)?!=value_def{return Ok(None)}
    let (base,base_type)=m.by_value_type_index("mscorlib","System","Object")?;
    let (flags,features)=m.object_flags(owner)?;
    ensure!(!has_initializer && m.class_initializer_index(owner)?.is_none()
        && m.parent_type(owner)?==base_type && m.type_generic_arity(owner)?==2
        && types.layout_sizes(owner)?==(0,0,0) && types.layout_sizes(base)?.0==HEADER
        && flags&(0x20|0x80|0x18|0x1000)==0 && features&(1|2|4|32|0x3c0)==0,
        "unsupported v29 Dictionary root class layout");
    let module=code::module_table(&types.pe,types.arch,image)?;
    let generic=generic_table(m,types,module)?;
    let native=|number,name:&str|->Result<u32>{
        let method=types.method_definition(number)?;
        ensure!(method.owner==owner && method.name.ends_with(name) && method.flags&0x10==0,
            "unexpected v29 Dictionary method {number}");
        shared_reference_class_method(types,generic,number,args)
    };
    let clear=native(41122,"Clear")?;
    let ctor=native(41103,".ctor")?;
    let keys=native(41111,"get_Keys")?;
    let values=native(41114,"get_Values")?;
    let sync=native(41145,"get_SyncRoot")?;
    let pe=&types.pe;
    let expect=|base:u32,offset:u32,bytes:&[u8]|->Result<()>{
        ensure!(executable(pe,base.checked_add(offset).context("v29 Dictionary instruction RVA")?,bytes.len())?==bytes,
            "v29 Dictionary original field offsets differ at {base:#x}+{offset:#x}");
        Ok(())
    };
    // Independent native uses, not just an inferred platform packing rule.
    expect(clear,0x14,&[0x4c,0x8b,0x41,0x10])?;
    expect(clear,0x2f,&[0x48,0x8b,0x4b,0x18])?;
    expect(clear,0x38,&[0x89,0x43,0x20,0x44,0x8b,0xc7,0x89,0x43,0x28,0x33,0xd2,0xc7,0x43,0x24,0xff,0xff,0xff,0xff])?;
    expect(clear,0x4f,&[0xff,0x43,0x2c])?;
    expect(ctor,0x68,&[0x48,0x89,0x73,0x30])?;
    expect(keys,0x0f,&[0x48,0x83,0x79,0x38,0])?;
    expect(values,0x0f,&[0x48,0x83,0x79,0x40,0])?;
    expect(sync,0x25,&[0x48,0x83,0x7f,0x48,0])?;
    const DECLARATIONS: &[(&str,u32,u8,bool)] = &[
        ("_buckets",0x10,0x1d,true),("_entries",0x18,0x1d,true),
        ("_count",0x20,0x08,false),("_freeList",0x24,0x08,false),
        ("_freeCount",0x28,0x08,false),("_version",0x2c,0x08,false),
        ("_comparer",0x30,0x15,true),("_keys",0x38,0x15,true),
        ("_values",0x40,0x15,true),("_syncRoot",0x48,0x1c,true),
    ];
    let mut slots=Vec::new();
    let mut references=0;
    for (i,row) in fields.enumerate(){
        let (name,index,token)=m.layout_field(row)?;
        let va=types.table.get(index as usize).context("Dictionary field registration")?;
        let t=crate::types::data(pe,types.arch,va,16)?;
        let attributes=u16::from_le_bytes(t[8..10].try_into()?);
        if i>=DECLARATIONS.len() {
            ensure!(attributes&0x50==0x50 && t[10]==0x0e,"new nonliteral Dictionary field");
            continue;
        }
        let (expected,offset,tag,reference)=DECLARATIONS[i];
        ensure!(name==expected && attributes&0x10==0 && t[10]==tag && types.field_offset(owner,i)?==0,
            "v29 Dictionary field declaration differs");
        let slot=reference.then(||{let old=references;references+=1;old});
        slots.push(Slot{owner,token,offset,width:if reference{8}else{4},reference:slot});
    }
    ensure!(slots.len()==DECLARATIONS.len() && references==6,"incomplete v29 Dictionary shape");
    let size=0x50;
    let mut assignable=HashSet::new();
    assignable.insert(UsageIdentity::Class{type_def:base});
    assignable.insert(UsageIdentity::GenericClass{type_def:owner,arguments:args.to_vec()});
    Ok(Some(Shape{owner,assignable,payload:size-HEADER as usize,references,fields:slots,
        charge:size+references*std::mem::size_of::<Value>()+std::mem::size_of::<Instance>()}))
}

pub(super) struct ReferenceConstructor {
    owner:u32,
    key:u32,
    value:u32,
    comparer:u32,
    equality_owner:u32,
    cached_default:u32,
}

/// Show the registered no-capacity constructor uses the original default
/// comparer for this concrete non-special, non-IEquatable reference key.
pub(super) fn litmotion_constructor(
    types:&RegisteredTypes, requested:u32, metadata_slot:u32,
)->Result<Option<ReferenceConstructor>> {
    let m=&types.metadata;
    if m.version()!=29 || types.arch!=code::Architecture::Amd64{return Ok(None)}
    let UsageIdentity::GenericClass{type_def:owner,arguments}=
        RuntimeMetadata::describe(types,requested)? else{return Ok(None)};
    let [key,value]=arguments.as_slice() else{return Ok(None)};
    let Some(_)=litmotion_layout(types,owner,&arguments,false)? else{return Ok(None)};
    let usage=RuntimeMetadata::describe(types,metadata_slot)?;
    let UsageIdentity::Method{method_def,class_arguments,method_arguments}=usage else{return Ok(None)};
    if method_def!=41100 || class_arguments!=arguments || !method_arguments.is_empty(){return Ok(None)}
    let pe=&types.pe;
    let core="mscorlib.dll";
    let module=code::module_table(pe,types.arch,core)?;
    let rg=ContextTable::for_image(types,module,core)?;
    let pointer=generic_table(m,types,module)?;
    let actual=shared_reference_class_method(types,pointer,method_def,&arguments)?;
    ensure!(executable(pe,actual,0x1a)?==[0x48,0x8b,0x42,0x20,0x33,0xd2,0x4c,0x8b,0x80,0xc0,0,0,0,
        0x4d,0x8b,0x10,0x45,0x33,0xc0,0x4d,0x8b,0xca,0x49,0xff,0x62,8],
        "unknown reference-shared v29 zero-capacity Dictionary constructor");
    let dict_token=m.runtime_class_token(owner)?;
    let constructor=rg.v29_entry(types,dict_token,0)?;
    let equality=rg.v29_entry(types,dict_token,2)?;
    let key_var=u32::try_from(m.generic_parameter_range(owner,false)?.start)?;
    // Dictionary's original RGCTX .ctor receives both enclosing variables
    // in declaration order, unlike EqualityComparer<K> which takes only K.
    let (count,addr)=types.registration_pair(4)?;
    ensure!(constructor.0==3 && u64::from(constructor.1)<count,"invalid v29 Dictionary MethodSpec");
    let table=crate::types::data(pe,types.arch,addr,usize::try_from(count)?.checked_mul(12).context("MethodSpec length")?)?;
    let spec=table.get(constructor.1 as usize*12..constructor.1 as usize*12+12).context("Dictionary delegated constructor spec")?;
    let int=|b:&[u8]|u32::from_le_bytes(b[..4].try_into().unwrap());
    ensure!(int(spec)==41103 && int(&spec[8..])==u32::MAX,"wrong Dictionary constructor overload");
    let (n,a)=types.registration_pair(1)?;
    let rows=crate::types::table(pe,types.arch,n,a)?;
    let inst=crate::types::data(pe,types.arch,rows.get(int(&spec[4..]) as usize).context("Dictionary constructor type variables")?,16)?;
    ensure!(types.arch.word(inst)==2,"wrong Dictionary constructor type arity");
    let vars=crate::types::data(pe,types.arch,types.arch.word(&inst[8..]),16)?;
    for i in 0..2{
        let va=types.arch.word(&vars[i*8..]);
        types.registered_index(3,va)?;
        let row=crate::types::data(pe,types.arch,va,16)?;
        ensure!(types.arch.word(row)==u64::from(key_var)+i as u64 && int(&row[8..])==0x130000,
            "wrong open Dictionary constructor variable");
    }
    let full=shared_reference_class_method(types,pointer,41103,&arguments)?;
    ensure!(executable(pe,full+0x18,10)?==[0x85,0xd2,0x0f,0x88,0xa1,0,0,0,0x7e,0x16]
        && executable(pe,full+0x5a,7)?==[0xff,0xd2,0x48,0x3b,0xf0,0x74,0x50],
        "unknown zero capacity/default comparison contract");
    let getter=context_method(types,equality,(0x13,key_var),false)?;
    ensure!(getter.class=="EqualityComparer`1" && getter.name=="get_Default" && getter.flags&0x10!=0,
        "unknown original Dictionary default comparer method");
    let equality_owner=getter.owner;
    let get=shared_reference_method(types,pointer,41482,*key)?;
    let token=m.runtime_class_token(equality_owner)?;
    let parameter=u32::try_from(m.sole_generic_parameter(equality_owner,false)?)?;
    let factory=context_method(types,rg.v29_entry(types,token,1)?,(0x13,parameter),false)?;
    ensure!(factory.owner==equality_owner && factory.name=="CreateComparer"
        && types.method_definition(41483)?.token==factory.token,
        "unexpected registered EqualityComparer factory");
    ensure!(executable(pe,get+0x39,0x18)?==[0x48,0x8b,0x80,0xb8,0,0,0,0x48,0x8b,0,
        0xf0,0x83,0x0c,0x24,0,0x48,0x85,0xc0,0x0f,0x85,0x18,1,0,0]
        && executable(pe,get+0x9a,8)?==[0xff,0xd7,0x48,0x8b,0xf8,0xf0,0x83,0x0c]
        && executable(pe,get+0xdb,3)?==[0x48,0x89,0x38],
        "unexpected EqualityComparer default caching path");
    let f=shared_reference_method(types,pointer,41483,*key)?;
    let guard=|offset,prefix:&[u8],target|->Result<()>{
        ensure!(helper_target(pe,f+offset,prefix)?==f+target,"different v29 reference comparer branch");
        Ok(())
    };
    guard(0x215,&[0x0f,0x85],0x8fc)?; // implements IEquatable<K>: alternate
    guard(0x23c,&[0x0f,0x84],0x469)?; // nongeneric -> enum test
    guard(0x481,&[0x0f,0x84],0x854)?; // non-enum -> fallback
    ensure!(crate::object_new::is_object_new(types,pe.image_base()+u64::from(helper_target(pe,f+0x888,&[0xe8])?))
        && executable(pe,f+0x870,4)?==[0x48,0x8b,0x40,0x28]
        && executable(pe,f+0x8b5,4)?==[0x48,0x8b,0x48,0x30],
        "missing original comparer fallback allocation and constructor");
    let comparer=m.named_type(core,"System.Collections.Generic","ObjectEqualityComparer`1")?;
    let (kind,descriptor)=rg.v29_entry(types,token,5)?;
    ensure!(kind==2,"fallback does not construct a generic comparer class");
    open_argument(types,descriptor,Some(comparer),(0x13,parameter))?;
    let init=context_method(types,rg.v29_entry(types,token,6)?,(0x13,parameter),false)?;
    ensure!(init.owner==comparer && init.name==".ctor" && init.parameters.is_empty()
        && types.method_definition(41511)?.token==init.token,
        "unexpected original ObjectEqualityComparer constructor");
    let cmp_ctor=shared_reference_method(types,pointer,41511,*key)?;
    ensure!(executable(pe,cmp_ctor,22)?==[0x48,0x8b,0x42,0x20,0x4c,0x8b,0x80,0xc0,0,0,0,0x4d,0x8b,0x48,0x20,
        0x49,0x8b,0xd1,0x49,0xff,0x61,8],"unknown original ObjectEqualityComparer constructor tail");
    let compare_token=m.runtime_class_token(comparer)?;
    let compare_parameter=m.sole_generic_parameter(comparer,false)?;
    let base_ctor=context_method(types,rg.v29_entry(types,compare_token,4)?,(0x13,compare_parameter),false)?;
    ensure!(base_ctor.owner==equality_owner && base_ctor.name==".ctor" && base_ctor.parameters.is_empty(),
        "unexpected original ObjectEqualityComparer base constructor");
    let basem=m.owner_methods(equality_owner)?.find(|i|types.method_definition(*i as u32).is_ok_and(|m|m.token==base_ctor.token))
        .context("missing EqualityComparer base constructor registration")?;
    let native_base=shared_reference_method(types,pointer,basem as u32,*key)?;
    ensure!(executable(pe,native_base,3)?==[0xc2,0,0],
        "nontrivial original EqualityComparer base constructor at {native_base:#x}");
    let key_def=types.class_definition(*key)?;
    let runtime_type=m.named_type(core,"System","RuntimeType")?;
    ensure!(types.method_definition(m.virtual_method(runtime_type,22)?)?.name=="IsAssignableFrom"
        && types.method_definition(m.virtual_method(runtime_type,40)?)?.name=="get_IsGenericType"
        && types.method_definition(m.virtual_method(runtime_type,69)?)?.name=="get_IsEnum",
        "unexpected runtime reflection methods in comparer selection");
    for off in [0x163,0x18b] {
        let slot=helper_target(pe,f+off,&[0x48,0x8b,if off==0x163{0x0d}else{0x1d}])?;
        let UsageIdentity::Type{type_index}=RuntimeMetadata::describe(types,slot)?
            else{bail!("unverified original built-in comparer candidate")};
        ensure!(types.class_identity(type_index)?!=(UsageIdentity::Class{type_def:key_def}),
            "key uses one of the original special-case equality comparers");
    }
    // Declaring class and all base-interface identities are immutable for
    // this closed metadata argument, so the default branch does not need
    // arbitrary guest reflection or a sample of current instances.
    let i_equatable=m.named_type(core,"System","IEquatable`1")?;
    let mut cur=key_def;
    let mut seen=HashSet::new();
    let object=m.named_type(core,"System","Object")?;
    loop{
        ensure!(seen.len()<128 && seen.insert(cur) && m.type_generic_arity(cur)?==0
            && m.object_flags(cur)?.1&3==0,"unsupported Dictionary key hierarchy");
        for interface in m.object_interfaces(cur)?{
            ensure!(types.class_identity(interface)?!=(UsageIdentity::GenericClass{type_def:i_equatable,arguments:vec![*key]}),
                "Dictionary key requires a different original comparer type");
        }
        if cur==object{break}
        let UsageIdentity::Class{type_def:parent}=types.class_identity(m.parent_type(cur)?)?
            else{bail!("noncanonical Dictionary key parent class")};
        cur=parent;
    }
    let (_,_,_,fields)=m.layout_owner(equality_owner)?;
    let mut cached_default=None;
    for row in fields {
        let (name,desc,token)=m.layout_field(row)?;
        if name!="defaultComparer" {continue}
        let va=types.table.get(desc as usize).context("default comparer static descriptor")?;
        let t=crate::types::data(pe,types.arch,va,16)?;
        ensure!(t[8]&0x10!=0 && t[10]==0x15 && cached_default.replace(token).is_none(),
            "unexpected EqualityComparer default field");
        open_argument(types,desc,Some(equality_owner),(0x13,parameter))?;
    }
    let cached_default=cached_default.context("missing original EqualityComparer.defaultComparer")?;
    Ok(Some(ReferenceConstructor{owner,key:*key,value:*value,comparer,equality_owner,cached_default}))
}

impl ManagedObjects {
    pub(crate) fn bind_v29_litmotion_dictionary_constructor(
        &mut self,vm:&mut ImageRuntime,types:&RegisteredTypes, class_slot:u32, method_slot:u32,
    )->Result<Option<MethodHandle>>{
        let Some(plan)=litmotion_constructor(types,class_slot,method_slot)? else{return Ok(None)};
        let dict=UsageIdentity::GenericClass{type_def:plan.owner,arguments:vec![plan.key,plan.value]};
        let comparator=UsageIdentity::GenericClass{type_def:plan.comparer,arguments:vec![plan.key]};
        let equality=UsageIdentity::GenericClass{type_def:plan.equality_owner,arguments:vec![plan.key]};
        let key=(plan.equality_owner,plan.cached_default,Some(plan.key));
        let m=&types.metadata;
        let (_,_,_,comparer_fields)=m.layout_owner(plan.comparer)?;
        let (_,_,_,base_fields)=m.layout_owner(plan.equality_owner)?;
        ensure!(comparer_fields.len()==0
            && base_fields.map(|row|m.layout_field(row)).collect::<Result<Vec<_>>>()?
                .iter().all(|(_,_,tok)|*tok==plan.cached_default)
            && m.class_initializer_index(plan.comparer)?.is_none()
            && m.class_initializer_index(plan.equality_owner)?.is_none(),
            "unsupported instance fields or class initialization in comparer hierarchy");
        let object=m.named_type("mscorlib","System","Object")?;
        let mut assignable=HashSet::new();
        assignable.insert(UsageIdentity::Class{type_def:object});
        assignable.insert(comparator.clone());
        assignable.insert(equality);
        let shape=Arc::new(Shape{owner:plan.comparer,payload:0,references:0,fields:vec![],assignable,
            charge:HEADER as usize+std::mem::size_of::<Instance>()});
        let store=self.store.clone();
        let shared=vm.shared_runtime();
        let mut rt=shared.lock()?;
        self.bind_domain(rt.heap.id(),types)?;
        Ok(Some(rt.define_scalar_callback(1,false,Arc::new(move|runtime,a|{
            let id=a[0].as_i32()?;
            let belongs=|s:&Store| s.instances.get(&id).is_some_and(|o|o.shape.owner==plan.owner
                && o.shape.assignable.contains(&dict));
            let cached={
                let st=lock(&store)?;
                if st.heap_id!=Some(runtime.heap.id()) || !belongs(&st){
                    return Err(clr::Error::Host("foreign or mismatched v29 Dictionary constructor receiver".into()));
                }
                st.statics.get(&key).map(|r|r.object())
            };
            if let Some(reference)=cached {
                let st=lock(&store)?;
                if !st.tickets.get(&reference).and_then(|id|st.instances.get(id))
                    .is_some_and(|o|o.shape.assignable.contains(&comparator)) {
                    return Err(clr::Error::Host("foreign v29 EqualityComparer default".into()));
                }
            } else {
                // The exact verified reference-type fallback allocates an
                // ObjectEqualityComparer and its base constructor is empty.
                let cmp=allocate(runtime,&store,&shape,None)?;
                let reference=lock(&store)?.instances.get(&cmp)
                    .ok_or_else(||clr::Error::Host("missing constructed v29 comparer".into()))?.root.object();
                let root=runtime.root(reference)?;
                let mut st=lock(&store)?;
                st.statics.try_reserve(1).map_err(limit)?;
                st.statics.entry(key).or_insert(root);
            }
            let st=lock(&store)?;
            let receiver=st.instances.get(&id).ok_or_else(||clr::Error::Host("missing v29 Dictionary".into()))?;
            let field=receiver.shape.fields.iter().find(|s|s.owner==plan.owner && s.offset==0x30)
                .and_then(|s|s.reference).ok_or_else(||clr::Error::Host("untraced v29 Dictionary comparer".into()))?;
            let ObjectData::Array{elements,..}=runtime.heap.get_mut(receiver.root.object())? else {
                return Err(clr::Error::Host("missing v29 Dictionary object layout".into()));
            };
            // Original zero-capacity constructor did call get_Default;
            // its incoming NULL comparer is different from that object.
            elements.set(field,Value::Null)?;
            Ok(None)
        }))?))
    }
}
