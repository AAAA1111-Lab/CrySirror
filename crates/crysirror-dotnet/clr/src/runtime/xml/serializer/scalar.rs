use super::*;

fn format_error() -> Error { managed("System.FormatException", "The XML value has an invalid format.") }
fn overflow() -> Error { managed("System.OverflowException", "The XML value is outside the range of its type.") }
fn trim(value:&str)->&str { value.trim_matches([' ','\t','\r','\n']) }
fn width(storage:&TypeHandle)->u32 {match storage.token{4|5=>8,6|7=>16,8|9=>32,_=>64}}
fn mask(storage:&TypeHandle)->u64 {let n=width(storage);if n==64{u64::MAX}else{(1u64<<n)-1}}
fn bits(storage:&TypeHandle,value:&Value)->Result<u64>{Ok(if width(storage)<=32{value.as_i32()? as u32 as u64&mask(storage)}else{value.as_i64()? as u64})}
fn enum_value(storage:&TypeHandle,bits:u64)->Value{match storage.token{4=>Value::I32(bits as i8 as i32),5=>Value::I32(bits as u8 as i32),6=>Value::I32(bits as i16 as i32),7=>Value::I32(bits as u16 as i32),8|9=>Value::I32(bits as i32),_=>Value::I64(bits as i64)}}
fn floating(value:f64,single:bool)->String{
    if value.is_nan(){return "NaN".into();}
    if value==f64::INFINITY{return "INF".into();}
    if value==f64::NEG_INFINITY{return "-INF".into();}
    let plain=if single{(value as f32).to_string()}else{value.to_string()};
    let negative=plain.starts_with('-');let unsigned=plain.trim_start_matches('-');
    let decimal=unsigned.find('.').unwrap_or(unsigned.len()) as i32;
    let digits:String=unsigned.chars().filter(|c|*c!='.').collect();
    let leading=digits.bytes().take_while(|b|*b==b'0').count();
    if leading==digits.len(){return if negative{"-0".into()}else{"0".into()};}
    let exponent=decimal-leading as i32-1;
    if (-4..if single{9}else{17}).contains(&exponent){return plain;}
    let significant=digits[leading..].trim_end_matches('0');
    let mut out=if negative{"-".to_owned()}else{String::new()};
    out.push(significant.as_bytes()[0] as char);
    if significant.len()>1{out.push('.');out.push_str(&significant[1..]);}
    out.push('E');out.push(if exponent<0{'-'}else{'+'});out.push_str(&format!("{:02}",exponent.abs()));out
}
fn base64(vm:&mut Runtime,value:Value,encode:bool)->VmResult<Value>{
    let e=ExternalMethod{owner:vm.builtin_type("System.Convert"),name:if encode{"ToBase64String"}else{"FromBase64String"}.into(),
        assembly:usize::MAX,method_token:None,method_args:vec![],signature:MethodSig{has_this:false,explicit_this:false,
        generic_arity:0,calling_convention:0,sentinel:None,
        params:vec![if encode{TypeSig::SzArray(Box::new(TypeSig::U1))}else{TypeSig::String}],
        return_type:if encode{TypeSig::String}else{TypeSig::SzArray(Box::new(TypeSig::U1))}}};
    let result=crate::runtime::base64::call(vm,&e,&[value]).ok_or_else(||invalid("XML base64 bridge"))?;
    match result {
        Ok(Some(v))=>Ok(v),Ok(None)=>Err(invalid("XML base64 bridge returned void").into()),
        Err(Trap::Error(Error::Managed{type_name,..}))if !encode&&type_name=="System.FormatException"=>Err(xml_error("Invalid Base64 content.").into()),
        Err(e)=>Err(e),
    }
}
pub(super) fn render(vm:&mut Runtime,node:&Node,value:&Value)->VmResult<String>{
    work(vm,1)?;
    let raw=if vm.is_value_type(&node.ty)?{vm.unbox_for_type(value.clone(),&node.ty)?}else{value.clone()};
    if let Kind::Enumeration{storage,flags,values}=&node.kind{
        let value=bits(storage,&raw)?;
        if let Some((name,_))=values.iter().find(|(_,bits)|*bits==value){return Ok(name.clone());}
        if !flags{return Err(mapping("Instance validation error: unknown enumeration value.").into());}
        let mut remaining=value;let mut names=Vec::new();
        for (name,bits) in values{
            work(vm,1)?;
            if *bits!=0&&value&*bits==*bits{names.push(name.as_str());remaining&=!*bits;}
        }
        if remaining!=0{return Err(mapping("Instance validation error: unknown flag bits.").into());}
        return Ok(names.join(" "));
    }
    let name=vm.base_type_name(&node.ty)?;
    if name=="System.String" {
        let object=raw.as_object()?;
        let length=match vm.heap.get(object)?{ObjectData::String(units)=>units.len(),_=>return Err(invalid("XML string storage").into())};
        // Admit the complete scalar before copying or converting any payload.
        // At most three UTF-8 bytes are needed for each UTF-16 code unit.
        vm.heap.check_string_allocation(length)?;
        let bytes=length.checked_mul(3).ok_or_else(||Error::ResourceLimit("XML scalar string size overflow".into()))?;
        work(vm,bytes)?;
        let mut out=String::new();
        out.try_reserve_exact(bytes).map_err(|_|Error::ResourceLimit("XML scalar UTF-8 workspace".into()))?;
        let ObjectData::String(units)=vm.heap.get(object)?else{return Err(invalid("XML string storage").into());};
        for character in char::decode_utf16(units.iter().copied()) {
            out.push(character.map_err(|_|xml_error("Invalid UTF-16 in XML input."))?);
        }
        return Ok(out);
    }
    let text=match name.as_str(){
        "System.Boolean"=>if raw.as_i32()?!=0{"true".into()}else{"false".into()},
        "System.Char"|"System.UInt16"=>(raw.as_i32()? as u16).to_string(),
        "System.SByte"=>(raw.as_i32()? as i8).to_string(),"System.Byte"=>(raw.as_i32()? as u8).to_string(),
        "System.Int16"=>(raw.as_i32()? as i16).to_string(),"System.Int32"=>raw.as_i32()?.to_string(),
        "System.UInt32"=>(raw.as_i32()? as u32).to_string(),"System.Int64"=>raw.as_i64()?.to_string(),
        "System.UInt64"=>(raw.as_i64()? as u64).to_string(),"System.Single"=>floating(raw.as_f32()? as f64,true),
        "System.Double"=>floating(raw.as_f64()?,false),
        "System.Decimal"=>vm.decimal_text(&raw)?.ok_or_else(||invalid("XML Decimal storage"))?,
        _ if vm.array_types.get(&node.ty).is_some_and(|(e,_)|*e==TypeHandle::builtin(5))=>{
            let encoded=base64(vm,raw,true)?;vm.transient_roots.push(encoded.clone());text(vm,&encoded)?
        }
        _=>return Err(policy(&format!("scalar {name}")).into()),
    };
    work(vm,text.len())?;vm.heap.check_string_allocation(text.encode_utf16().count())?;Ok(text)
}
fn integer(text:&str,signed:bool,bits:u32)->Result<u64>{
    let text=trim(text);let negative=text.starts_with('-');
    if !signed&&text.starts_with(['+','-']){return Err(format_error());}
    let digits=text.strip_prefix(['+','-']).unwrap_or(text);
    if digits.is_empty()||!digits.bytes().all(|b|b.is_ascii_digit()){return Err(format_error());}
    let magnitude=digits.parse::<u128>().map_err(|_|overflow())?;
    if signed{
        let bound=1u128<<(bits-1);
        if magnitude>if negative{bound}else{bound-1}{return Err(overflow());}
        Ok(if negative{(0u64).wrapping_sub(magnitude as u64)}else{magnitude as u64})
    }else{
        let maximum=if bits==64{u64::MAX as u128}else{(1u128<<bits)-1};
        if negative&&magnitude!=0||magnitude>maximum{return Err(overflow());}Ok(magnitude as u64)
    }
}
fn float(text:&str)->Result<f64>{
    match trim(text){"INF"=>Ok(f64::INFINITY),"-INF"=>Ok(f64::NEG_INFINITY),"NaN"=>Ok(f64::NAN),
        value=>{
            if value.eq_ignore_ascii_case("Infinity")||value.eq_ignore_ascii_case("+Infinity"){return Ok(f64::INFINITY);}
            if value.eq_ignore_ascii_case("-Infinity"){return Ok(f64::NEG_INFINITY);}
            if value.eq_ignore_ascii_case("NaN")||value.eq_ignore_ascii_case("+NaN")||value.eq_ignore_ascii_case("-NaN"){return Ok(f64::NAN);}
            if value.is_empty()||!value.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'+'|b'-'|b'.'|b'e'|b'E')){return Err(format_error());}value.parse().map_err(|_|format_error())}}
}
pub(super) fn parse(vm:&mut Runtime,node:&Node,input:&str)->VmResult<Value>{
    work(vm,input.len().saturating_add(1))?;
    if let Kind::Enumeration{storage,flags,values}=&node.kind{
        let text=trim(input);let names=if *flags{text.split_ascii_whitespace().collect::<Vec<_>>()}else{vec![text]};
        let mut bits=0;
        for name in names{work(vm,values.len())?;let Some((_,value))=values.iter().find(|(n,_)|n==name)else{return Err(mapping("Instance validation error: unknown enumeration name.").into());};bits|=*value;}
        return Ok(enum_value(storage,bits));
    }
    let name=vm.base_type_name(&node.ty)?;
    Ok(match name.as_str(){
        "System.String"=>string(vm,input)?,
        "System.Boolean"=>Value::I32(match trim(input){"true"|"1"=>1,"false"|"0"=>0,_=>return Err(format_error().into())}),
        "System.Char"|"System.UInt16"=>Value::I32(integer(input,false,16)? as u16 as i32),
        "System.SByte"=>Value::I32(integer(input,true,8)? as i8 as i32),"System.Byte"=>Value::I32(integer(input,false,8)? as u8 as i32),
        "System.Int16"=>Value::I32(integer(input,true,16)? as i16 as i32),"System.Int32"=>Value::I32(integer(input,true,32)? as i32),
        "System.UInt32"=>Value::I32(integer(input,false,32)? as i32),"System.Int64"=>Value::I64(integer(input,true,64)? as i64),
        "System.UInt64"=>Value::I64(integer(input,false,64)? as i64),"System.Single"=>Value::F32(float(input)? as f32),"System.Double"=>Value::F64(float(input)?),
        "System.Decimal"=>{
            let text=trim(input);let mut dots=0;let digits=text.strip_prefix(['+','-']).unwrap_or(text);
            if digits.is_empty()||!digits.bytes().all(|b|if b==b'.'{dots+=1;dots<=1}else{b.is_ascii_digit()})||!digits.bytes().any(|b|b.is_ascii_digit()){return Err(format_error().into());}
            vm.decimal_from_json_number(text)?
        }
        _ if vm.array_types.get(&node.ty).is_some_and(|(e,_)|*e==TypeHandle::builtin(5))=>{let value=string(vm,input)?;base64(vm,value,false)?},
        _=>return Err(policy(&format!("scalar {name}")).into()),
    })
}
