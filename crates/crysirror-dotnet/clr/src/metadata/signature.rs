use super::{bad, Assembly, MemberRefSig, MethodSig, StandaloneSig, TypeSig};
use crate::Result;

pub(super) struct Reader<'a> {
    pub bytes: &'a [u8],
    pub pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| bad("offset overflow"))?;
        let value = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| bad("truncated data"))?;
        self.pos = end;
        Ok(value)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    pub fn index(&mut self, width: usize) -> Result<u32> {
        match width {
            2 => Ok(u32::from(self.u16()?)),
            4 => self.u32(),
            _ => Err(bad("bad index width")),
        }
    }
    pub fn compressed(&mut self) -> Result<u32> {
        let a = self.u8()?;
        if a & 0x80 == 0 {
            return Ok(u32::from(a));
        }
        if a & 0xc0 == 0x80 {
            return Ok((u32::from(a & 0x3f) << 8) | u32::from(self.u8()?));
        }
        if a & 0xe0 == 0xc0 {
            let b = self.take(3)?;
            return Ok((u32::from(a & 0x1f) << 24)
                | (u32::from(b[0]) << 16)
                | (u32::from(b[1]) << 8)
                | u32::from(b[2]));
        }
        Err(bad("invalid compressed integer prefix"))
    }
    fn signed_compressed(&mut self) -> Result<i32> {
        let start = self.pos;
        let value = self.compressed()?;
        let bits = match self.pos - start {
            1 => 6,
            2 => 13,
            4 => 28,
            _ => return Err(bad("invalid signed integer")),
        };
        let mut result = (value >> 1) as i32;
        if value & 1 != 0 {
            result |= !((1i32 << bits) - 1);
        }
        Ok(result)
    }
    pub fn finish(&self) -> Result<()> {
        if self.pos != self.bytes.len() {
            Err(bad("trailing bytes in signature"))
        } else {
            Ok(())
        }
    }
}

pub(super) fn blob_at(heap: &[u8], offset: usize) -> Result<&[u8]> {
    if offset == 0 {
        return Ok(&[]);
    }
    let tail = heap
        .get(offset..)
        .ok_or_else(|| bad("blob heap index outside stream"))?;
    let mut r = Reader::new(tail);
    let len = r.compressed()? as usize;
    r.take(len)
}

fn type_token(encoded: u32) -> Result<u32> {
    let rid = encoded >> 2;
    if rid == 0 || rid > 0x00ff_ffff {
        return Err(bad("invalid type signature token RID"));
    }
    let table = match encoded & 3 {
        0 => 2,
        1 => 1,
        2 => 27,
        _ => return Err(bad("invalid TypeDefOrRef tag")),
    };
    Ok((table << 24) | rid)
}

fn nominal_type_token(encoded: u32) -> Result<u32> {
    let token = type_token(encoded)?;
    if token >> 24 == 27 {
        return Err(bad(
            "nominal signature type must reference TypeDef or TypeRef",
        ));
    }
    Ok(token)
}

// Pinned is retained in the parsed representation. CoreCLR ignores it in a
// number of non-local positions, so its presence alone is not a global error.
fn effective_type(mut value: &TypeSig) -> &TypeSig {
    while let TypeSig::Modified { ty, .. } | TypeSig::Pinned(ty) = value {
        value = ty;
    }
    value
}

fn validate_generic_argument(value: &TypeSig) -> Result<()> {
    if matches!(
        effective_type(value),
        TypeSig::Void
            | TypeSig::ByRef(_)
            | TypeSig::Ptr(_)
            | TypeSig::FnPtr(_)
            | TypeSig::TypedByRef
    ) {
        return Err(bad("invalid generic argument type"));
    }
    validate_type_shape(value)
}

fn validate_method_shape(value: &MethodSig) -> Result<()> {
    validate_type_shape(&value.return_type)?;
    for parameter in &value.params {
        validate_type_shape(parameter)?;
    }
    Ok(())
}

