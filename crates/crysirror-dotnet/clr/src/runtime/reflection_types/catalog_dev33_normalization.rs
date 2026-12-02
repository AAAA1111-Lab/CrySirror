// Independently observed CoreCLR 8.0.22 NormalizationForm metadata.
use super::{Descriptor::*, IntrinsicMetadata};
const RECORDS: &[IntrinsicMetadata] = &[
    IntrinsicMetadata { name: "System.Text.NormalizationForm", assembly: "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e", attributes: 257, token: 33555469, primitive: false, is_enum: true, value_type: true, generic_tokens: &[], base: Some(Named("System.Enum")), declaring: None, interfaces: &[Named("System.IComparable"), Named("System.ISpanFormattable"), Named("System.IFormattable"), Named("System.IConvertible")], nested: &[] },
];
pub(super) fn get(name:&str,assembly:&str)->Option<&'static IntrinsicMetadata>{RECORDS.iter().find(|r|r.name==name&&r.assembly==assembly)}
pub(super) fn enum_entries(name:&str,assembly:&str)->Option<(bool,u32,&'static [(&'static str,u64)])>{get(name,assembly).map(|_|(false,8,&[("FormC", 1), ("FormD", 2), ("FormKC", 5), ("FormKD", 6)][..]))}
pub(super) fn enum_storage(name:&str,assembly:&str)->Option<&'static str>{get(name,assembly).map(|_|"System.Int32")}
