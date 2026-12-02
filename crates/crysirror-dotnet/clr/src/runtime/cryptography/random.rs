use super::*;
pub(super) fn handles(name:&str)->bool {
    matches!(name,RNG|"System.Security.Cryptography.RandomNumberGeneratorImplementation"|"System.Security.Cryptography.RNGCryptoServiceProvider")
}
pub(super) fn fill_os(output:&mut [u8])->VmResult<()> {
    if output.is_empty() {return Ok(());}
    #[cfg(unix)] {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut file|file.read_exact(output))
            .map_err(|e|crypto_error(&format!("OS entropy source failed: {e}")))?;
        return Ok(());
    }
    #[cfg(windows)] {
        #[link(name="bcrypt")]
        unsafe extern "system" {fn BCryptGenRandom(algorithm:*mut std::ffi::c_void,buffer:*mut u8,length:u32,flags:u32)->i32;}
        for chunk in output.chunks_mut(u32::MAX as usize) {
            let status=unsafe {BCryptGenRandom(std::ptr::null_mut(),chunk.as_mut_ptr(),chunk.len() as u32,2)};
            if status<0 {return Err(crypto_error("Operating-system random generation failed."));}
        }
        return Ok(());
    }
    #[cfg(not(any(unix,windows)))] {
        Err(Error::Unsupported("cryptographic entropy requires an enabled operating-system backend".into()).into())
    }
}
pub(super) fn entropy(vm:&mut Runtime,count:usize)->VmResult<Vec<u8>> {
    work(vm,count)?;
    vm.heap.check_array_allocation(count,1,&Value::I32(0))?;
    let mut bytes=Vec::new();bytes.try_reserve_exact(count).map_err(|e|Error::ResourceLimit(e.to_string()))?;bytes.resize(count,0);
    fill_os(&mut bytes)?;Ok(bytes)
}
fn bounded(vm:&mut Runtime,from:i32,to:i32)->VmResult<i32> {
    if from>=to {return Err(argument(vm,"System.ArgumentException",""));}
    let range=(to as u32).wrapping_sub(from as u32).wrapping_sub(1);
    if range==0 {return Ok(from);}
    let mask=u32::MAX>>(range.leading_zeros());
    loop {
        work(vm,4)?;let mut bytes=[0;4];fill_os(&mut bytes)?;
        let result=u32::from_ne_bytes(bytes)&mask;
        if result<=range {return Ok((from as u32).wrapping_add(result) as i32);}
    }
}
fn units(vm:&mut Runtime,text:Vec<u16>)->Result<Value> {
    vm.heap.check_string_allocation(text.len())?;
    let value=Value::Object(vm.heap.allocate(ObjectData::String(text))?);
    vm.transient_roots.push(value.clone());Ok(value)
}
fn nonzero(vm:&mut Runtime,count:usize)->VmResult<Vec<u8>> {
    let mut data=entropy(vm,count)?;
    for byte in &mut data {while *byte==0 {work(vm,1)?;fill_os(std::slice::from_mut(byte))?;}}
    Ok(data)
}
fn generic(vm:&mut Runtime,e:&ExternalMethod,args:&[Value],p:&[String],ret:&str)->VmResult<Option<Value>> {
    if e.method_args.len()!=1||e.signature.generic_arity!=1 {return Err(unsupported(e));}
    let ty=e.method_args[0].clone();let name=vm.type_name(&ty)?;
    let readonly=format!("System.ReadOnlySpan`1[{name}]");let writable=format!("System.Span`1[{name}]");
    if e.name=="Shuffle"&&p==[writable.as_str()]&&ret==VOID {
        let (actual,mut values)=vm.span_elements(&args[0])?;
        if actual!=ty {return Err(unsupported(e));}
        for i in 0..values.len().saturating_sub(1) {let j=bounded(vm,i as i32,values.len() as i32)? as usize;values.swap(i,j);}
        vm.span_write_values(&args[0],0,&values)?;return Ok(None);
    }
    if e.name!="GetItems"||p.len()!=2||p[0]!=readonly {return Err(unsupported(e));}
    let allocated=p[1]==INT&&ret==format!("{name}[]");let in_place=p[1]==writable&&ret==VOID;
    if !(allocated||in_place) {return Err(unsupported(e));}
    let (actual,choices)=vm.span_elements(&args[0])?;if actual!=ty {return Err(unsupported(e));}
    if choices.is_empty() {return Err(argument(vm,"System.ArgumentException","choices"));}
    let count=if allocated {let count=args[1].as_i32()?;if count<0 {return Err(argument(vm,"System.ArgumentOutOfRangeException","length"));}count as usize}
        else {let (actual,_,_,length)=vm.span_parts(&args[1])?;if actual.generic_args!=[ty.clone()] {return Err(unsupported(e));}length as usize};
    work(vm,count)?;
    let mut values=Vec::new();values.try_reserve_exact(count).map_err(|e|Error::ResourceLimit(e.to_string()))?;
    for _ in 0..count {let index=bounded(vm,0,choices.len() as i32)? as usize;values.push(choices[index].clone());}
    if allocated {let value=Value::Object(vm.make_array(ty,values)?);vm.transient_roots.push(value.clone());Ok(Some(value))}
    else {vm.span_write_values(&args[1],0,&values)?;Ok(None)}
}
pub(super) fn call(vm:&mut Runtime,e:&ExternalMethod,args:&[Value],p:&[String],ret:&str,family:&str)->VmResult<Option<Value>> {
    if family==OPERATIONS {
        if e.signature.has_this {return Err(unsupported(e));}
        if e.name=="ZeroMemory"&&p==[SPAN]&&ret==VOID {
            let length=capacity(vm,&args[0])?;work(vm,length)?;write_span(vm,&args[0],&vec![0;length])?;return Ok(None);
        }
        if e.name=="FixedTimeEquals"&&p==[READ_SPAN,READ_SPAN]&&ret==BOOL {
            let left=span(vm,&args[0])?;let right=span(vm,&args[1])?;
            if left.len()!=right.len() {return Ok(Some(Value::I32(0)));}
            work(vm,left.len())?;let mut different=0u8;
            for (left,right) in left.iter().zip(&right) {different|=unsafe {std::ptr::read_volatile(left)^std::ptr::read_volatile(right)};}
            std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
            return Ok(Some(Value::I32(i32::from(different==0))));
        }
        return Err(unsupported(e));
    }
    if !e.signature.has_this {
        if matches!(e.name.as_str(),"Shuffle"|"GetItems") {return generic(vm,e,args,p,ret);}
        if !e.method_args.is_empty() {return Err(unsupported(e));}
        if e.name=="Create"&&p.is_empty()&&ret==RNG {
            let field=FieldHandle::new(usize::MAX,0xfcc6_0100,vm.builtin_type(RNG));
            if let Some(value)=vm.statics.get(&field) {return Ok(Some(value.clone()));}
            let value=new(vm,"System.Security.Cryptography.RandomNumberGeneratorImplementation",&[])?;
            vm.statics.insert(field,value.clone());return Ok(Some(value));
        }
        if e.name=="Fill"&&p==[SPAN]&&ret==VOID {let length=capacity(vm,&args[0])?;let data=entropy(vm,length)?;write_span(vm,&args[0],&data)?;return Ok(None);}
        if e.name=="GetBytes"&&p==[INT]&&ret==BYTE_ARRAY {
            let length=args[0].as_i32()?;if length<0 {return Err(argument(vm,"System.ArgumentOutOfRangeException","count"));}
            let data=entropy(vm,length as usize)?;return Ok(Some(bytes(vm,&data)?));
        }
        if e.name=="GetInt32"&&ret==INT {
            let (from,to)=if p==[INT] {let to=args[0].as_i32()?;if to<=0 {return Err(argument(vm,"System.ArgumentOutOfRangeException","toExclusive"));}(0,to)}
                else if p==[INT,INT] {(args[0].as_i32()?,args[1].as_i32()?)}else{return Err(unsupported(e));};
            return Ok(Some(Value::I32(bounded(vm,from,to)?)));
        }
        if e.name=="GetString"&&p==[CHAR_SPAN,INT]&&ret==STRING {
            let choices=vm.span_char_text(&args[0])?;if choices.is_empty() {return Err(argument(vm,"System.ArgumentException","choices"));}
            let count=args[1].as_i32()?;if count<0 {return Err(argument(vm,"System.ArgumentOutOfRangeException","length"));}
            vm.heap.check_string_allocation(count as usize)?;work(vm,count as usize)?;
            let mut result=Vec::new();result.try_reserve_exact(count as usize).map_err(|e|Error::ResourceLimit(e.to_string()))?;
            for _ in 0..count {result.push(choices[bounded(vm,0,choices.len() as i32)? as usize]);}
            return Ok(Some(units(vm,result)?));
        }
        if e.name=="GetHexString"&&(p==[INT,BOOL]&&ret==STRING||p==["System.Span`1[System.Char]",BOOL]&&ret==VOID) {
            let allocated=ret==STRING;
            let count=if allocated {let n=args[0].as_i32()?;if n<0 {return Err(argument(vm,"System.ArgumentOutOfRangeException","length"));}n as usize}
                else {let (ty,_,_,n)=vm.span_parts(&args[0])?;if ty.generic_args!=[TypeHandle::builtin(3)] {return Err(unsupported(e));}n as usize};
            let choices=if args[1].as_i32()?!=0 {b"0123456789abcdef"}else{b"0123456789ABCDEF"};
            let data=entropy(vm,count)?;let chars:Vec<_>=data.into_iter().map(|b|u16::from(choices[(b&15)as usize])).collect();
            if allocated {return Ok(Some(units(vm,chars)?));}
            vm.span_write_values(&args[0],0,&chars.into_iter().map(|c|Value::I32(i32::from(c))).collect::<Vec<_>>())?;return Ok(None);
        }
        return Err(unsupported(e));
    }
    if e.name==".ctor"&&ret==VOID&&(p.is_empty()||family=="System.Security.Cryptography.RNGCryptoServiceProvider"&&(p==[BYTE_ARRAY]||p==[STRING])) {return Ok(None);}
    if e.name=="Dispose"&&ret==VOID {
        if p.is_empty() {virtual_call(vm,&args[0],RNG,"Dispose",vec![TypeSig::Bool],TypeSig::Void,&[Value::I32(1)])?;super::suppress_finalize(vm,&args[0])?;return Ok(None);}
        if p==[BOOL] {return Ok(None);}
    }
    let plain=e.name=="GetBytes";let non_zero=e.name=="GetNonZeroBytes";
    if !(plain||non_zero)||ret!=VOID {return Err(unsupported(e));}
    let actual=vm.value_type(&vm.deref(&args[0])?)?;
    let guest=!actual.is_builtin();
    let is_span=p==[SPAN];
    let (length,destination,offset)=if is_span {(capacity(vm,&args[1])?,None,0)}
        else if p==[BYTE_ARRAY] {let data=array(vm,&args[1],"data")?;(data.len(),Some(args[1].as_object()?),0)}
        else if plain&&p==[BYTE_ARRAY,INT,INT] {let data=array(vm,&args[1],"data")?;let (offset,count)=range(vm,&data,&args[2],&args[3],"offset","count")?;(count,Some(args[1].as_object()?),offset)}
        else {return Err(unsupported(e));};
    let data=if guest {
        if p==[BYTE_ARRAY] {return Err(if non_zero {managed("System.NotImplementedException","The method or operation is not implemented.").into()}else{unsupported(e)});}
        if length==0&&!is_span {return Ok(None);}
        let buffer=bytes(vm,&vec![0;length])?;
        virtual_call(vm,&args[0],RNG,&e.name,vec![TypeSig::SzArray(Box::new(TypeSig::U1))],TypeSig::Void,&[buffer.clone()])?;
        vm.io_bytes(&buffer)?
    } else if non_zero {nonzero(vm,length)?} else {entropy(vm,length)?};
    if let Some(object)=destination {vm.io_write_array(object,offset,&data)?;} else {write_span(vm,&args[1],&data)?;}
    Ok(None)
}
