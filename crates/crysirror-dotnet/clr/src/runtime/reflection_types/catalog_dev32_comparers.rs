// Independently observed CoreCLR 8.0.22 comparer metadata.
// Type identity is not proof that every member executes.
use super::{Descriptor::*, IntrinsicMetadata};

const RECORDS: &[IntrinsicMetadata] = &[
    IntrinsicMetadata { name: "System.Collections.CaseInsensitiveComparer", assembly: "System.Collections.NonGeneric, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a", attributes: 1048577, token: 33554436, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[Named("System.Collections.IComparer")], nested: &[] },
    IntrinsicMetadata { name: "System.Collections.CaseInsensitiveHashCodeProvider", assembly: "System.Collections.NonGeneric, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a", attributes: 1048577, token: 33554437, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[Named("System.Collections.IHashCodeProvider")], nested: &[] },
    IntrinsicMetadata { name: "System.Collections.StructuralComparer", assembly: "System.Collections, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a", attributes: 1048832, token: 33554440, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[Named("System.Collections.IComparer")], nested: &[] },
    IntrinsicMetadata { name: "System.Collections.StructuralEqualityComparer", assembly: "System.Collections, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a", attributes: 1048832, token: 33554439, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[Named("System.Collections.IEqualityComparer")], nested: &[] },
];
pub(super) fn get(name: &str, assembly: &str) -> Option<&'static IntrinsicMetadata> {
    RECORDS.binary_search_by(|r| (r.name, r.assembly).cmp(&(name, assembly))).ok().map(|i| &RECORDS[i])
}
pub(super) fn enum_storage(_: &str, _: &str) -> Option<&'static str> { None }
pub(super) fn enum_entries(_: &str, _: &str) -> Option<(bool, u32, &'static [(&'static str, u64)])> { None }
