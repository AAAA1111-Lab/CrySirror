use std::fmt;

/// An exception crossing a metadata operation that returns [`Error`].
///
/// The private RAII root retains the real managed object (including its inner
/// exception and identity) until the error is consumed or dropped. It does not
/// retain the runtime itself. Diagnostic formatting uses the captured public
/// fields and never dereferences a possibly destroyed runtime.
#[derive(Clone, Debug)]
pub struct RootedManagedException {
    root: crate::heap::RootedObject,
    type_name: String,
    message: String,
    stack_trace: Vec<String>,
}

impl PartialEq for RootedManagedException {
    fn eq(&self, other: &Self) -> bool {
        self.root.object() == other.root.object()
            && self.type_name == other.type_name
            && self.message == other.message
            && self.stack_trace == other.stack_trace
    }
}
impl Eq for RootedManagedException {}

impl RootedManagedException {
    pub(crate) fn object(&self) -> crate::value::ObjectRef {
        self.root.object()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    BadImage(String),
    InvalidProgram(String),
    TypeLoad(String),
    MissingMethod(String),
    MissingField(String),
    Unsupported(String),
    InvalidHandle(String),
    Host(String),
    ResourceLimit(String),
    Io(String),
    Managed {
        type_name: String,
        message: String,
        stack_trace: Vec<String>,
    },
    /// A rooted managed exception retained across an internal `Result` boundary.
    /// Host invocation boundaries still return the diagnostic `Managed` variant.
    ManagedObject(RootedManagedException),
}

impl Error {
    pub(crate) fn rooted_managed(
        root: crate::heap::RootedObject,
        type_name: String,
        message: String,
        stack_trace: Vec<String>,
    ) -> Self {
        Self::ManagedObject(RootedManagedException {
            root,
            type_name,
            message,
            stack_trace,
        })
    }

    pub(crate) fn managed_type_name(&self) -> Option<&str> {
        match self {
            Self::Managed { type_name, .. } => Some(type_name),
            Self::ManagedObject(exception) => Some(&exception.type_name),
            _ => None,
        }
    }

    /// Stable machine-readable category, independent of human-readable wording.
    pub fn category(&self) -> &'static str {
        match self {
            Self::BadImage(_) => "bad_image",
            Self::InvalidProgram(_) => "invalid_program",
            Self::TypeLoad(_) => "type_load",
            Self::MissingMethod(_) => "missing_method",
            Self::MissingField(_) => "missing_field",
            Self::Unsupported(_) => "unsupported",
            Self::InvalidHandle(_) => "invalid_handle",
            Self::Host(_) => "host",
            Self::ResourceLimit(_) => "resource_limit",
            Self::Io(_) => "io",
            Self::Managed { .. } | Self::ManagedObject(_) => "managed",
        }
    }

    /// An owned diagnostic record. Managed frames retain their existing method
    /// and IL-offset text; this method does not invent native/async/inner frames
    /// that are not represented in `Error`.
    pub fn to_json(&self) -> String {
        fn quoted(value: &str) -> String {
            use std::fmt::Write;
            let mut result = String::from("\"");
            for character in value.chars() {
                match character {
                    '"' => result.push_str("\\\""),
                    '\\' => result.push_str("\\\\"),
                    '\n' => result.push_str("\\n"),
                    '\r' => result.push_str("\\r"),
                    '\t' => result.push_str("\\t"),
                    character if character <= '\u{1f}' => {
                        write!(&mut result, "\\u{:04x}", character as u32)
                            .expect("writing to a String");
                    }
                    character => result.push(character),
                }
            }
            result.push('"');
            result
        }
        let (message, managed_type, frames) = match self {
            Self::BadImage(message)
            | Self::InvalidProgram(message)
            | Self::TypeLoad(message)
            | Self::MissingMethod(message)
            | Self::MissingField(message)
            | Self::Unsupported(message)
            | Self::InvalidHandle(message)
            | Self::Host(message)
            | Self::ResourceLimit(message)
            | Self::Io(message) => (message.as_str(), None, &[][..]),
            Self::Managed {
                type_name,
                message,
                stack_trace,
            } => (
                message.as_str(),
                Some(type_name.as_str()),
                stack_trace.as_slice(),
            ),
            Self::ManagedObject(exception) => (
                exception.message.as_str(),
                Some(exception.type_name.as_str()),
                exception.stack_trace.as_slice(),
            ),
        };
        format!("{{\"schema_version\":1,\"category\":{},\"message\":{},\"managed_type\":{},\"stack_trace\":[{}],\"inner_chain_available\":false,\"native_stack_available\":false}}",
            quoted(self.category()), quoted(message), managed_type.map(quoted).unwrap_or_else(|| "null".into()),
            frames.iter().map(|frame| quoted(frame)).collect::<Vec<_>>().join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::Error;
    #[test]
    fn structured_errors_preserve_untrusted_text_and_real_managed_frames() {
        let error = Error::Managed {
            type_name: "Example.Failure".into(),
            message: "quote\" slash\\ nul\0 line\n日本\u{0008}".into(),
            stack_trace: vec!["Demo::Run +IL_000a".into()],
        };
        assert_eq!(error.to_json(), "{\"schema_version\":1,\"category\":\"managed\",\"message\":\"quote\\\" slash\\\\ nul\\u0000 line\\n日本\\u0008\",\"managed_type\":\"Example.Failure\",\"stack_trace\":[\"Demo::Run +IL_000a\"],\"inner_chain_available\":false,\"native_stack_available\":false}");
        assert_eq!(
            Error::ResourceLimit("budget".into()).category(),
            "resource_limit"
        );
        assert_eq!(
            Error::Unsupported("method".into()).category(),
            "unsupported"
        );
        assert!(Error::MissingMethod("M".into())
            .to_json()
            .contains("\"managed_type\":null,\"stack_trace\":[]"));
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadImage(s) => write!(f, "invalid CLI image: {s}"),
            Self::InvalidProgram(s) => write!(f, "invalid IL: {s}"),
            Self::TypeLoad(s) => write!(f, "type loading failed: {s}"),
            Self::MissingMethod(s) => write!(f, "method not found: {s}"),
            Self::MissingField(s) => write!(f, "field not found: {s}"),
            Self::Unsupported(s) => write!(f, "unsupported capability: {s}"),
            Self::InvalidHandle(s) => write!(f, "invalid handle: {s}"),
            Self::Host(s) => write!(f, "host error: {s}"),
            Self::ResourceLimit(s) => write!(f, "execution limit: {s}"),
            Self::Io(s) => write!(f, "I/O error: {s}"),
            Self::Managed {
                type_name,
                message,
                stack_trace,
            } => {
                write!(f, "{type_name}: {message}")?;
                for frame in stack_trace {
                    write!(f, "\n  at {frame}")?;
                }
                Ok(())
            }
            Self::ManagedObject(exception) => {
                write!(f, "{}: {}", exception.type_name, exception.message)?;
                for frame in &exception.stack_trace {
                    write!(f, "\n  at {frame}")?;
                }
                Ok(())
            }
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
pub type Result<T> = std::result::Result<T, Error>;
