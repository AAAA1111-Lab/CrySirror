// Independently captured CoreCLR 8.0.22 legacy type metadata.
// This records type identity and constraints; it does not certify method execution.
use super::IntrinsicParameter;
pub(super) fn parameters(name: &str) -> Option<&'static [IntrinsicParameter]> {
    match name {
        _ => traits(name).map(|_| &[][..]),
    }
}
pub(super) fn traits(name: &str) -> Option<u8> {
    Some(match name {
        "System.AppDomain" => 0,
        "System.MarshalByRefObject" => 2,
        "System.Runtime.Remoting.ObjectHandle" => 0,
        "System.Runtime.Serialization.Formatters.Binary.BinaryFormatter" => 8,
        "System.Runtime.Serialization.Formatters.FormatterAssemblyStyle" => 12,
        "System.Runtime.Serialization.Formatters.FormatterTypeStyle" => 12,
        "System.Runtime.Serialization.Formatters.TypeFilterLevel" => 12,
        "System.Runtime.Serialization.IFormatter" => 3,
        "System.Runtime.Serialization.ISerializationSurrogate" => 3,
        "System.Runtime.Serialization.ISurrogateSelector" => 3,
        "System.Runtime.Serialization.SerializationBinder" => 2,
        "System.Security.IPermission" => 3,
        "System.Security.ISecurityEncodable" => 3,
        "System.Security.IStackWalk" => 3,
        "System.Security.PermissionSet" => 0,
        "System.Security.Permissions.CodeAccessSecurityAttribute" => 2,
        "System.Security.Permissions.PermissionState" => 12,
        "System.Security.Permissions.SecurityAction" => 12,
        "System.Security.Permissions.SecurityAttribute" => 2,
        "System.Security.Permissions.SecurityPermissionAttribute" => 0,
        "System.Security.Permissions.SecurityPermissionFlag" => 12,
        "System.Security.SecurityElement" => 0,
        _ => return None,
    })
}
pub(super) fn assembly_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "System.AppDomain" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.MarshalByRefObject" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Runtime.Remoting.ObjectHandle" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Runtime.Serialization.Formatters.Binary.BinaryFormatter" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.Formatters.FormatterAssemblyStyle" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.Formatters.FormatterTypeStyle" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.Formatters.TypeFilterLevel" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.IFormatter" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.ISerializationSurrogate" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.ISurrogateSelector" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Runtime.Serialization.SerializationBinder" => "System.Runtime.Serialization.Formatters, Version=8.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
        "System.Security.IPermission" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.ISecurityEncodable" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.IStackWalk" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.PermissionSet" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.Permissions.CodeAccessSecurityAttribute" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.Permissions.PermissionState" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.Permissions.SecurityAction" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.Permissions.SecurityAttribute" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.Permissions.SecurityPermissionAttribute" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.Permissions.SecurityPermissionFlag" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        "System.Security.SecurityElement" => "System.Private.CoreLib, Version=8.0.0.0, Culture=neutral, PublicKeyToken=7cec85d7bea7798e",
        _ => return None,
    })
}
