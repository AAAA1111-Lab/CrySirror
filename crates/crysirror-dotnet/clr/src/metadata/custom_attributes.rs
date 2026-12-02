//! Bounded ECMA-335 II.23.3 custom-attribute value decoding.
//!
//! Resolving an enum name is delegated to the caller: metadata inspection can
//! provide an SRM-style type provider, while the interpreter uses its loaded
//! assembly identities. Decoding never executes an attribute constructor.
use super::{bad, signature::Reader, Constant};
use crate::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttributeType {
    Boolean,
    Char,
    I1,
    U1,
    I2,
    U2,
    I4,
    U4,
    I8,
    U8,
    R4,
    R8,
    String,
    Type,
    Object,
    Enum {
        name: String,
        underlying: Box<AttributeType>,
    },
    Array(Box<AttributeType>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttributeValue {
    pub ty: AttributeType,
    pub value: AttributeValueData,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AttributeValueData {
    Scalar(Constant),
    Type(Option<String>),
    Array(Option<Vec<AttributeValue>>),
    Boxed(Box<AttributeValue>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NamedAttributeArgument {
    pub is_field: bool,
    pub name: String,
    pub value: AttributeValue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedCustomAttribute {
    pub fixed_arguments: Vec<AttributeValue>,
    pub named_arguments: Vec<NamedAttributeArgument>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttributeConstructorArguments {
    pub arguments: Vec<AttributeValue>,
    pub named_count: u16,
    pub named_offset: usize,
}

impl AttributeType {
    fn minimum_size(&self) -> usize {
        match self {
            Self::Char | Self::I2 | Self::U2 => 2,
            Self::I4 | Self::U4 | Self::R4 | Self::Array(_) => 4,
            Self::I8 | Self::U8 | Self::R8 => 8,
            Self::Enum { underlying, .. } => underlying.minimum_size(),
            _ => 1,
        }
    }

    fn valid(&self, depth: usize) -> bool {
        if depth >= 128 {
            return false;
        }
        match self {
            Self::Enum { name, underlying } => {
                !name.is_empty()
                    && matches!(
                        underlying.as_ref(),
                        Self::I1
                            | Self::U1
                            | Self::I2
                            | Self::U2
                            | Self::I4
                            | Self::U4
                            | Self::I8
                            | Self::U8
                    )
            }
            Self::Array(element) => {
                !matches!(element.as_ref(), Self::Array(_)) && element.valid(depth + 1)
            }
            _ => true,
        }
    }
}

fn ser_string(reader: &mut Reader<'_>) -> Result<Option<String>> {
    if reader.bytes.get(reader.pos) == Some(&0xff) {
        reader.u8()?;
        return Ok(None);
    }
    let size = reader.compressed()? as usize;
    let bytes = reader.take(size)?;
    // The runtime's UTF-8 decoder substitutes malformed byte sequences.
    // The byte length still bounds the complete read; no NUL terminator is
    // assumed, so embedded NULs remain part of a string argument.
    Ok(Some(String::from_utf8_lossy(bytes).into_owned()))
}

fn field_type(
    reader: &mut Reader<'_>,
    enum_type: &mut impl FnMut(&str) -> Result<AttributeType>,
    depth: usize,
) -> Result<AttributeType> {
    if depth >= 128 {
        return Err(bad("custom attribute type nesting exceeds 128"));
    }
    let ty = match reader.u8()? {
        2 => AttributeType::Boolean,
        3 => AttributeType::Char,
        4 => AttributeType::I1,
        5 => AttributeType::U1,
        6 => AttributeType::I2,
        7 => AttributeType::U2,
        8 => AttributeType::I4,
        9 => AttributeType::U4,
        10 => AttributeType::I8,
        11 => AttributeType::U8,
        12 => AttributeType::R4,
        13 => AttributeType::R8,
        14 => AttributeType::String,
        0x50 => AttributeType::Type,
        0x51 => AttributeType::Object,
        0x55 => {
            let name = ser_string(reader)?
                .filter(|s| !s.is_empty())
                .ok_or_else(|| bad("custom attribute enum name is empty"))?;
            let resolved = enum_type(&name)?;
            if !matches!(resolved, AttributeType::Enum { .. }) || !resolved.valid(0) {
                return Err(bad(
                    "custom attribute enum name does not identify an integral enum",
                ));
            }
            resolved
        }
        0x1d => AttributeType::Array(Box::new(field_type(reader, enum_type, depth + 1)?)),
        _ => return Err(bad("invalid custom attribute field/property type")),
    };
    if !ty.valid(depth) {
        return Err(bad("invalid custom attribute array/enum type"));
    }
    Ok(ty)
}

fn argument(
    reader: &mut Reader<'_>,
    ty: &AttributeType,
    enum_type: &mut impl FnMut(&str) -> Result<AttributeType>,
    depth: usize,
) -> Result<AttributeValue> {
    if depth >= 128 {
        return Err(bad("custom attribute value nesting exceeds 128"));
    }
    let value = match ty {
        AttributeType::Boolean => AttributeValueData::Scalar(Constant::Bool(reader.u8()? != 0)),
        AttributeType::Char => AttributeValueData::Scalar(Constant::Char(reader.u16()?)),
        AttributeType::I1 => AttributeValueData::Scalar(Constant::I1(reader.u8()? as i8)),
        AttributeType::U1 => AttributeValueData::Scalar(Constant::U1(reader.u8()?)),
        AttributeType::I2 => AttributeValueData::Scalar(Constant::I2(reader.u16()? as i16)),
        AttributeType::U2 => AttributeValueData::Scalar(Constant::U2(reader.u16()?)),
        AttributeType::I4 => AttributeValueData::Scalar(Constant::I4(reader.u32()? as i32)),
        AttributeType::U4 => AttributeValueData::Scalar(Constant::U4(reader.u32()?)),
        AttributeType::I8 => AttributeValueData::Scalar(Constant::I8(reader.u64()? as i64)),
        AttributeType::U8 => AttributeValueData::Scalar(Constant::U8(reader.u64()?)),
        AttributeType::R4 => {
            AttributeValueData::Scalar(Constant::R4(f32::from_bits(reader.u32()?)))
        }
        AttributeType::R8 => {
            AttributeValueData::Scalar(Constant::R8(f64::from_bits(reader.u64()?)))
        }
        AttributeType::String => AttributeValueData::Scalar(match ser_string(reader)? {
            Some(text) => Constant::String(text.encode_utf16().collect()),
            None => Constant::Null,
        }),
        AttributeType::Type => AttributeValueData::Type(ser_string(reader)?),
        AttributeType::Enum { underlying, .. } => {
            argument(reader, underlying, enum_type, depth + 1)?.value
        }
        AttributeType::Object => {
            let actual = field_type(reader, enum_type, depth + 1)?;
            if actual == AttributeType::Object {
                return Err(bad(
                    "custom attribute boxed object has no actual value type",
                ));
            }
            AttributeValueData::Boxed(Box::new(argument(reader, &actual, enum_type, depth + 1)?))
        }
        AttributeType::Array(element) => {
            let count = reader.u32()?;
            if count == u32::MAX {
                AttributeValueData::Array(None)
            } else {
                if count > i32::MAX as u32 {
                    return Err(bad("negative custom attribute array length"));
                }
                let count = usize::try_from(count)
                    .map_err(|_| bad("custom attribute array length overflow"))?;
                if count > reader.remaining() / element.minimum_size() {
                    return Err(bad("custom attribute array exceeds remaining blob"));
                }
                let mut values = Vec::new();
                values
                    .try_reserve_exact(count)
                    .map_err(|_| bad("custom attribute array allocation overflow"))?;
                for _ in 0..count {
                    values.push(argument(reader, element, enum_type, depth + 1)?);
                }
                AttributeValueData::Array(Some(values))
            }
        }
    };
    Ok(AttributeValue {
        ty: ty.clone(),
        value,
    })
}

/// Decode one custom-attribute value using the constructor's declared fixed
/// parameter types. Named enum names are resolved by the supplied provider.
pub fn decode_attribute_constructor(
    bytes: &[u8],
    fixed_types: &[AttributeType],
    mut enum_type: impl FnMut(&str) -> Result<AttributeType>,
) -> Result<AttributeConstructorArguments> {
    if bytes.is_empty() && fixed_types.is_empty() {
        return Ok(AttributeConstructorArguments {
            arguments: Vec::new(),
            named_count: 0,
            named_offset: 0,
        });
    }
    let (fixed_arguments, offset) = decode_attribute_fixed(bytes, fixed_types, &mut enum_type)?;
    let mut reader = Reader::new(bytes);
    reader.pos = offset;
    // CoreCLR's constructor path permits a missing count when fixed arguments
    // end exactly at the blob boundary. A partial count remains malformed.
    let named_count = if reader.remaining() == 0 && !fixed_types.is_empty() {
        0
    } else {
        reader.u16()?
    };
    Ok(AttributeConstructorArguments {
        arguments: fixed_arguments,
        named_count,
        named_offset: reader.pos,
    })
}

/// Decode the prolog and fixed values only, preserving the exact next offset.
/// This is useful for runtime APIs whose historic named-count policy differs
/// from strict ECMA/SRM whole-blob inspection.
pub fn decode_attribute_fixed(
    bytes: &[u8],
    fixed_types: &[AttributeType],
    mut enum_type: impl FnMut(&str) -> Result<AttributeType>,
) -> Result<(Vec<AttributeValue>, usize)> {
    let mut reader = Reader::new(bytes);
    if reader.u16()? != 1 {
        return Err(bad("custom attribute blob is missing the 0x0001 prolog"));
    }
    let mut fixed_arguments = Vec::new();
    for ty in fixed_types {
        if !ty.valid(0) {
            return Err(bad("invalid custom attribute constructor parameter type"));
        }
        fixed_arguments.push(argument(&mut reader, ty, &mut enum_type, 0)?);
    }
    Ok((fixed_arguments, reader.pos))
}

/// Decode one named argument, preserving the next byte offset so a runtime can
/// execute each setter before reading the next serialized argument.
pub fn decode_attribute_named(
    bytes: &[u8],
    offset: usize,
    mut enum_type: impl FnMut(&str) -> Result<AttributeType>,
) -> Result<(NamedAttributeArgument, usize)> {
    if offset > bytes.len() {
        return Err(bad("custom attribute named offset exceeds blob"));
    }
    let mut reader = Reader::new(bytes);
    reader.pos = offset;
    let is_field = match reader.u8()? {
        0x53 => true,
        0x54 => false,
        _ => {
            return Err(bad(
                "custom attribute named argument requires FIELD or PROPERTY",
            ))
        }
    };
    let ty = field_type(&mut reader, &mut enum_type, 0)?;
    let name = ser_string(&mut reader)?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| bad("custom attribute named argument name is empty"))?;
    let value = argument(&mut reader, &ty, &mut enum_type, 0)?;
    Ok((
        NamedAttributeArgument {
            is_field,
            name,
            value,
        },
        reader.pos,
    ))
}

/// Decode the whole value for metadata inspection without executing code.
pub fn decode_custom_attribute(
    bytes: &[u8],
    fixed_types: &[AttributeType],
    mut enum_type: impl FnMut(&str) -> Result<AttributeType>,
) -> Result<DecodedCustomAttribute> {
    let (fixed_arguments, position) = decode_attribute_fixed(bytes, fixed_types, &mut enum_type)?;
    let mut reader = Reader::new(bytes);
    reader.pos = position;
    let named_count = reader.u16()?;
    let mut offset = reader.pos;
    let mut named_arguments = Vec::new();
    for _ in 0..named_count {
        let (argument, next) = decode_attribute_named(bytes, offset, &mut enum_type)?;
        named_arguments.push(argument);
        offset = next;
    }
    if offset != bytes.len() {
        return Err(bad("trailing custom attribute value data"));
    }
    Ok(DecodedCustomAttribute {
        fixed_arguments,
        named_arguments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    fn enum_type(name: &str) -> Result<AttributeType> {
        if name == "E" {
            Ok(AttributeType::Enum {
                name: name.into(),
                underlying: Box::new(AttributeType::I2),
            })
        } else {
            Err(Error::TypeLoad(name.into()))
        }
    }
    #[test]
    fn fixed_primitives_arrays_type_and_null_preserve_ecma_values() {
        let types = [
            AttributeType::Boolean,
            AttributeType::Char,
            AttributeType::I8,
            AttributeType::String,
            AttributeType::Type,
            AttributeType::Array(Box::new(AttributeType::I4)),
            AttributeType::Object,
        ];
        let mut blob = vec![1, 0, 1, 0xa9, 3];
        blob.extend_from_slice(&i64::MIN.to_le_bytes());
        blob.extend_from_slice(&[
            3, b'a', 0, b'z', 0xff, 0xff, 0xff, 0xff, 0xff, 0x55, 1, b'E', 0xf9, 0xff, 0, 0,
        ]);
        let decoded = decode_custom_attribute(&blob, &types, enum_type).unwrap();
        assert_eq!(
            decoded.fixed_arguments[0].value,
            AttributeValueData::Scalar(Constant::Bool(true))
        );
        assert_eq!(
            decoded.fixed_arguments[1].value,
            AttributeValueData::Scalar(Constant::Char(0x03a9))
        );
        assert_eq!(
            decoded.fixed_arguments[2].value,
            AttributeValueData::Scalar(Constant::I8(i64::MIN))
        );
        assert_eq!(
            decoded.fixed_arguments[3].value,
            AttributeValueData::Scalar(Constant::String(vec![97, 0, 122]))
        );
        assert_eq!(
            decoded.fixed_arguments[4].value,
            AttributeValueData::Type(None)
        );
        assert_eq!(
            decoded.fixed_arguments[5].value,
            AttributeValueData::Array(None)
        );
        assert!(
            matches!(&decoded.fixed_arguments[6].value,AttributeValueData::Boxed(v) if v.value==AttributeValueData::Scalar(Constant::I2(-7)))
        );
    }
    #[test]
    fn every_truncated_vector_payload_is_bounded_and_rejected() {
        let mut blob = vec![1, 0, 2, 0, 0, 0];
        blob.extend_from_slice(&7i32.to_le_bytes());
        blob.extend_from_slice(&9i32.to_le_bytes());
        blob.extend_from_slice(&[0, 0]);
        let types = [AttributeType::Array(Box::new(AttributeType::I4))];
        for length in 0..blob.len() {
            assert!(
                matches!(
                    decode_custom_attribute(&blob[..length], &types, enum_type),
                    Err(Error::BadImage(_))
                ),
                "length {length}"
            );
        }
        assert!(decode_custom_attribute(&blob, &types, enum_type).is_ok());
        for count in [0x7fff_ffffu32, 0x8000_0000, 0xffff_fffe] {
            blob[2..6].copy_from_slice(&count.to_le_bytes());
            assert!(matches!(
                decode_custom_attribute(&blob, &types, enum_type),
                Err(Error::BadImage(_))
            ));
        }
    }
    #[test]
    fn strict_metadata_and_runtime_prefix_policies_are_distinct() {
        let fixed = [1, 0, 7, 0, 0, 0];
        assert!(decode_attribute_constructor(&fixed, &[AttributeType::I4], enum_type).is_ok());
        assert!(matches!(
            decode_custom_attribute(&fixed, &[AttributeType::I4], enum_type),
            Err(Error::BadImage(_))
        ));
        assert!(decode_attribute_constructor(&[], &[], enum_type).is_ok());
        assert!(matches!(
            decode_custom_attribute(&[], &[], enum_type),
            Err(Error::BadImage(_))
        ));
        assert!(matches!(
            decode_custom_attribute(&[1, 0, 0, 0, 7], &[], enum_type),
            Err(Error::BadImage(_))
        ));
    }
    #[test]
    fn named_duplicates_remain_visible_to_each_runtime_policy() {
        let mut blob = vec![1, 0, 2, 0];
        for value in [7i32, 9] {
            blob.extend_from_slice(&[0x53, 8, 1, b'F']);
            blob.extend_from_slice(&value.to_le_bytes());
        }
        let decoded = decode_custom_attribute(&blob, &[], enum_type).unwrap();
        assert_eq!(decoded.named_arguments.len(), 2);
        assert_eq!(
            decoded.named_arguments[1].value.value,
            AttributeValueData::Scalar(Constant::I4(9))
        );
        blob[4] = 0x52;
        assert!(matches!(
            decode_custom_attribute(&blob, &[], enum_type),
            Err(Error::BadImage(_))
        ));
    }
    #[test]
    fn boxed_non_enum_and_excessive_depth_never_reach_constructors() {
        let blob = [1, 0, 0x55, 1, b'E', 0, 0, 0, 0];
        assert!(matches!(
            decode_custom_attribute(&blob, &[AttributeType::Object], |_| Ok(
                AttributeType::String
            )),
            Err(Error::BadImage(_))
        ));
        let mut recursive = vec![1, 0];
        for _ in 0..130 {
            recursive.extend_from_slice(&[0x1d, 0x51, 1, 0, 0, 0]);
        }
        recursive.extend_from_slice(&[0x0e, 0xff, 0, 0]);
        assert!(matches!(
            decode_custom_attribute(&recursive, &[AttributeType::Object], enum_type),
            Err(Error::BadImage(_))
        ));
    }
}
