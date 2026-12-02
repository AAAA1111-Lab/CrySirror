// Independently captured CoreCLR 8.0.22 compression metadata.
// This records type identity and constraints; it does not certify method execution.
use super::IntrinsicParameter;
pub(super) fn parameters(name: &str) -> Option<&'static [IntrinsicParameter]> {
    match name {
        _ => traits(name).map(|_| &[][..]),
    }
}
pub(super) fn traits(name: &str) -> Option<u8> {
    Some(match name {
        "System.IO.Compression.BrotliStream" => 0,
        "System.IO.Compression.CompressionLevel" => 12,
        "System.IO.Compression.CompressionMode" => 12,
        "System.IO.Compression.DeflateStream" => 0,
        "System.IO.Compression.GZipStream" => 0,
        "System.IO.Compression.ZLibStream" => 0,
        "System.IO.Compression.ZipArchive" => 0,
        "System.IO.Compression.ZipArchiveEntry" => 0,
        "System.IO.Compression.ZipArchiveMode" => 12,
        "System.IO.Compression.ZipFile" => 2,
        "System.IO.Compression.ZipFileExtensions" => 2,
        _ => return None,
    })
}
pub(super) fn assembly_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "System.IO.Compression.BrotliStream" => "System.IO.Compression.Brotli, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.CompressionLevel" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.CompressionMode" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.DeflateStream" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.GZipStream" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.ZLibStream" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.ZipArchive" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.ZipArchiveEntry" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.ZipArchiveMode" => "System.IO.Compression, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.ZipFile" => "System.IO.Compression.ZipFile, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        "System.IO.Compression.ZipFileExtensions" => "System.IO.Compression.ZipFile, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
        _ => return None,
    })
}
