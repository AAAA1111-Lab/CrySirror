//! Independently recorded descriptors for selected foundational BCL families.
//! Discovery records signatures; executable support is assessed separately.
use super::*;
use crate::metadata::{Constant,PropertyDef};
mod records;
mod enum_records;
use records::{METHODS,PROPERTIES};

const METHOD_BASE:u32=0x06ec_3500;
const PROPERTY_BASE:u32=0x17ec_3500;
pub(super) fn shape_known(name:&str)->bool {
    matches!(name,"System.TimeSpan"|"System.Globalization.TimeSpanStyles"|
        "System.DateTime"|"System.DateTimeOffset"|"System.TimeZoneInfo"|
        "System.Globalization.ThaiBuddhistCalendar"|"System.Globalization.KoreanCalendar"|
        "System.Globalization.TaiwanCalendar"|"System.Globalization.JapaneseCalendar"|
        "System.Collections.BitArray"|"System.Collections.BitArray+BitArrayEnumeratorSimple"|
        "System.Text.Encoding"|"System.Text.Encoder"|"System.Text.Decoder"|
        "System.Text.UTF8Encoding"|"System.Text.UnicodeEncoding"|"System.Text.UTF32Encoding"|"System.Text.ASCIIEncoding")
}
pub(super) fn enum_entries(name:&str)->Option<(bool,u32,&'static [(&'static str,u64)])>{
    (name=="System.Globalization.TimeSpanStyles").then_some(enum_records::TIMESPAN_STYLES)
}
enum Sig {
    Named(&'static str,bool),
    Array(&'static Sig),
    ByRef(&'static Sig),
    Pointer(&'static Sig),
    Generic(&'static str,bool,&'static [Sig]),
}
enum DefaultValue { Null,Bool(bool),Int(i32) }
struct ParameterRecord {
    name:Option<&'static str>,token:u32,flags:u16,ty:Sig,constant:Option<DefaultValue>,
}
struct MethodRecord {
    owner:&'static str,name:&'static str,token:u32,flags:u16,impl_flags:u16,
    instance:bool,returned:Sig,return_parameter:Option<ParameterRecord>,parameters:&'static [ParameterRecord],
}
struct PropertyRecord {
    owner:&'static str,name:&'static str,token:u32,flags:u16,instance:bool,ty:Sig,
    getter:u32,setter:u32,parameters:&'static [ParameterRecord],
}
fn method_record(method:&MethodHandle)->Option<&'static MethodRecord> {
    if method.assembly!=usize::MAX{return None;}
    METHODS.get(method.token.checked_sub(METHOD_BASE)? as usize)
}
impl Runtime {
    fn bcl_register_signature(&mut self,sig:&Sig) {
        match sig {
            Sig::Named(name,_)=>{self.builtin_type(name);}
            Sig::Array(element)|Sig::ByRef(element)|Sig::Pointer(element)=>self.bcl_register_signature(element),
            Sig::Generic(name,_,args)=>{self.builtin_type(name);for arg in *args{self.bcl_register_signature(arg);}}
        }
    }
    fn bcl_signature(&self,sig:&Sig)->Result<TypeSig> {
        Ok(match sig {
            Sig::Named(name,value)=>match *name {
                "System.Void"=>TypeSig::Void,"System.Boolean"=>TypeSig::Bool,"System.Char"=>TypeSig::Char,
                "System.SByte"=>TypeSig::I1,"System.Byte"=>TypeSig::U1,"System.Int16"=>TypeSig::I2,"System.UInt16"=>TypeSig::U2,
                "System.Int32"=>TypeSig::I4,"System.UInt32"=>TypeSig::U4,"System.Int64"=>TypeSig::I8,"System.UInt64"=>TypeSig::U8,
                "System.Single"=>TypeSig::R4,"System.Double"=>TypeSig::R8,"System.String"=>TypeSig::String,"System.Object"=>TypeSig::Object,
                "System.IntPtr"=>TypeSig::I,"System.UIntPtr"=>TypeSig::U,
                name=>{
                    let token=*self.builtins.get(name).ok_or_else(||invalid("BCL descriptor type is not registered"))?;
                    if *value{TypeSig::ValueType(token)}else{TypeSig::Class(token)}
                }
            },
            Sig::Array(element)=>TypeSig::SzArray(Box::new(self.bcl_signature(element)?)),
            Sig::ByRef(element)=>TypeSig::ByRef(Box::new(self.bcl_signature(element)?)),
            Sig::Pointer(element)=>TypeSig::Ptr(Box::new(self.bcl_signature(element)?)),
            Sig::Generic(name,value,args)=>TypeSig::GenericInst{is_value_type:*value,
                base:*self.builtins.get(*name).ok_or_else(||invalid("BCL generic descriptor type is not registered"))?,
                args:args.iter().map(|a|self.bcl_signature(a)).collect::<Result<_>>()?},
        })
    }
    pub(crate) fn bcl_reflection_known(&self,owner:&TypeHandle)->bool {
        owner.is_builtin() && owner.generic_args.is_empty() && self.base_type_name(owner).is_ok_and(|name|METHODS.iter().any(|r|r.owner==name))
    }
    pub(crate) fn bcl_reflection_members(&mut self,owner:&TypeHandle)->Option<Result<Vec<MethodHandle>>> {
        if !self.bcl_reflection_known(owner){return None;}
        let name=self.base_type_name(owner).ok()?;
        let mut methods=Vec::new();
        for (index,record) in METHODS.iter().enumerate().filter(|(_,r)|r.owner==name){
            self.bcl_register_signature(&record.returned);
            for p in record.parameters{self.bcl_register_signature(&p.ty);}
            methods.push(MethodHandle::new(usize::MAX,METHOD_BASE+index as u32));
        }
        Some(Ok(methods))
    }
    pub(crate) fn bcl_reflection_definition(&self,token:u32)->Option<Result<MethodDef>> {
        let record=METHODS.get(token.checked_sub(METHOD_BASE)? as usize)?;
        Some((||Ok(MethodDef{token,owner:*self.builtins.get(record.owner).ok_or_else(||invalid("BCL method owner is not registered"))?,
            flags:record.flags,impl_flags:record.impl_flags,name:record.name.into(),body:None,
            signature:MethodSig{has_this:record.instance,explicit_this:false,generic_arity:0,
                return_type:self.bcl_signature(&record.returned)?,params:record.parameters.iter().map(|p|self.bcl_signature(&p.ty)).collect::<Result<_>>()?,
                calling_convention:0,sentinel:None}}))())
    }
    pub(crate) fn bcl_reflection_metadata_token(&self,method:&MethodHandle)->Option<u32>{Some(method_record(method)?.token)}
    pub(crate) fn bcl_reflection_parameter_metadata(&self,method:&MethodHandle,sequence:u16)->Option<(u32,Option<&'static str>,u16)>{
        let record=method_record(method)?;
        let p=if sequence==0{record.return_parameter.as_ref()?}else{record.parameters.get(sequence as usize-1)?};
        Some((p.token,p.name,p.flags))
    }
    pub(crate) fn bcl_reflection_parameter_constant(&self,method:&MethodHandle,token:u32)->Option<Constant>{
        let p=method_record(method)?.parameters.iter().find(|p|p.token==token)?;
        Some(match p.constant.as_ref()?{DefaultValue::Null=>Constant::Null,DefaultValue::Bool(v)=>Constant::Bool(*v),DefaultValue::Int(v)=>Constant::I4(*v)})
    }
    pub(crate) fn bcl_reflection_property_members(&mut self,owner:&TypeHandle)->Option<Result<Vec<u32>>>{
        if let Err(error)=self.bcl_reflection_members(owner)?{return Some(Err(error));}
        let name=self.base_type_name(owner).ok()?;
        for property in PROPERTIES.iter().filter(|r|r.owner==name){
            self.bcl_register_signature(&property.ty);for p in property.parameters{self.bcl_register_signature(&p.ty);}
        }
        Some(Ok(PROPERTIES.iter().enumerate().filter(|(_,r)|r.owner==name).map(|(i,_)|PROPERTY_BASE+i as u32).collect()))
    }
    pub(crate) fn bcl_reflection_property_definition(&self,token:u32)->Option<Result<PropertyDef>>{
        let record=PROPERTIES.get(token.checked_sub(PROPERTY_BASE)? as usize)?;
        let accessor=|token:u32|METHODS.iter().position(|m|m.owner==record.owner && m.token==token).map(|i|METHOD_BASE+i as u32);
        Some((||Ok(PropertyDef{token,owner:*self.builtins.get(record.owner).ok_or_else(||invalid("BCL property owner is not registered"))?,
            flags:record.flags,name:record.name.into(),constant:None,
            signature:MethodSig{has_this:record.instance,explicit_this:false,generic_arity:0,
                return_type:self.bcl_signature(&record.ty)?,params:record.parameters.iter().map(|p|self.bcl_signature(&p.ty)).collect::<Result<_>>()?,
                calling_convention:0,sentinel:None},getter:accessor(record.getter),setter:accessor(record.setter),others:Vec::new()}))())
    }
    pub(crate) fn bcl_reflection_property_token(&self,token:u32)->Option<u32>{Some(PROPERTIES.get(token.checked_sub(PROPERTY_BASE)? as usize)?.token)}
}
