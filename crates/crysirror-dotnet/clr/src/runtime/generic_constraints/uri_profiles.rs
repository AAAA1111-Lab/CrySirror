// Independently observed CoreCLR 8.0.22 URI type constraints.
use super::IntrinsicParameter;
pub(super) fn parameters(name: &str) -> Option<&'static [IntrinsicParameter]> { traits(name).map(|_| &[][..]) }
pub(super) fn traits(name: &str) -> Option<u8> { Some(match name {
    "System.Uri" => 0,
    "System.UriBuilder" => 8,
    "System.UriComponents" => 12,
    "System.UriCreationOptions" => 12,
    "System.UriFormat" => 12,
    "System.UriFormatException" => 8,
    "System.UriHostNameType" => 12,
    "System.UriKind" => 12,
    "System.UriPartial" => 12,
    _ => return None,
}) }
pub(super) fn assembly_name(name: &str) -> Option<&'static str> { Some(match name {
    "System.Uri" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriBuilder" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriComponents" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriCreationOptions" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriFormat" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriFormatException" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriHostNameType" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriKind" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.UriPartial" => "System.Private.Uri, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    _ => return None,
}) }
