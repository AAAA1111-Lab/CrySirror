use super::*;
fn nibble(value:u16)->Option<u8> {Some(match value {48..=57=>(value-48)as u8,65..=70=>(value-55)as u8,97..=102=>(value-87)as u8,_=>return None})}
pub(super) fn call(vm:&mut Runtime,e:&ExternalMethod,args:&[Value],p:&[String],ret:&str)->VmResult<Option<Value>> {
    if e.signature.has_this||e.signature.generic_arity!=0 {return Err(unsupported(e));}
    if e.name=="ToHexString"&&ret==STRING {
        let data=if p==[BYTE_ARRAY]||p==[READ_SPAN] {input(vm,&args[0],&p[0],"inArray")?}
            else if p==[BYTE_ARRAY,INT,INT] {let all=array(vm,&args[0],"inArray")?;let (o,n)=range(vm,&all,&args[1],&args[2],"offset","length")?;all[o..o+n].to_vec()}
            else {return Err(unsupported(e));};
        let length=data.len().checked_mul(2).ok_or_else(||Error::ResourceLimit("hex output length overflow".into()))?;
        vm.heap.check_string_allocation(length)?;work(vm,length)?;
        let mut out=String::new();out.try_reserve_exact(length).map_err(|e|Error::ResourceLimit(e.to_string()))?;
        let alphabet=b"0123456789ABCDEF";for b in data {out.push(alphabet[(b>>4)as usize]as char);out.push(alphabet[(b&15)as usize]as char);}
        return Ok(Some(text(vm,&out)?));
    }
    if e.name=="FromHexString"&&ret==BYTE_ARRAY&&(p==[STRING]||p==[CHAR_SPAN]) {
        let chars=if p==[STRING] {if matches!(args[0],Value::Null) {return Err(argument(vm,"System.ArgumentNullException","s"));}match vm.heap.get(args[0].as_object()?)? {ObjectData::String(chars)=>chars.clone(),_=>return Err(invalid("expected string").into())}}
            else {vm.span_char_text(&args[0])?};
        if chars.len()%2!=0 {return Err(managed("System.FormatException","The input is not a valid hex string as its length is not a multiple of 2.").into());}
        work(vm,chars.len())?;let mut result=Vec::new();result.try_reserve_exact(chars.len()/2).map_err(|e|Error::ResourceLimit(e.to_string()))?;
        for pair in chars.chunks_exact(2) {let a=nibble(pair[0]);let b=nibble(pair[1]);match (a,b) { (Some(a),Some(b))=>result.push(a*16+b),_=>return Err(managed("System.FormatException","The input is not a valid hex string as it contains a non-hex character.").into()) }}
        return Ok(Some(bytes(vm,&result)?));
    }
    Err(unsupported(e))
}
