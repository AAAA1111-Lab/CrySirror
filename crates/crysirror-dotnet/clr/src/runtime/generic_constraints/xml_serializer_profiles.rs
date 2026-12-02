// Independently captured CoreCLR 8.0.22 XML serializer metadata.
// This records type identity and constraints; it does not certify method execution.
use super::IntrinsicParameter;
pub(super) fn parameters(name: &str) -> Option<&'static [IntrinsicParameter]> {
    match name {
        _ => traits(name).map(|_| &[][..]),
    }
}
pub(super) fn traits(name: &str) -> Option<u8> {
    Some(match name {
        "System.Xml.Schema.XmlSchemaForm" => 12,
        "System.Xml.Serialization.IXmlSerializable" => 3,
        "System.Xml.Serialization.XmlAnyAttributeAttribute" => 8,
        "System.Xml.Serialization.XmlAnyElementAttribute" => 8,
        "System.Xml.Serialization.XmlArrayAttribute" => 8,
        "System.Xml.Serialization.XmlArrayItemAttribute" => 8,
        "System.Xml.Serialization.XmlAttributeAttribute" => 8,
        "System.Xml.Serialization.XmlChoiceIdentifierAttribute" => 8,
        "System.Xml.Serialization.XmlElementAttribute" => 8,
        "System.Xml.Serialization.XmlEnumAttribute" => 8,
        "System.Xml.Serialization.XmlIgnoreAttribute" => 8,
        "System.Xml.Serialization.XmlIncludeAttribute" => 0,
        "System.Xml.Serialization.XmlNamespaceDeclarationsAttribute" => 8,
        "System.Xml.Serialization.XmlRootAttribute" => 8,
        "System.Xml.Serialization.XmlSerializer" => 0,
        "System.Xml.Serialization.XmlTextAttribute" => 8,
        "System.Xml.Serialization.XmlTypeAttribute" => 8,
        _ => return None,
    })
}
pub(super) fn assembly_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "System.Xml.Schema.XmlSchemaForm" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.IXmlSerializable" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlAnyAttributeAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlAnyElementAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlArrayAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlArrayItemAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlAttributeAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlChoiceIdentifierAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlElementAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlEnumAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlIgnoreAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlIncludeAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlNamespaceDeclarationsAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlRootAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlSerializer" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlTextAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.Serialization.XmlTypeAttribute" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        _ => return None,
    })
}
