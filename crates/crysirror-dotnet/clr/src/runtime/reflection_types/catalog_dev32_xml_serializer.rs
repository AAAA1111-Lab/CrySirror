// Actual CoreCLR 8.0.22 metadata; not proof of executing every catalogued type.
use super::{Descriptor::*, IntrinsicMetadata};

const RECORDS: &[IntrinsicMetadata] = &[
    IntrinsicMetadata { name: "System.Xml.Schema.XmlSchemaForm", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 257, token: 33555331, primitive: false, is_enum: true, value_type: true, generic_tokens: &[], base: Some(Named("System.Enum")), declaring: None, interfaces: &[Named("System.IComparable"), Named("System.ISpanFormattable"), Named("System.IFormattable"), Named("System.IConvertible")], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.IXmlSerializable", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048737, token: 33555879, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: None, declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlAnyAttributeAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555977, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlAnyElementAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555978, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlArrayAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555980, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlArrayItemAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555981, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlAttributeAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555983, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlChoiceIdentifierAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555987, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlElementAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555989, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlEnumAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555991, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlIgnoreAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555992, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlIncludeAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555993, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlNamespaceDeclarationsAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33555998, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlRootAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33556005, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlSerializer", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33556041, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[], nested: &["System.Xml.Serialization.XmlSerializer+XmlSerializerMappingKey", "System.Xml.Serialization.XmlSerializer+<>c"] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlTextAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33556047, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
    IntrinsicMetadata { name: "System.Xml.Serialization.XmlTypeAttribute", assembly: "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51", attributes: 1048577, token: 33556048, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Attribute")), declaring: None, interfaces: &[], nested: &[] },
];

pub(super) fn get(name: &str, assembly: &str) -> Option<&'static IntrinsicMetadata> {
    RECORDS.binary_search_by(|r| (r.name, r.assembly).cmp(&(name, assembly))).ok().map(|i| &RECORDS[i])
}

pub(super) fn enum_storage(name: &str, assembly: &str) -> Option<&'static str> {
    Some(match (name, assembly) {
        ("System.Xml.Schema.XmlSchemaForm", "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51") => "System.Int32",
        _ => return None,
    })
}

pub(super) fn enum_entries(name: &str, assembly: &str) -> Option<(bool, u32, &'static [(&'static str, u64)])> {
    Some(match (name, assembly) {
        ("System.Xml.Schema.XmlSchemaForm", "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51") => (false, 8, &[("None", 0), ("Qualified", 1), ("Unqualified", 2)]),
        _ => return None,
    })
}
