//! Packed, traced BitArray storage. Every mutation has an admitted work budget
//! before publication; constructor/resize allocation failures preserve old data.
use super::*;
#[cfg(test)]
mod tests;

const ARRAY: &str = "System.Collections.BitArray";
const ENUM: &str = "System.Collections.BitArray+BitArrayEnumeratorSimple";
const DATA: u32 = 0xfc35_1001;
const LENGTH: u32 = 0xfc35_1002;
const VERSION: u32 = 0xfc35_1003;
const OWNER: u32 = 0xfc35_1004;
const POSITION: u32 = 0xfc35_1005;
const CURRENT: u32 = 0xfc35_1006;

fn missing() -> Trap {
    managed("System.MissingMethodException", "BitArray member signature differs from its declaration.").into()
}
fn parameter(vm: &mut Runtime, ty: &str, name: &str) -> Trap {
    vm.completion_parameter_error(ty, name)
}
fn out_of_range(vm: &mut Runtime, name: &str) -> Trap {
    parameter(vm, "System.ArgumentOutOfRangeException", name)
}
fn argument() -> Trap {
    managed("System.ArgumentException", "The arguments are not compatible with this BitArray operation.").into()
}
fn state_error() -> Trap {
    managed("System.InvalidOperationException", "The enumeration position or collection version is invalid.").into()
}
fn work(vm: &mut Runtime, count: usize) -> Result<()> {
    vm.steps = vm.steps.checked_add(count as u64)
        .ok_or_else(|| Error::ResourceLimit("BitArray work counter overflow".into()))?;
    if vm.config.max_steps.is_some_and(|max| vm.steps > max) {
        return Err(Error::ResourceLimit("BitArray execution budget".into()));
    }
    Ok(())
}
fn field_value(vm: &Runtime, object: ObjectRef, token: u32) -> Result<Value> {
    match vm.heap.get(object)? {
        ObjectData::Instance { ty, fields } => fields.get(&FieldHandle::new(usize::MAX, token, ty.clone()))
            .cloned().ok_or_else(|| invalid("BitArray state has not been initialized")),
        _ => Err(invalid("BitArray receiver must be an instance")),
    }
}
fn put(vm: &mut Runtime, object: ObjectRef, token: u32, value: Value) -> Result<()> {
    vm.heap.mutate_data(object, |data| match data {
        ObjectData::Instance { ty, fields } => { fields.insert(FieldHandle::new(usize::MAX, token, ty.clone()), value); Ok(()) },
        _ => Err(invalid("BitArray receiver must be an instance")),
    })
}
fn length(vm: &Runtime, object: ObjectRef) -> Result<usize> {
    usize::try_from(field_value(vm, object, LENGTH)?.as_i32()?).map_err(|_| invalid("negative BitArray state length"))
}
fn version(vm: &Runtime, object: ObjectRef) -> Result<i32> {
    field_value(vm, object, VERSION)?.as_i32()
}
fn changed(vm: &mut Runtime, object: ObjectRef) -> Result<()> {
    let value=version(vm, object)?.wrapping_add(1);
    put(vm, object, VERSION, Value::I32(value))
}
fn word_count(length: usize) -> usize { length.div_ceil(32) }
fn data(vm: &Runtime, object: ObjectRef) -> Result<ObjectRef> {
    field_value(vm, object, DATA)?.as_object()
}
fn word(vm: &Runtime, object: ObjectRef, index: usize) -> Result<u32> {
    match vm.heap.get(data(vm, object)?)? {
        ObjectData::Array { elements, .. } => elements.get(index).ok_or_else(|| invalid("BitArray word index"))?.as_i32().map(|x|x as u32),
        _ => Err(invalid("BitArray storage is not an array")),
    }
}
fn allocate_words(vm: &mut Runtime, count: usize, value: u32) -> Result<Vec<Value>> {
    vm.heap.check_array_allocation_for_type(&TypeHandle::builtin(8),count,1,&Value::I32(0))?;
    work(vm,count)?;
    let mut result=Vec::new();
    result.try_reserve_exact(count).map_err(|_| managed("System.OutOfMemoryException","BitArray word allocation"))?;
    result.resize(count,Value::I32(value as i32));
    Ok(result)
}
fn mask_tail(values: &mut [Value], len: usize) -> Result<()> {
    let bits=len%32;
    if bits!=0 {
        if let Some(last)=values.last_mut() { *last=Value::I32(((last.as_i32()? as u32)&((1u32<<bits)-1)) as i32); }
    }
    Ok(())
}
fn publish(vm: &mut Runtime, object: ObjectRef, mut values: Vec<Value>, len: usize, ver: i32) -> Result<()> {
    mask_tail(&mut values,len)?;
    let array=vm.make_array(TypeHandle::builtin(8),values)?;
    vm.heap.mutate_data(object, |data| match data {
        ObjectData::Instance{ty,fields}=>{
            fields.try_reserve(3).map_err(|_| managed("System.OutOfMemoryException","BitArray fields"))?;
            for (token,value) in [(DATA,Value::Object(array)),(LENGTH,Value::I32(len as i32)),(VERSION,Value::I32(ver))]{
                fields.insert(FieldHandle::new(usize::MAX,token,ty.clone()),value);
            }
            Ok(())
        }
        _=>Err(invalid("BitArray receiver must be an instance")),
    })
}
fn object(vm: &mut Runtime, name: &str, values: &[(u32,Value)]) -> Result<ObjectRef> {
    let ty=vm.builtin_type(name);
    let fields=values.iter().map(|(token,value)|(FieldHandle::new(usize::MAX,*token,ty.clone()),value.clone())).collect();
    vm.heap.allocate(ObjectData::Instance{ty,fields})
}
fn copy(vm: &mut Runtime, source: ObjectRef) -> Result<Value> {
    let len=length(vm,source)?;
    let mut words=allocate_words(vm,word_count(len),0)?;
    for (index,value) in words.iter_mut().enumerate() { *value=Value::I32(word(vm,source,index)? as i32); }
    let result=object(vm,ARRAY,&[])?;
    publish(vm,result,words,len,version(vm,source)?)?;
    Ok(Value::Object(result))
}
fn expected_type(vm: &mut Runtime, name: &str) -> Result<TypeHandle> {
    if let Some(name)=name.strip_suffix("[]") {
        let element=vm.builtin_type(name);
        vm.compound_type(element,CompoundTypeKind::Vector)
    } else { Ok(vm.builtin_type(name)) }
}
fn shape(vm: &mut Runtime,e:&ExternalMethod,args:&[Value],parameters:&[&str],returned:&str)->bool {
    if !e.owner.is_builtin() || !e.owner.generic_args.is_empty() { return false; }
    let Ok(parameters)=parameters.iter().map(|s|expected_type(vm,s)).collect::<Result<Vec<_>>>() else { return false; };
    let Ok(returned)=expected_type(vm,returned) else { return false; };
    vm.collection_internal_signature(e,args,&parameters,&returned)
        || vm.async_signature_shape(e,args,true,0,&parameters,&returned)
}
fn check(vm:&mut Runtime,e:&ExternalMethod,args:&[Value],parameters:&[&str],returned:&str)->VmResult<()> {
    if shape(vm,e,args,parameters,returned) { Ok(()) } else { Err(missing()) }
}
fn require_object(vm:&mut Runtime,value:&Value,param:&str)->VmResult<ObjectRef> {
    if matches!(value,Value::Null) { return Err(parameter(vm,"System.ArgumentNullException",param)); }
    Ok(value.as_object()?)
}
fn require_bits(vm:&mut Runtime,value:&Value,param:&str)->VmResult<ObjectRef>{
    let object=require_object(vm,value,param)?;
    let ty=vm.value_type(value)?;
    if !ty.is_builtin() || vm.base_type_name(&ty)?!=ARRAY || !ty.generic_args.is_empty(){
        return Err(invalid("BitArray argument has a different runtime type").into());
    }
    Ok(object)
}
fn bit_index(vm:&mut Runtime,object:ObjectRef,value:&Value)->VmResult<usize> {
    let index=value.as_i32()?;
    if index<0 || index as usize>=length(vm,object)? { return Err(out_of_range(vm,"index")); }
    Ok(index as usize)
}
fn constructors(vm:&mut Runtime,e:&ExternalMethod,args:&[Value])->VmResult<Option<Value>> {
    let receiver=args[0].as_object()?;
    if shape(vm,e,args,&["System.Int32"],"System.Void") || shape(vm,e,args,&["System.Int32","System.Boolean"],"System.Void") {
        let len=args[1].as_i32()?;
        if len<0 { return Err(out_of_range(vm,"length")); }
        let fill=if args.get(2).map(Value::as_i32).transpose()?.unwrap_or(0)!=0 { u32::MAX } else { 0 };
        let values=allocate_words(vm,word_count(len as usize),fill)?;
        publish(vm,receiver,values,len as usize,0)?;
        return Ok(None);
    }
    if shape(vm,e,args,&[ARRAY],"System.Void") {
        let source=require_bits(vm,&args[1],"bits")?;
        let len=length(vm,source)?;
        let mut values=allocate_words(vm,word_count(len),0)?;
        for (index,value) in values.iter_mut().enumerate() { *value=Value::I32(word(vm,source,index)? as i32); }
        publish(vm,receiver,values,len,version(vm,source)?)?;
        return Ok(None);
    }
    let (kind,bits,param)=if shape(vm,e,args,&["System.Boolean[]"],"System.Void") {(2,1,"values")}
        else if shape(vm,e,args,&["System.Byte[]"],"System.Void") {(5,8,"bytes")}
        else if shape(vm,e,args,&["System.Int32[]"],"System.Void") {(8,32,"values")}
        else { return Err(missing()); };
    let source=require_object(vm,&args[1],param)?;
    let (element,count)=match vm.heap.get(source)? {
        ObjectData::Array{element_type,lengths,lower_bounds,elements} if lengths.len()==1 && lower_bounds==&[0] => (element_type.clone(),elements.len()),
        _=>return Err(invalid("BitArray constructor requires its declared vector type").into()),
    };
    if !vm.array_reduced_type_match(&element,&TypeHandle::builtin(kind))? {
        return Err(invalid("BitArray constructor requires its declared vector type").into());
    }
    let len=count.checked_mul(bits).filter(|n|*n<=i32::MAX as usize)
        .ok_or_else(||parameter(vm,"System.ArgumentException",param))?;
    work(vm,count)?;
    let mut values=allocate_words(vm,word_count(len),0)?;
    if let ObjectData::Array{elements,..}=vm.heap.get(source)? {
        for (index,value) in elements.iter().enumerate() {
            let v=value.as_i32()? as u32;
            let offset=index*bits;
            let v=if kind==2 {u32::from(v!=0)} else if kind==5 {v&255} else {v};
            values[offset/32]=Value::I32(((values[offset/32].as_i32()? as u32)|(v<<(offset%32))) as i32);
        }
    }
    publish(vm,receiver,values,len,0)?;
    Ok(None)
}
fn enumerator(vm:&mut Runtime,e:&ExternalMethod,args:&[Value])->VmResult<Option<Value>> {
    let receiver=args[0].as_object()?;
    let owner=vm.base_type_name(&e.owner)?;
    let public=owner==ENUM;
    match e.name.as_str() {
        "Clone" if public || owner=="System.ICloneable"=>{
            check(vm,e,args,&[],"System.Object")?;
            let ty=vm.builtin_type(ENUM);
            let fields=match vm.heap.get(receiver)? {ObjectData::Instance{fields,..}=>fields.clone(),_=>return Err(invalid("BitArray enumerator receiver").into())};
            Ok(Some(Value::Object(vm.heap.allocate(ObjectData::Instance{ty,fields})?)))
        }
        "get_Current" if public || owner=="System.Collections.IEnumerator"=>{
            check(vm,e,args,&[],"System.Object")?;
            let source=field_value(vm,receiver,OWNER)?.as_object()?;
            let position=field_value(vm,receiver,POSITION)?.as_i32()?;
            if position<0 || position as usize>=length(vm,source)? { return Err(state_error()); }
            let value=field_value(vm,receiver,CURRENT)?;
            Ok(Some(Value::Object(vm.heap.allocate(ObjectData::Boxed{ty:TypeHandle::builtin(2),value})?)))
        }
        "MoveNext" | "Reset" if public || owner=="System.Collections.IEnumerator"=>{
            check(vm,e,args,&[],if e.name=="MoveNext" {"System.Boolean"}else{"System.Void"})?;
            let source=field_value(vm,receiver,OWNER)?.as_object()?;
            if version(vm,receiver)?!=version(vm,source)? { return Err(state_error()); }
            if e.name=="Reset" { put(vm,receiver,POSITION,Value::I32(-1))?; return Ok(None); }
            let current=field_value(vm,receiver,POSITION)?.as_i32()?;
            let len=length(vm,source)?;
            let next=current.saturating_add(1);
            let present=(next as usize)<len;
            let position=if present {next}else{len as i32};
            let value=if present {Value::I32(((word(vm,source,next as usize/32)?>>(next as usize%32))&1) as i32)} else {Value::I32(0)};
            put(vm,receiver,POSITION,Value::I32(position))?;
            if present {put(vm,receiver,CURRENT,value)?;}
            Ok(Some(Value::I32(i32::from(present))))
        }
        _=>Err(missing()),
    }
}
fn copy_to(vm:&mut Runtime,source:ObjectRef,destination:&Value,index:&Value)->VmResult<()> {
    let target=require_object(vm,destination,"array")?;
    let offset=index.as_i32()?;
    if offset<0 { return Err(out_of_range(vm,"index")); }
    let (ty,size,valid)=match vm.heap.get(target)? {
        ObjectData::Array{element_type,lengths,lower_bounds,elements} => (element_type.clone(),elements.len(),lengths.len()==1 && lower_bounds==&[0]),
        _=>return Err(parameter(vm,"System.ArgumentException","array")),
    };
    if !valid { return Err(parameter(vm,"System.ArgumentException","array")); }
    let len=length(vm,source)?;
    let unit=if ty==TypeHandle::builtin(2){1}else if vm.array_reduced_type_match(&ty,&TypeHandle::builtin(5))?{8}else if vm.array_reduced_type_match(&ty,&TypeHandle::builtin(8))?{32}else{return Err(parameter(vm,"System.ArgumentException","array"));};
    let count=len.div_ceil(unit);
    if offset as usize>size || count>size-offset as usize {return Err(argument());}
    work(vm,count)?;
    for i in 0..count {
        let start=i*unit;
        let n=word(vm,source,start/32)?>>(start%32);
        let n=if unit==32 {n}else{n&((1u32<<unit)-1)};
        vm.write_byref(&ManagedByRef::ArrayElement{array:target,index:offset as usize+i},Value::I32(n as i32))?;
    }
    Ok(())
}
fn api(vm:&mut Runtime,e:&ExternalMethod,args:&[Value])->VmResult<Option<Value>> {
    let owner=vm.base_type_name(&e.owner)?;
    if e.name==".ctor" && owner==ARRAY {return constructors(vm,e,args);}
    let receiver=args[0].as_object()?;
    let public=owner==ARRAY;
    let collection=owner=="System.Collections.ICollection";
    match e.name.as_str() {
        "get_Length" if public=>{check(vm,e,args,&[],"System.Int32")?;Ok(Some(Value::I32(length(vm,receiver)? as i32)))}
        "get_Count" if public || collection=>{check(vm,e,args,&[],"System.Int32")?;Ok(Some(Value::I32(length(vm,receiver)? as i32)))}
        "get_IsReadOnly" if public=>{check(vm,e,args,&[],"System.Boolean")?;Ok(Some(Value::I32(0)))}
        "get_IsSynchronized" if public || collection=>{check(vm,e,args,&[],"System.Boolean")?;Ok(Some(Value::I32(0)))}
        "get_SyncRoot" if public || collection=>{check(vm,e,args,&[],"System.Object")?;Ok(Some(args[0].clone()))}
        "Get" | "get_Item" if public=>{
            check(vm,e,args,&["System.Int32"],"System.Boolean")?;
            let index=bit_index(vm,receiver,&args[1])?;
            Ok(Some(Value::I32(((word(vm,receiver,index/32)?>>(index%32))&1) as i32)))
        }
        "Set" | "set_Item" if public=>{
            check(vm,e,args,&["System.Int32","System.Boolean"],"System.Void")?;
            let index=bit_index(vm,receiver,&args[1])?;
            let set=args[2].as_i32()?!=0;
            let old=word(vm,receiver,index/32)?;
            let n=if set {old|(1u32<<(index%32))}else{old&!(1u32<<(index%32))};
            let array=data(vm,receiver)?;
            work(vm,1)?;
            vm.write_byref(&ManagedByRef::ArrayElement{array,index:index/32},Value::I32(n as i32))?;
            changed(vm,receiver)?;
            Ok(None)
        }
        "set_Length" if public=>{
            check(vm,e,args,&["System.Int32"],"System.Void")?;
            let n=args[1].as_i32()?;
            if n<0 {return Err(out_of_range(vm,"value"));}
            let len=n as usize;
            let mut values=allocate_words(vm,word_count(len),0)?;
            let count=word_count(length(vm,receiver)?).min(values.len());
            for (i,value) in values.iter_mut().take(count).enumerate(){*value=Value::I32(word(vm,receiver,i)? as i32);}
            publish(vm,receiver,values,len,version(vm,receiver)?.wrapping_add(1))?;
            Ok(None)
        }
        "Clone" if public || owner=="System.ICloneable"=>{check(vm,e,args,&[],"System.Object")?;copy(vm,receiver).map(Some).map_err(Trap::from)}
        "GetEnumerator" if public || owner=="System.Collections.IEnumerable"=>{
            check(vm,e,args,&[],"System.Collections.IEnumerator")?;
            let value=object(vm,ENUM,&[(OWNER,args[0].clone()),(VERSION,Value::I32(version(vm,receiver)?)),(POSITION,Value::I32(-1)),(CURRENT,Value::I32(0))])?;
            Ok(Some(Value::Object(value)))
        }
        "CopyTo" if public || collection=>{check(vm,e,args,&["System.Array","System.Int32"],"System.Void")?;copy_to(vm,receiver,&args[1],&args[2])?;Ok(None)}
        "HasAllSet" | "HasAnySet" if public=>{
            check(vm,e,args,&[],"System.Boolean")?;
            let len=length(vm,receiver)?;
            let all=e.name=="HasAllSet";
            let count=word_count(len);work(vm,count)?;
            for i in 0..count{
                let expected=if i+1==count && len%32!=0{(1u32<<(len%32))-1}else{u32::MAX};
                let current=word(vm,receiver,i)?&expected;
                if (all && current!=expected)||(!all && current!=0){return Ok(Some(Value::I32(i32::from(!all))));}
            }
            Ok(Some(Value::I32(i32::from(all))))
        }
        "Not" | "SetAll" | "And" | "Or" | "Xor" | "LeftShift" | "RightShift" if public=>{
            let method=e.name.as_str();
            let params:&[&str]=match method {"SetAll"=>&["System.Boolean"],"And"|"Or"|"Xor"=>&[ARRAY],"LeftShift"|"RightShift"=>&["System.Int32"],_=>&[]};
            check(vm,e,args,params,if method=="SetAll"{"System.Void"}else{ARRAY})?;
            let len=length(vm,receiver)?;
            let other=if matches!(method,"And"|"Or"|"Xor"){
                let value=require_bits(vm,&args[1],"value")?;
                if length(vm,value)?!=len {return Err(argument());}Some(value)
            }else{None};
            let shift=if matches!(method,"LeftShift"|"RightShift"){
                let count=args[1].as_i32()?;if count<0{return Err(out_of_range(vm,"count"));} count as usize
            }else{0};
            let mut values=allocate_words(vm,word_count(len),0)?;
            let count=values.len();
            let all=method=="SetAll" && args[1].as_i32()?!=0;
            for (i,value) in values.iter_mut().enumerate(){
                let left=word(vm,receiver,i)?;
                let bits=match method {
                    "SetAll"=>if all{u32::MAX}else{0},
                    "Not"=>!left,
                    "And"=>left & word(vm,other.unwrap(),i)?,
                    "Or"=>left | word(vm,other.unwrap(),i)?,
                    "Xor"=>left ^ word(vm,other.unwrap(),i)?,
                    "LeftShift" if shift<len=>{
                        let words=shift/32;let bits=shift%32;
                        if i<words{0}else{let mut n=word(vm,receiver,i-words)?<<bits;
                            if bits!=0 && i>words{n|=word(vm,receiver,i-words-1)?>>(32-bits);}n}
                    }
                    "RightShift" if shift<len=>{
                        let words=shift/32;let bits=shift%32;let at=i+words;
                        if at>=count{0}else{let mut n=word(vm,receiver,at)?>>bits;
                            if bits!=0 && at+1<count{n|=word(vm,receiver,at+1)?<<(32-bits);}n}
                    }
                    _=>0,
                };
                *value=Value::I32(bits as i32);
            }
            publish(vm,receiver,values,len,version(vm,receiver)?.wrapping_add(1))?;
            Ok(if method=="SetAll"{None}else{Some(args[0].clone())})
        }
        _=>Err(missing()),
    }
}

