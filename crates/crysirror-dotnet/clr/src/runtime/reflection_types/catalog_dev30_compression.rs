// Actual CoreCLR 8.0.22 metadata; not proof of executing every catalogued type.
use super::{Descriptor::*, IntrinsicMetadata};

const RECORDS: &[IntrinsicMetadata] = &[
    IntrinsicMetadata { name: "System.IO.Compression.BrotliStream", assembly: "System.IO.Compression.Brotli, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048833, token: 33554441, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.IO.Stream")), declaring: None, interfaces: &[Named("System.IDisposable"), Named("System.IAsyncDisposable")], nested: &["System.IO.Compression.BrotliStream+<<ReadAsync>g__Core|25_0>d", "System.IO.Compression.BrotliStream+<DisposeAsync>d__39", "System.IO.Compression.BrotliStream+<FlushAsyncCore>d__14", "System.IO.Compression.BrotliStream+<WriteAsyncMemoryCore>d__11"] },
    IntrinsicMetadata { name: "System.IO.Compression.CompressionLevel", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 257, token: 33554493, primitive: false, is_enum: true, value_type: true, generic_tokens: &[], base: Some(Named("System.Enum")), declaring: None, interfaces: &[Named("System.IComparable"), Named("System.ISpanFormattable"), Named("System.IFormattable"), Named("System.IConvertible")], nested: &[] },
    IntrinsicMetadata { name: "System.IO.Compression.CompressionMode", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 257, token: 33554494, primitive: false, is_enum: true, value_type: true, generic_tokens: &[], base: Some(Named("System.Enum")), declaring: None, interfaces: &[Named("System.IComparable"), Named("System.ISpanFormattable"), Named("System.IFormattable"), Named("System.IConvertible")], nested: &[] },
    IntrinsicMetadata { name: "System.IO.Compression.DeflateStream", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048577, token: 33554472, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.IO.Stream")), declaring: None, interfaces: &[Named("System.IDisposable"), Named("System.IAsyncDisposable")], nested: &["System.IO.Compression.DeflateStream+CopyToStream", "System.IO.Compression.DeflateStream+<<DisposeAsync>g__Core|61_0>d", "System.IO.Compression.DeflateStream+<<FlushAsync>g__Core|33_0>d", "System.IO.Compression.DeflateStream+<<ReadAsyncMemory>g__Core|51_0>d", "System.IO.Compression.DeflateStream+<<WriteAsyncMemory>g__Core|66_0>d", "System.IO.Compression.DeflateStream+<PurgeBuffersAsync>d__59", "System.IO.Compression.DeflateStream+<WriteDeflaterOutputAsync>d__67"] },
    IntrinsicMetadata { name: "System.IO.Compression.GZipStream", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048577, token: 33554496, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.IO.Stream")), declaring: None, interfaces: &[Named("System.IDisposable"), Named("System.IAsyncDisposable")], nested: &[] },
    IntrinsicMetadata { name: "System.IO.Compression.ZLibStream", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048833, token: 33554498, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.IO.Stream")), declaring: None, interfaces: &[Named("System.IDisposable"), Named("System.IAsyncDisposable")], nested: &[] },
    IntrinsicMetadata { name: "System.IO.Compression.ZipArchive", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048577, token: 33554438, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[Named("System.IDisposable")], nested: &[] },
    IntrinsicMetadata { name: "System.IO.Compression.ZipArchiveEntry", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048577, token: 33554439, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[], nested: &["System.IO.Compression.ZipArchiveEntry+DirectToArchiveWriterStream", "System.IO.Compression.ZipArchiveEntry+BitFlagValues", "System.IO.Compression.ZipArchiveEntry+CompressionMethodValues", "System.IO.Compression.ZipArchiveEntry+<>c"] },
    IntrinsicMetadata { name: "System.IO.Compression.ZipArchiveMode", assembly: "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 257, token: 33554445, primitive: false, is_enum: true, value_type: true, generic_tokens: &[], base: Some(Named("System.Enum")), declaring: None, interfaces: &[Named("System.IComparable"), Named("System.ISpanFormattable"), Named("System.IFormattable"), Named("System.IConvertible")], nested: &[] },
    IntrinsicMetadata { name: "System.IO.Compression.ZipFile", assembly: "System.IO.Compression.ZipFile, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048961, token: 33554444, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[], nested: &["System.IO.Compression.ZipFile+CreateEntryType", "System.IO.Compression.ZipFile+<>c"] },
    IntrinsicMetadata { name: "System.IO.Compression.ZipFileExtensions", assembly: "System.IO.Compression.ZipFile, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089", attributes: 1048961, token: 33554447, primitive: false, is_enum: false, value_type: false, generic_tokens: &[], base: Some(Named("System.Object")), declaring: None, interfaces: &[], nested: &[] },
];

pub(super) fn get(name: &str, assembly: &str) -> Option<&'static IntrinsicMetadata> {
    RECORDS.binary_search_by(|r| (r.name, r.assembly).cmp(&(name, assembly))).ok().map(|i| &RECORDS[i])
}

pub(super) fn enum_storage(name: &str, assembly: &str) -> Option<&'static str> {
    Some(match (name, assembly) {
        ("System.IO.Compression.CompressionLevel", "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089") => "System.Int32",
        ("System.IO.Compression.CompressionMode", "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089") => "System.Int32",
        ("System.IO.Compression.ZipArchiveMode", "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089") => "System.Int32",
        _ => return None,
    })
}

pub(super) fn enum_entries(name: &str, assembly: &str) -> Option<(bool, u32, &'static [(&'static str, u64)])> {
    Some(match (name, assembly) {
        ("System.IO.Compression.CompressionLevel", "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089") => (false, 8, &[("Optimal", 0), ("Fastest", 1), ("NoCompression", 2), ("SmallestSize", 3)]),
        ("System.IO.Compression.CompressionMode", "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089") => (false, 8, &[("Decompress", 0), ("Compress", 1)]),
        ("System.IO.Compression.ZipArchiveMode", "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089") => (false, 8, &[("Read", 0), ("Create", 1), ("Update", 2)]),
        _ => return None,
    })
}
