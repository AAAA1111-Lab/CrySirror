//! Read locale number symbols from the same explicit ICU pair as collation.
//! Formatting, managed state, validation, and rounding stay in Rust.
use super::*;
use crate::runtime::globalization::numbers::{NumberFormat, NUMBER_NEGATIVE, CURRENCY_POSITIVE, CURRENCY_NEGATIVE, PERCENT_POSITIVE, PERCENT_NEGATIVE};
type NumberOpen=unsafe extern "C" fn(i32,*const u16,i32,*const c_char,*mut c_void,*mut i32)->*mut c_void;
type NumberSymbol=unsafe extern "C" fn(*const c_void,i32,*mut u16,i32,*mut i32)->i32;
type NumberAttribute=unsafe extern "C" fn(*const c_void,i32)->i32;
type NumberPattern=unsafe extern "C" fn(*const c_void,i8,*mut u16,i32,*mut i32)->i32;
pub(super) struct NumberApi{open:NumberOpen,close:Close,symbol:NumberSymbol,pattern:NumberPattern,attribute:NumberAttribute}
pub(super) unsafe fn load(library:&NativeLibrary,suffix:&str)->NativeResult<NumberApi>{ unsafe {
    Ok(NumberApi{open:symbol(library,"unum_open",suffix)?,close:symbol(library,"unum_close",suffix)?,symbol:symbol(library,"unum_getSymbol",suffix)?,pattern:symbol(library,"unum_toPattern",suffix)?,attribute:symbol(library,"unum_getAttribute",suffix)?})
}}
struct Handle{pointer:*mut c_void,close:Close}
impl Drop for Handle{fn drop(&mut self){unsafe{(self.close)(self.pointer)}}}
fn open(api:&NumberApi,name:&CString,style:i32)->Result<Handle>{
    let mut error=0;let pointer=unsafe{(api.open)(style,std::ptr::null(),0,name.as_ptr(),std::ptr::null_mut(),&mut error)};
    if pointer.is_null(){status(error,"number open")?;return Err(Error::Host("ICU number formatter returned null".into()));}
    let handle=Handle{pointer,close:api.close};status(error,"number open")?;Ok(handle)
}
fn buffer(mut action:impl FnMut(*mut u16,i32,*mut i32)->i32)->Result<Vec<u16>>{
    let mut error=0;let need=action(std::ptr::null_mut(),0,&mut error);if error!=15{status(error,"number data length")?;}
    if !(0..=32768).contains(&need){return Err(Error::ResourceLimit("ICU number data exceeds the 32768-unit provider bound".into()));}
    let mut out=vec![0u16;need as usize+1];error=0;let written=action(out.as_mut_ptr(),out.len()as i32,&mut error);status(error,"number data")?;
    if written<0||written>need{return Err(invalid("ICU number data size changed"));}out.truncate(written as usize);Ok(out)
}
fn sym(api:&NumberApi,h:&Handle,kind:i32)->Result<Vec<u16>>{buffer(|p,n,e|unsafe{(api.symbol)(h.pointer,kind,p,n,e)})}
fn groups(api:&NumberApi,h:&Handle)->Vec<i32>{
    let first=unsafe{(api.attribute)(h.pointer,10)};
    let second=unsafe{(api.attribute)(h.pointer,15)};
    if first<=0{vec![0]}else if second>0&&second!=first{vec![first,second]}else{vec![first]}
}
fn pattern(api:&NumberApi,h:&Handle,negative:bool,options:&[&str])->Result<i32>{
    // ICU's rendered affixes contain currency substitutions and automatic
    // currency-spacing. NumberFormatInfo exposes the original pattern index.
    let raw=buffer(|p,n,e|unsafe{(api.pattern)(h.pointer,0,p,n,e)})?;
    let mut patterns=vec![String::new()];let mut quoted=false;let mut digits=false;let mut at=0;
    while at<raw.len(){
        let unit=raw[at];at+=1;
        if unit==39 {if raw.get(at)==Some(&39){patterns.last_mut().unwrap().push('\'');at+=1;}else{quoted=!quoted;}continue;}
        if !quoted&&unit==59{patterns.push(String::new());digits=false;continue;}
        let output=patterns.last_mut().unwrap();
        if !quoted&&matches!(unit,35|48|44|46|64){if !digits{output.push('n');digits=true;}continue;}
        if matches!(unit,0x200e|0x200f|0x061c){continue;}
        if !quoted&&unit==0x00a4 {if !output.ends_with('$'){output.push('$');}continue;}
        if let Some(ch)=char::from_u32(unit as u32){
            if ch.is_whitespace(){
                // .NET's numeric pattern index admits ASCII/NBSP spacing;
                // narrow NBSP in CLDR patterns is ignored by this projection.
                if matches!(unit,0x20|0xa0)&&!output.ends_with(' '){output.push(' ');}
            }else{output.push(ch);}
        }
    }
    let key=if negative {patterns.get(1).cloned().unwrap_or_else(||format!("-{}",patterns[0]))}else{patterns.remove(0)};
    options.iter().position(|&p|p==key).map(|n|n as i32).ok_or_else(||Error::Unsupported(format!("ICU numeric pattern has no .NET index mapping: {key:?}")))
}
pub(crate) fn format(culture:&str)->Result<NumberFormat>{
    let api=&api()?.numbers;let name=native_name(culture)?;let number=open(api,&name,1)?;let currency=open(api,&name,2)?;let percent=open(api,&name,3)?;
    let mut result=NumberFormat::invariant();
    for (slot,kind) in [(0,7),(1,6),(2,0),(3,1),(7,3),(8,12),(11,15),(12,14)]{result.strings[slot]=sym(api,&number,kind)?;}
    result.strings[4]=sym(api,&currency,8)?;result.strings[5]=sym(api,&currency,10)?;result.strings[6]=sym(api,&currency,17)?;
    result.strings[9]=result.strings[2].clone();result.strings[10]=result.strings[3].clone();
    result.strings[13]=result.strings[1].iter().chain(&result.strings[12]).copied().collect();
    result.integers[0]=unsafe{(api.attribute)(number.pointer,6)};result.integers[2]=unsafe{(api.attribute)(currency.pointer,6)};result.integers[5]=result.integers[0];
    result.groups[0]=groups(api,&number);result.groups[1]=groups(api,&currency);result.groups[2]=result.groups[0].clone();
    result.integers[1]=pattern(api,&number,true,&NUMBER_NEGATIVE)?;
    result.integers[3]=pattern(api,&currency,false,&CURRENCY_POSITIVE)?;
    result.integers[4]=pattern(api,&currency,true,&CURRENCY_NEGATIVE)?;
    result.integers[6]=pattern(api,&percent,false,&PERCENT_POSITIVE)?;
    result.integers[7]=pattern(api,&percent,true,&PERCENT_NEGATIVE)?;
    result.native_digits=(0..10).map(|n|sym(api,&number,if n==0{4}else{17+n})).collect::<Result<_>>()?;
    result.integers[8]=super::super::numbers_data::digit_substitution(culture);
    Ok(result)
}