pub(super) fn call(vm:&mut Runtime,e:&ExternalMethod,args:&[Value])->Option<VmResult<Option<Value>>> {
    if !e.owner.is_builtin(){return None;}
    let owner=vm.base_type_name(&e.owner).ok()?;
    let interface=matches!(owner.as_str(),"System.Collections.ICollection"|"System.Collections.IEnumerable"|"System.Collections.IEnumerator"|"System.ICloneable");
    if !matches!(owner.as_str(),ARRAY|ENUM) && !interface {return None;}
    let actual=args.first().and_then(|v|vm.deref(v).ok()).and_then(|v|vm.value_type(&v).ok());
    let name=actual.as_ref().filter(|ty|ty.is_builtin()).and_then(|ty|vm.base_type_name(ty).ok());
    if interface && !matches!(name.as_deref(),Some(ARRAY|ENUM)){return None;}
    Some((||{
        if !e.signature.has_this || args.is_empty() || !e.owner.generic_args.is_empty(){return Err(missing());}
        if !matches!(name.as_deref(),Some(ARRAY|ENUM))
            || owner==ARRAY && name.as_deref()!=Some(ARRAY)
            || owner==ENUM && name.as_deref()!=Some(ENUM){return Err(missing());}
        let mark=vm.transient_roots.len();vm.transient_roots.extend_from_slice(args);
        let result=if name.as_deref()==Some(ENUM){enumerator(vm,e,args)}else{api(vm,e,args)};
        vm.transient_roots.truncate(mark);result
    })())
}
