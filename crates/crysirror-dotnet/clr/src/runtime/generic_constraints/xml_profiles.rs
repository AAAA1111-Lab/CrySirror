// Independently captured CoreCLR 8.0.22 XML metadata.
// This records type identity and constraints; it does not certify method execution.
use super::IntrinsicParameter;
pub(super) fn parameters(name: &str) -> Option<&'static [IntrinsicParameter]> {
    match name {
        _ => traits(name).map(|_| &[][..]),
    }
}
pub(super) fn traits(name: &str) -> Option<u8> {
    Some(match name {
        "System.Xml.ConformanceLevel" => 12,
        "System.Xml.DtdProcessing" => 12,
        "System.Xml.IXmlLineInfo" => 3,
        "System.Xml.IXmlNamespaceResolver" => 3,
        "System.Xml.NameTable" => 8,
        "System.Xml.NamespaceHandling" => 12,
        "System.Xml.NewLineHandling" => 12,
        "System.Xml.ReadState" => 12,
        "System.Xml.ValidationType" => 12,
        "System.Xml.WriteState" => 12,
        "System.Xml.XmlConvert" => 8,
        "System.Xml.XmlException" => 8,
        "System.Xml.XmlNameTable" => 2,
        "System.Xml.XmlNamespaceScope" => 12,
        "System.Xml.XmlNodeType" => 12,
        "System.Xml.XmlReader" => 2,
        "System.Xml.XmlReaderSettings" => 8,
        "System.Xml.XmlSpace" => 12,
        "System.Xml.XmlTextReaderImpl" => 0,
        "System.Xml.XmlWellFormedWriter" => 0,
        "System.Xml.XmlWriter" => 2,
        "System.Xml.XmlWriterSettings" => 8,
        _ => return None,
    })
}
pub(super) fn assembly_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "System.Xml.ConformanceLevel" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.DtdProcessing" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.IXmlLineInfo" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.IXmlNamespaceResolver" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.NameTable" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.NamespaceHandling" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.NewLineHandling" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.ReadState" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.ValidationType" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.WriteState" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlConvert" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlException" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlNameTable" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlNamespaceScope" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlNodeType" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlReader" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlReaderSettings" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlSpace" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlTextReaderImpl" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlWellFormedWriter" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlWriter" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        "System.Xml.XmlWriterSettings" => "System.Private.Xml, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51",
        _ => return None,
    })
}
