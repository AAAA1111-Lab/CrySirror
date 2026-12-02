//! Exact fixed-width conversion negotiation; arbitrary integers never use f64.
use super::*;
use numeric_types::{Mode,Source};

fn from_u128(magnitude:u128,negative:bool,work:&mut Work)->Result<Integer> {
    let mut words=work.words(4)?;
    for (index,word) in words.iter_mut().enumerate(){*word=(magnitude>>(index*32)) as u32;}
    Ok(Integer::normalized(if negative{-1}else{1},words))
}
fn target_width(name:&str)->Option<(bool,u32)> {
    Some(match name {
        "System.SByte"=>(true,8),"System.Byte"=>(false,8),
        "System.Int16"=>(true,16),"System.UInt16"|"System.Char"=>(false,16),
        "System.Int32"=>(true,32),"System.UInt32"=>(false,32),
        "System.Int64"=>(true,64),"System.UInt64"=>(false,64),
        "System.Int128"=>(true,128),"System.UInt128"=>(false,128),
        "System.IntPtr"=>(true,isize::BITS),"System.UIntPtr"=>(false,usize::BITS),
        _=>return None,
    })
}
fn low_words(integer:&Integer)->u128 {
    integer.words.iter().take(4).enumerate().fold(0u128,|bits,(index,word)|bits | (u128::from(*word)<<(32*index)))
}
fn fixed(integer:&Integer,signed:bool,width:u32,mode:Mode)->Result<u128> {
    let maximum=if signed {(1u128<<(width-1))-1}else if width==128{u128::MAX}else{(1u128<<width)-1};
    let min_magnitude=if signed{1u128<<(width-1)}else{0};
    let magnitude=low_words(integer);
    let too_large=integer.words.len()>4 || magnitude>if integer.sign<0 {min_magnitude}else{maximum};
    if mode==Mode::Checked && too_large {return Err(overflow());}
    if mode==Mode::Saturating && too_large {return Ok(if integer.sign<0 {min_magnitude.wrapping_neg()}else{maximum});}
    Ok(if integer.sign<0{magnitude.wrapping_neg()}else{magnitude})
}
pub(super) fn convert(vm:&mut Runtime,input:&Value,source:&str,target:&str,mode:Mode,work:&mut Work)->Result<Option<Value>> {
    if source!=NAME && target!=NAME {return Ok(None);}
    if target==NAME {
        if source==NAME {let integer=vm.big_integer_operand(input,NAME,work)?;return vm.big_integer_value(integer,work).map(Some);}
        let numeric=match source {
            "System.SByte"|"System.Byte"|"System.Char"|"System.Int16"|"System.UInt16"|"System.Int32"|"System.UInt32"|"System.Int64"|"System.UInt64"|"System.Int128"|"System.UInt128"|"System.IntPtr"|"System.UIntPtr"|"System.Single"|"System.Double"|"System.Decimal"|"System.Half"=>numeric_types::scalar_source(vm,input,source)?,
            _=>return Ok(None),
        };
        let integer=match numeric {
            Source::Signed(number)=>from_u128(number.unsigned_abs(),number<0,work)?,
            Source::Unsigned(number)=>from_u128(number,false,work)?,
            Source::Float(number)=>if number.is_nan() && mode!=Mode::Checked {Integer::zero()}else{Integer::from_f64(number,work)?},
        };
        return vm.big_integer_value(integer,work).map(Some);
    }
    let integer=vm.big_integer_operand(input,NAME,work)?;
    if let Some((signed,width))=target_width(target){
        let bits=fixed(&integer,signed,width,mode)?;
        return numeric_types::scalar_bits(vm,target,bits).map(Some);
    }
    if target=="System.Decimal" {
        let magnitude=low_words(&integer);let maximum=(1u128<<96)-1;
        let magnitude=if integer.words.len()>3 || magnitude>maximum {
            if mode==Mode::Checked{return Err(overflow());}maximum
        }else{magnitude};
        return Ok(Some(decimal::from_integer_words(vm,[magnitude as u32,(magnitude>>32) as u32,(magnitude>>64) as u32],integer.sign<0)));
    }
    let rounded=vm.config.big_integer_float_mode==BigIntegerFloatMode::NearestEven;
    if target=="System.Double" {return Ok(Some(Value::F64(f64::from_bits(integer.ieee_bits(53,11,rounded,work)?))));}
    if target=="System.Single" {return Ok(Some(Value::F32(if rounded {f32::from_bits(integer.ieee_bits(24,8,true,work)? as u32)}else{f64::from_bits(integer.ieee_bits(53,11,false,work)?) as f32})));}
    if target=="System.Half" {
        let double=f64::from_bits(integer.ieee_bits(53,11,rounded,work)?);
        return Ok(Some(numeric_types::half_from_double(vm,double)));
    }
    Ok(None)
}