fn validate_type_shape(value: &TypeSig) -> Result<()> {
    match value {
        TypeSig::Ptr(element) | TypeSig::ByRef(element) => {
            if matches!(effective_type(element), TypeSig::ByRef(_)) {
                return Err(bad("pointer or byref cannot contain a byref type"));
            }
            validate_type_shape(element)?;
        }
        TypeSig::Array(element, _) | TypeSig::SzArray(element) => {
            if matches!(
                effective_type(element),
                TypeSig::ByRef(_) | TypeSig::TypedByRef
            ) {
                return Err(bad(
                    "array cannot contain a byref or typed-reference element",
                ));
            }
            validate_type_shape(element)?;
        }
        TypeSig::GenericInst { args, .. } => {
            for argument in args {
                validate_generic_argument(argument)?;
            }
        }
        TypeSig::FnPtr(method) => {
            if method.sentinel.is_some() {
                return Err(bad(
                    "sentinel is not valid in a function-pointer type signature",
                ));
            }
            validate_method_shape(method)?;
        }
        TypeSig::Pinned(element) | TypeSig::Modified { ty: element, .. } => {
            validate_type_shape(element)?;
        }
        _ => (),
    }
    Ok(())
}

// Field storage is checked in its own context. For example, CoreCLR accepts
// void[] in a TypeSpec or unused local, but rejects it in a field signature.
// Function pointer returns begin a new context in which void is legitimate.
fn validate_field_storage(value: &TypeSig) -> Result<()> {
    match value {
        TypeSig::Void => return Err(bad("void is not a field storage type")),
        TypeSig::Ptr(element) if matches!(effective_type(element), TypeSig::Void) => (),
        TypeSig::Ptr(element)
        | TypeSig::ByRef(element)
        | TypeSig::Array(element, _)
        | TypeSig::SzArray(element)
        | TypeSig::Pinned(element)
        | TypeSig::Modified { ty: element, .. } => validate_field_storage(element)?,
        TypeSig::GenericInst { args, .. } => {
            for argument in args {
                validate_field_storage(argument)?;
            }
        }
        _ => (),
    }
    Ok(())
}

fn ty(r: &mut Reader<'_>, depth: usize) -> Result<TypeSig> {
    if depth >= 128 {
        return Err(bad("signature nesting exceeds 128 levels"));
    }
    let next = depth + 1;
    Ok(match r.u8()? {
        0x01 => TypeSig::Void,
        0x02 => TypeSig::Bool,
        0x03 => TypeSig::Char,
        0x04 => TypeSig::I1,
        0x05 => TypeSig::U1,
        0x06 => TypeSig::I2,
        0x07 => TypeSig::U2,
        0x08 => TypeSig::I4,
        0x09 => TypeSig::U4,
        0x0a => TypeSig::I8,
        0x0b => TypeSig::U8,
        0x0c => TypeSig::R4,
        0x0d => TypeSig::R8,
        0x0e => TypeSig::String,
        0x0f => TypeSig::Ptr(Box::new(ty(r, next)?)),
        0x10 => TypeSig::ByRef(Box::new(ty(r, next)?)),
        0x11 => TypeSig::ValueType(nominal_type_token(r.compressed()?)?),
        0x12 => TypeSig::Class(nominal_type_token(r.compressed()?)?),
        0x13 => TypeSig::Var(r.compressed()?),
        0x14 => {
            let element = ty(r, next)?;
            let rank = r.compressed()?;
            if rank == 0 {
                return Err(bad("array signature has zero rank"));
            }
            let sizes = r.compressed()?;
            if sizes > rank || sizes as usize > r.remaining() {
                return Err(bad("invalid array sizes"));
            }
            for _ in 0..sizes {
                r.compressed()?;
            }
            let bounds = r.compressed()?;
            if bounds > rank || bounds as usize > r.remaining() {
                return Err(bad("invalid array lower bounds"));
            }
            for _ in 0..bounds {
                r.signed_compressed()?;
            }
            TypeSig::Array(Box::new(element), rank as usize)
        }
        0x15 => {
            let is_value_type = match r.u8()? {
                0x11 => true,
                0x12 => false,
                _ => return Err(bad("genericinst requires class or valuetype")),
            };
            let base = nominal_type_token(r.compressed()?)?;
            let n = r.compressed()? as usize;
            if n == 0 {
                return Err(bad("generic type instantiation requires an argument"));
            }
            if n > r.remaining() {
                return Err(bad("truncated generic argument list"));
            }
            let mut args = Vec::new();
            for _ in 0..n {
                args.push(ty(r, next)?);
            }
            TypeSig::GenericInst {
                is_value_type,
                base,
                args,
            }
        }
        0x16 => TypeSig::TypedByRef,
        0x18 => TypeSig::I,
        0x19 => TypeSig::U,
        0x1b => TypeSig::FnPtr(Box::new(method(r, next)?)),
        0x1c => TypeSig::Object,
        0x1d => TypeSig::SzArray(Box::new(ty(r, next)?)),
        0x1e => TypeSig::MVar(r.compressed()?),
        tag @ (0x1f | 0x20) => {
            let modifier = type_token(r.compressed()?)?;
            TypeSig::Modified {
                required: tag == 0x1f,
                modifier,
                ty: Box::new(ty(r, next)?),
            }
        }
        0x45 => TypeSig::Pinned(Box::new(ty(r, next)?)),
        tag => return Err(bad(format!("unknown signature element 0x{tag:02x}"))),
    })
}

