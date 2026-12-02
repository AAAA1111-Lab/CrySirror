// SPDX-License-Identifier: MPL-2.0
//! Standalone Windows player paths in the guest namespace. These names also
//! work when the asset capability behind C:/game is an SMB share.
use crysirror_dotnet::clr::{Error, Runtime, Value, runtime::MethodKey};

const GAME: &str = "C:/game";

fn exception(class: &str, message: &str) -> Error {
    Error::Managed {
        type_name: class.into(),
        message: message.into(),
        stack_trace: Vec::new(),
    }
}

fn text(vm: &Runtime, value: &Value) -> Result<String, Error> {
    if value.is_null() {
        return Err(exception("System.ArgumentNullException", "path"));
    }
    Ok(String::from_utf16_lossy(&vm.string_value(value)?))
}

/// Purely lexical Win32 resolution. Absolute paths can name other directories;
/// possession of a string gives the guest no file or directory capability.
fn absolute(path: &str) -> Result<String, Error> {
    if path.trim().is_empty()
        || path
            .chars()
            .any(|c| c < ' ' || matches!(c, '"' | '<' | '>' | '|'))
    {
        return Err(exception("System.ArgumentException", "invalid path"));
    }
    let p = path.replace('\\', "/");
    if p.starts_with("//") {
        return Err(Error::Unsupported(
            "UNC path outside virtual Unity drive".into(),
        ));
    }
    let rooted = if let Some((drive, rest)) = p.split_once(':') {
        if !drive.eq_ignore_ascii_case("C")
            || (!rest.starts_with('/') && !rest.is_empty())
            || rest.contains(':')
        {
            return Err(Error::Unsupported(
                "Unity drive-relative or foreign-drive path".into(),
            ));
        }
        if rest.is_empty() {
            GAME.to_owned()
        } else {
            format!("C:{rest}")
        }
    } else if p.starts_with('/') {
        format!("C:{p}")
    } else {
        format!("{GAME}/{p}")
    };
    let mut parts = Vec::new();
    for part in rooted[2..].split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    Ok(format!("C:/{}", parts.join("/")))
}

fn string(vm: &mut Runtime, s: &str) -> Result<Option<Value>, Error> {
    Ok(Some(Value::Object(vm.string(s)?)))
}

const DIR: &str = "System.IO.DirectoryInfo";
pub fn install(vm: &mut Runtime, data_dir: &str) {
    for (getter, path) in [
        ("get_dataPath", format!("{GAME}/{data_dir}")),
        (
            "get_streamingAssetsPath",
            format!("{GAME}/{data_dir}/StreamingAssets"),
        ),
        ("get_persistentDataPath", "C:/save".into()),
        ("get_temporaryCachePath", "C:/cache".into()),
    ] {
        vm.bind(
            MethodKey::new("UnityEngine.Application", getter, &[], true),
            move |vm, _| string(vm, &path),
        );
    }
    vm.bind(
        MethodKey::new("System.Environment", "get_CurrentDirectory", &[], true),
        |vm, _| string(vm, GAME),
    );
    vm.bind(
        MethodKey::new("System.IO.Directory", "GetCurrentDirectory", &[], true),
        |vm, _| string(vm, GAME),
    );
    vm.bind(
        MethodKey::new("System.IO.Path", "GetFullPath", &["System.String"], true),
        |vm, args| {
            let path = absolute(&text(vm, &args[0])?)?;
            string(vm, &path)
        },
    );
    vm.bind(
        MethodKey::new(DIR, ".ctor", &["System.String"], false),
        |vm, args| {
            let path = absolute(&text(vm, &args[1])?)?;
            vm.set_file_system_info_name(args[0].as_object()?, &path)?;
            Ok(None)
        },
    );
    for owner in [DIR, "System.IO.FileSystemInfo"] {
        for (method, basename) in [("get_FullName", false), ("get_Name", true)] {
            vm.bind(
                MethodKey::new(owner, method, &[], false),
                move |vm, args| {
                    let path = vm.file_system_info_name(args[0].as_object()?)?;
                    let s = if basename && path != "C:/" {
                        path.rsplit('/').next().unwrap_or(&path)
                    } else {
                        &path
                    };
                    string(vm, s)
                },
            );
        }
    }
    vm.bind(MethodKey::new(DIR, "get_Parent", &[], false), |vm, args| {
        let path = vm.file_system_info_name(args[0].as_object()?)?;
        if path == "C:/" {
            return Ok(Some(Value::Null));
        }
        let (prefix, _) = path
            .rsplit_once('/')
            .ok_or_else(|| Error::InvalidProgram("invalid directory object".into()))?;
        let parent = vm.new_directory_info(if prefix == "C:" { "C:/" } else { prefix })?;
        Ok(Some(Value::Object(parent)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_relative_to_guest_installation() {
        assert_eq!(absolute("Game_Data/../abdata/").unwrap(), "C:/game/abdata");
        assert_eq!(absolute("c:\\game\\Game_Data\\..").unwrap(), GAME);
        assert_eq!(absolute("/cache").unwrap(), "C:/cache");
        assert!(absolute("D:userdata").is_err());
        assert!(absolute("//server/share").is_err());
    }
}
