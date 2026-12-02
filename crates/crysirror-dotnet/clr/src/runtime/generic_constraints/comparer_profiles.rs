// Independently observed CoreCLR 8.0.22 comparer type constraints.
use super::IntrinsicParameter;
pub(super) fn parameters(name: &str) -> Option<&'static [IntrinsicParameter]> { traits(name).map(|_| &[][..]) }
pub(super) fn traits(name: &str) -> Option<u8> { Some(match name {
    "System.Collections.CaseInsensitiveComparer" => 8,
    "System.Collections.CaseInsensitiveHashCodeProvider" => 8,
    "System.Collections.StructuralComparer" => 8,
    "System.Collections.StructuralEqualityComparer" => 8,
    _ => return None,
}) }
pub(super) fn assembly_name(name: &str) -> Option<&'static str> { Some(match name {
    "System.Collections.CaseInsensitiveComparer" => "System.Collections.NonGeneric, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.Collections.CaseInsensitiveHashCodeProvider" => "System.Collections.NonGeneric, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.Collections.StructuralComparer" => "System.Collections, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    "System.Collections.StructuralEqualityComparer" => "System.Collections, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    _ => return None,
}) }