fn method(r: &mut Reader<'_>, depth: usize) -> Result<MethodSig> {
    if depth >= 128 {
        return Err(bad("signature nesting exceeds 128 levels"));
    }
    let flags = r.u8()?;
    let calling_convention = flags & 0x0f;
    if flags & 0x80 != 0 || !matches!(calling_convention, 0..=5 | 9 | 11) {
        return Err(bad("invalid method calling convention"));
    }
    let has_this = flags & 0x20 != 0;
    let explicit_this = flags & 0x40 != 0;
    if explicit_this && !has_this {
        return Err(bad("explicit-this without has-this"));
    }
    let generic_arity = if flags & 0x10 != 0 {
        let arity = r.compressed()?;
        if arity == 0 {
            return Err(bad("generic method signature has zero arity"));
        }
        arity
    } else {
        0
    };
    let count = r.compressed()? as usize;
    let return_type = ty(r, depth + 1)?;
    if count > r.remaining() {
        return Err(bad("truncated method parameter list"));
    }
    let mut params = Vec::new();
    let mut sentinel = None;
    for index in 0..count {
        if r.bytes.get(r.pos) == Some(&0x41) {
            if sentinel.is_some() || !matches!(calling_convention, 5 | 11) {
                return Err(bad("invalid vararg sentinel"));
            }
            r.u8()?;
            sentinel = Some(index);
        }
        let param = ty(r, depth + 1)?;
        if param.is_void() {
            return Err(bad("void parameter"));
        }
        params.push(param);
    }
    Ok(MethodSig {
        has_this,
        explicit_this,
        generic_arity,
        params,
        return_type,
        calling_convention,
        sentinel,
    })
}

pub(super) fn parse_type(bytes: &[u8]) -> Result<TypeSig> {
    let mut r = Reader::new(bytes);
    let result = ty(&mut r, 0)?;
    r.finish()?;
    validate_type_shape(&result)?;
    Ok(result)
}
pub(super) fn parse_method(bytes: &[u8]) -> Result<MethodSig> {
    let mut r = Reader::new(bytes);
    let result = method(&mut r, 0)?;
    r.finish()?;
    validate_method_shape(&result)?;
    Ok(result)
}

