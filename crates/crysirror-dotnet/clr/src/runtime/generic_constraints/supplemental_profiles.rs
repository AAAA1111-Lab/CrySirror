//! Additional fixed .NET 8.0.22 framework profiles outside Microsoft.NETCore.App.
//! Trait bits have the same meaning as the generated core reference metadata.
pub(super) fn traits(name: &str) -> Option<u8> {
    Some(match name {
        "System.Text.RegularExpressions.Capture" => 0,
        "System.Text.RegularExpressions.CaptureCollection" => 0,
        "System.Text.RegularExpressions.GeneratedRegexAttribute" => 0,
        "System.Text.RegularExpressions.Group" => 0,
        "System.Text.RegularExpressions.GroupCollection" => 0,
        "System.Text.RegularExpressions.Match" => 0,
        "System.Text.RegularExpressions.MatchCollection" => 0,
        "System.Text.RegularExpressions.MatchEvaluator" => 0,
        "System.Text.RegularExpressions.Regex" => 0,
        "System.Text.RegularExpressions.Regex+ValueMatchEnumerator" => 28,
        "System.Text.RegularExpressions.RegexCompilationInfo" => 0,
        "System.Text.RegularExpressions.RegexMatchTimeoutException" => 8,
        "System.Text.RegularExpressions.RegexOptions" => 12,
        "System.Text.RegularExpressions.RegexParseError" => 12,
        "System.Text.RegularExpressions.RegexParseException" => 0,
        "System.Text.RegularExpressions.RegexRunner" => 2,
        "System.Text.RegularExpressions.RegexRunnerFactory" => 2,
        "System.Text.RegularExpressions.ValueMatch" => 28,

        "System.IO.Pipelines.FlushResult" | "System.IO.Pipelines.ReadResult" => 12,
        "System.IO.Pipelines.IDuplexPipe" => 3,
        "System.IO.Pipelines.Pipe" => 8,
        "System.IO.Pipelines.PipeOptions"
        | "System.IO.Pipelines.StreamPipeReaderOptions"
        | "System.IO.Pipelines.StreamPipeWriterOptions" => 0,
        "System.IO.Pipelines.PipeReader"
        | "System.IO.Pipelines.PipeScheduler"
        | "System.IO.Pipelines.PipeWriter"
        | "System.IO.Pipelines.StreamPipeExtensions" => 2,
        _ => return None,
    })
}
pub(super) fn assembly_name(name: &str) -> Option<&'static str> {
    if !name.starts_with("System.IO.Pipelines.") {
        return traits(name).map(|_|"System.Text.RegularExpressions, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a");
    }
    traits(name).map(|_| {
        "System.IO.Pipelines, Version=8.0.0.0, Culture=neutral, PublicKeyToken=cc7b13ffcd2ddd51"
    })
}
