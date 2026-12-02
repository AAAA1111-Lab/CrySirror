//! GC descriptors recorded from the independent fixed CoreCLR, with disjoint
//! internal identities. Discovery does not imply support for advanced modes.
use super::*;
use crate::metadata::{Constant, PropertyDef};
#[path = "metadata_records.rs"]
mod records;
use records::{METHODS, PROPERTIES};

const METHOD_BASE: u32 = 0x06ef_3400;
const PROPERTY_BASE: u32 = 0x17ef_3400;

struct ParameterRecord {
    name: &'static str,
    ty: &'static str,
    token: u32,
    flags: u16,
    default_bool: Option<bool>,
}
struct MethodRecord {
    owner: &'static str,
    name: &'static str,
    token: u32,
    flags: u16,
    impl_flags: u16,
    returned: &'static str,
    return_token: u32,
    return_flags: u16,
    parameters: &'static [ParameterRecord],
}
struct PropertyRecord {
    owner: &'static str,
    name: &'static str,
    ty: &'static str,
    token: u32,
    flags: u16,
    getter: u32,
    setter: u32,
}

fn method_record(method: &MethodHandle) -> Option<&'static MethodRecord> {
    if method.assembly != usize::MAX { return None; }
    METHODS.get(method.token.checked_sub(METHOD_BASE)? as usize)
}

impl Runtime {
    pub(crate) fn gc_reflection_members(&mut self, owner: &TypeHandle) -> Option<Result<Vec<MethodHandle>>> {
        if !owner.is_builtin() || !owner.generic_args.is_empty() { return None; }
        let name = self.base_type_name(owner).ok()?;
        if name != GC && name != SETTINGS { return None; }
        let mut methods = Vec::new();
        for (index, record) in METHODS.iter().enumerate().filter(|(_, r)| r.owner == name) {
            self.builtin_type(record.returned);
            for parameter in record.parameters { self.builtin_type(parameter.ty); }
            methods.push(MethodHandle::new(usize::MAX, METHOD_BASE + index as u32));
        }
        Some(Ok(methods))
    }

    fn gc_reflection_signature(&self, name: &str) -> Result<TypeSig> {
        Ok(match name {
            VOID => TypeSig::Void, BOOL => TypeSig::Bool, I32 => TypeSig::I4, I64 => TypeSig::I8,
            "System.Object" => TypeSig::Object,
            name => {
                let token = *self.builtins.get(name)
                    .ok_or_else(|| invalid("GC reflection signature is not registered"))?;
                if is_value_type(name) || name == "System.TimeSpan" { TypeSig::ValueType(token) }
                else { TypeSig::Class(token) }
            }
        })
    }

    pub(crate) fn gc_reflection_definition(&self, token: u32) -> Option<Result<MethodDef>> {
        let record = METHODS.get(token.checked_sub(METHOD_BASE)? as usize)?;
        Some((|| Ok(MethodDef {
            token,
            owner: *self.builtins.get(record.owner).ok_or_else(|| invalid("GC reflection owner is not registered"))?,
            flags: record.flags, impl_flags: record.impl_flags, name: record.name.into(), body: None,
            signature: MethodSig { has_this: false, explicit_this: false, generic_arity: 0,
                params: record.parameters.iter().map(|p| self.gc_reflection_signature(p.ty)).collect::<Result<_>>()?,
                return_type: self.gc_reflection_signature(record.returned)?, calling_convention: 0, sentinel: None },
        }))())
    }

    pub(crate) fn gc_reflection_metadata_token(&self, method: &MethodHandle) -> Option<u32> {
        Some(method_record(method)?.token)
    }

    pub(crate) fn gc_reflection_parameter_metadata(&self, method: &MethodHandle, sequence: u16)
        -> Option<(u32, Option<&'static str>, u16)> {
        let record = method_record(method)?;
        if sequence == 0 { return Some((record.return_token, None, record.return_flags)); }
        let parameter = record.parameters.get(sequence as usize - 1)?;
        Some((parameter.token, Some(parameter.name), parameter.flags))
    }

    pub(crate) fn gc_reflection_parameter_constant(&self, method: &MethodHandle, token: u32) -> Option<Constant> {
        let parameter = method_record(method)?.parameters.iter().find(|p| p.token == token)?;
        parameter.default_bool.map(Constant::Bool)
    }

    pub(crate) fn gc_reflection_property_members(&mut self, owner: &TypeHandle) -> Option<Result<Vec<u32>>> {
        if let Err(error) = self.gc_reflection_members(owner)? { return Some(Err(error)); }
        let name = self.base_type_name(owner).ok()?;
        Some(Ok(PROPERTIES.iter().enumerate().filter(|(_, r)| r.owner == name)
            .map(|(index, _)| PROPERTY_BASE + index as u32).collect()))
    }

    pub(crate) fn gc_reflection_property_definition(&self, token: u32) -> Option<Result<PropertyDef>> {
        let record = PROPERTIES.get(token.checked_sub(PROPERTY_BASE)? as usize)?;
        let accessor = |token: u32| METHODS.iter().position(|method| method.token == token)
            .map(|index| METHOD_BASE + index as u32);
        Some((|| Ok(PropertyDef {
            token, owner: *self.builtins.get(record.owner).ok_or_else(|| invalid("GC property owner is not registered"))?,
            flags: record.flags, name: record.name.into(), constant: None,
            signature: MethodSig { has_this: false, explicit_this: false, generic_arity: 0,
                params: Vec::new(), return_type: self.gc_reflection_signature(record.ty)?, calling_convention: 0, sentinel: None },
            getter: accessor(record.getter), setter: accessor(record.setter), others: Vec::new(),
        }))())
    }

    pub(crate) fn gc_reflection_property_token(&self, token: u32) -> Option<u32> {
        Some(PROPERTIES.get(token.checked_sub(PROPERTY_BASE)? as usize)?.token)
    }
}