pub(super) fn parse_method_definition(bytes: &[u8]) -> Result<MethodSig> {
    let result = parse_method(bytes)?;
    // Native and explicit-this conventions remain available to standalone
    // call-site/function-pointer signatures, not managed MethodDef headers.
    if !matches!(result.calling_convention, 0 | 5) || result.explicit_this {
        return Err(bad("invalid MethodDef calling convention"));
    }
    Ok(result)
}
pub(super) fn parse_field(bytes: &[u8]) -> Result<TypeSig> {
    let mut r = Reader::new(bytes);
    if r.u8()? != 6 {
        return Err(bad("field signature must begin with 0x06"));
    }
    let result = ty(&mut r, 0)?;
    if result.is_void() {
        return Err(bad("void field"));
    }
    r.finish()?;
    let mut top = &result;
    while let TypeSig::Modified { ty, .. } = top {
        top = ty;
    }
    if matches!(top, TypeSig::Pinned(_)) {
        return Err(bad("pinned is not a field storage declaration"));
    }
    validate_type_shape(&result)?;
    validate_field_storage(&result)?;
    Ok(result)
}
pub(super) fn parse_member(bytes: &[u8]) -> Result<MemberRefSig> {
    if bytes.first() == Some(&6) {
        Ok(MemberRefSig::Field(parse_field(bytes)?))
    } else {
        Ok(MemberRefSig::Method(parse_method(bytes)?))
    }
}
pub(super) fn parse_standalone(bytes: &[u8]) -> Result<StandaloneSig> {
    // Unity Mono player assemblies also retain standalone field signatures.
    // Keep their type so they cannot be used as calli or method-local signatures.
    if bytes.first() == Some(&6) {
        return Ok(StandaloneSig::Field(parse_field(bytes)?));
    }
    if bytes.first() != Some(&7) {
        return Ok(StandaloneSig::Method(parse_method(bytes)?));
    }
    let mut r = Reader::new(bytes);
    r.u8()?;
    let n = r.compressed()? as usize;
    if n > r.remaining() {
        return Err(bad("truncated local variable list"));
    }
    let mut locals = Vec::new();
    for _ in 0..n {
        let local = ty(&mut r, 0)?;
        if local.is_void() {
            return Err(bad("void local"));
        }
        validate_type_shape(&local)?;
        locals.push(local);
    }
    r.finish()?;
    Ok(StandaloneSig::Locals(locals))
}
pub(super) fn parse_method_instantiation(bytes: &[u8]) -> Result<Vec<TypeSig>> {
    let mut r = Reader::new(bytes);
    if r.u8()? != 0x0a {
        return Err(bad("invalid method instantiation signature"));
    }
    let n = r.compressed()? as usize;
    if n == 0 {
        return Err(bad("method instantiation requires an argument"));
    }
    if n > r.remaining() {
        return Err(bad("truncated method instantiation arguments"));
    }
    let mut args = Vec::new();
    for _ in 0..n {
        let argument = ty(&mut r, 0)?;
        validate_generic_argument(&argument)?;
        args.push(argument);
    }
    r.finish()?;
    Ok(args)
}

pub(super) fn validate_method_spec_targets(assembly: &Assembly) -> Result<()> {
    for specification in &assembly.method_specs {
        let signature = match specification.method >> 24 {
            6 => &assembly.method(specification.method)?.signature,
            10 => match &assembly.member_ref(specification.method)?.signature {
                MemberRefSig::Method(signature) => signature,
                MemberRefSig::Field(_) => return Err(bad("MethodSpec targets a field MemberRef")),
            },
            _ => return Err(bad("invalid MethodSpec target kind")),
        };
        if signature.generic_arity == 0
            || signature.generic_arity as usize != specification.args.len()
        {
            return Err(bad(
                "MethodSpec argument count does not match target generic arity",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generic_signature_and_byrefs() {
        let s =
            parse_method(&[0x30, 1, 2, 0x1e, 0, 0x10, 0x08, 0x15, 0x12, 5, 1, 0x13, 0]).unwrap();
        assert!(s.has_this);
        assert_eq!(s.generic_arity, 1);
        assert_eq!(s.return_type, TypeSig::MVar(0));
        assert_eq!(s.params[0], TypeSig::ByRef(Box::new(TypeSig::I4)));
        assert!(matches!(
            &s.params[1],
            TypeSig::GenericInst {
                base: 0x01000001,
                ..
            }
        ));
    }
    #[test]
    fn malformed_signatures_return_errors() {
        for data in [
            &[][..],
            &[0xff][..],
            &[0x00, 0xff][..],
            &[0x15, 0x12, 5, 0xff][..],
        ] {
            assert!(parse_method(data).is_err());
        }
        let mut nested = vec![0x1d; 129];
        nested.push(8);
        assert!(parse_type(&nested).is_err());
        assert!(blob_at(&[0, 0xe0], 1).is_err());
        assert!(parse_method(&[0, 0, 1, 0]).is_err());
    }
    #[test]
    fn array_shape_and_signed_bounds_are_consumed() {
        assert_eq!(
            parse_type(&[0x14, 8, 2, 1, 5, 2, 0x7f, 0]).unwrap(),
            TypeSig::Array(Box::new(TypeSig::I4), 2)
        );
    }
}
