// SPDX-License-Identifier: MPL-2.0
//! Local player reports, under the same scoped cache as guest files.
//! Guest-provided strings are never interpreted as paths.
use crate::native::{
    Engine, R, Shared,
    bind::on,
    host,
    math::{bool_arg, boolean, put},
    text,
};
use crysirror_core::path::{Mount, VfsPath};
use crysirror_dotnet::clr::{Runtime, Value};
const FOLDER: &str = "CrashReports";
const REPORT: &str = "UnityEngine.CrashReport";
const HANDLER: &str = "UnityEngine.CrashReportHandler.CrashReportHandler";
fn path(id: &str) -> R<VfsPath> {
    let stem = id
        .strip_suffix(".report")
        .ok_or_else(|| host("invalid crash report name"))?;
    if stem.is_empty() || stem.len() > 30 || !stem.bytes().all(|c| c.is_ascii_digit()) {
        return Err(host("invalid crash report identifier"));
    }
    VfsPath::new(Mount::Cache, &format!("{FOLDER}/{id}")).map_err(|err| host(err.to_string()))
}
fn reports(e: &Engine) -> R<Vec<String>> {
    let entries = match e.storage.list(Mount::Cache, FOLDER) {
        Ok(list) => list,
        Err(crysirror_core::Error::NotFound) => vec![],
        Err(err) => return Err(host(err.to_string())),
    };
    let mut ids = entries
        .into_iter()
        .map(|name| {
            name.strip_prefix("CrashReports/")
                .unwrap_or(&name)
                .to_owned()
        })
        .filter(|name| path(name).is_ok())
        .collect::<Vec<_>>();
    ids.sort_unstable();
    Ok(ids)
}
pub(super) fn capture(e: &Engine, detail: &str) -> R<()> {
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| host(err.to_string()))?;
    let id = format!("{}.report", epoch.as_nanos());
    let s = format!(
        "{}\n{}",
        epoch.as_secs_f64(),
        detail.chars().take(65536).collect::<String>()
    );
    e.storage
        .write_atomic(&path(&id)?, s.as_bytes())
        .map_err(|err| host(err.to_string()))?;
    let ids = reports(e)?;
    for key in ids.iter().take(ids.len().saturating_sub(64)) {
        e.storage
            .remove(&path(key)?)
            .map_err(|err| host(err.to_string()))?;
    }
    Ok(())
}
fn decode(bytes: Vec<u8>) -> R<(f64, String)> {
    let data = String::from_utf8(bytes).map_err(|_| host("crash report encoding"))?;
    let (head, detail) = data
        .split_once('\n')
        .ok_or_else(|| host("crash report header"))?;
    let epoch = head
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.)
        .ok_or_else(|| host("invalid report time"))?;
    Ok((epoch, detail.to_owned()))
}
fn strings(vm: &mut Runtime, names: Vec<String>) -> R<Option<Value>> {
    let ty = vm.builtin("System.String");
    let items = names
        .into_iter()
        .map(|s| vm.string(&s).map(Value::Object))
        .collect::<R<Vec<_>>>()?;
    Ok(Some(Value::Object(vm.new_array(ty, items)?)))
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        HANDLER,
        &["get_enableCaptureExceptions"],
        0,
        true,
        |e, _, _| Ok(boolean(e.settings()?.capture_exceptions)),
    );
    on(
        vm,
        e,
        HANDLER,
        &["set_enableCaptureExceptions"],
        1,
        true,
        |e, _, a| {
            e.settings()?.capture_exceptions = bool_arg(&a[0])?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        "UnityEngine.Windows.CrashReporting",
        &["get_crashReportFolder"],
        0,
        true,
        |e, vm, _| e.string(vm, &format!("C:/cache/{FOLDER}")),
    );
    on(vm, e, REPORT, &["GetReports"], 0, true, |e, vm, _| {
        strings(vm, reports(e)?)
    });
    on(vm, e, REPORT, &["GetReportData"], 2, true, |e, vm, a| {
        let p = path(&text(vm, &a[0])?)?;
        let (epoch, detail) = decode(e.storage.read(&p).map_err(|err| host(err.to_string()))?)?;
        put(vm, &a[1], Value::F64(epoch))?;
        e.string(vm, &detail)
    });
    on(vm, e, REPORT, &["RemoveReport"], 1, true, |e, vm, a| {
        let p = path(&text(vm, &a[0])?)?;
        Ok(boolean(
            e.storage.exists(&p) && e.storage.remove(&p).is_ok(),
        ))
    });
    on(
        vm,
        e,
        "UnityEngine.ScriptingRuntime",
        &["GetAllUserAssemblies"],
        0,
        true,
        |_, vm, _| {
            let names = vm
                .assemblies()
                .map(|(_, a)| a.name.as_str())
                .filter(|name| {
                    ![
                        "UnityEngine",
                        "UnityEditor",
                        "mscorlib",
                        "System",
                        "netstandard",
                        "Mono",
                        "Microsoft.CSharp",
                    ]
                    .iter()
                    .any(|base| {
                        *name == *base
                            || name
                                .strip_prefix(base)
                                .is_some_and(|tail| tail.starts_with('.'))
                    })
                })
                .map(|n| format!("{n}.dll"))
                .collect();
            strings(vm, names)
        },
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_names_and_timestamps() {
        assert!(path("../1.report").is_err());
        assert!(path("1.report").is_ok());
        assert_eq!(
            decode(b"171.25\nerr\nline".to_vec()).unwrap(),
            (171.25, "err\nline".to_string())
        );
        assert!(decode(b"NaN\nerr".to_vec()).is_err());
    }
}
