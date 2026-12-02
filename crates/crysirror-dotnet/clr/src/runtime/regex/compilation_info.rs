//! Serializable compilation descriptors remain usable without native codegen.
use super::*;
const NAMESPACE: u32 = 0xfbb0_0019;
const PUBLIC: u32 = 0xfbb0_001a;
fn checked_text(vm: &Runtime, value: &Value, property: &str) -> Result<()> {
    let text = string_arg(vm, value, property)?;
    if property == "Name" && text.is_empty() {
        return Err(argument("Name"));
    }
    Ok(())
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[&str],
    r: &str,
) -> VmResult<Option<Value>> {
    if !e.signature.has_this {
        return Err(unsupported(e));
    }
    let method = e.name.as_str();
    let receiver = &args[0];
    if method == ".ctor"
        && r == "System.Void"
        && (p
            == [
                "System.String",
                OPTIONS_TYPE,
                "System.String",
                "System.String",
                "System.Boolean",
            ]
            || p == [
                "System.String",
                OPTIONS_TYPE,
                "System.String",
                "System.String",
                "System.Boolean",
                "System.TimeSpan",
            ])
    {
        let default = if p.len() == 5 {
            Some(defaults::get(vm)?)
        } else {
            None
        };
        checked_text(vm, &args[1], "Pattern")?;
        checked_text(vm, &args[3], "Name")?;
        checked_text(vm, &args[4], "Namespace")?;
        let ticks = if let Some(ticks) = default {
            validate_timeout_ticks(ticks)?
        } else {
            timeout(vm, args.get(6))?
        };
        for (key, value) in [
            (PATTERN, args[1].clone()),
            (OPTIONS, args[2].clone()),
            (NAME, args[3].clone()),
            (NAMESPACE, args[4].clone()),
            (PUBLIC, args[5].clone()),
            (TIMEOUT, Value::I64(ticks)),
        ] {
            set(vm, receiver, key, value)?
        }
        return Ok(None);
    }
    let (property, setter) = if let Some(name) = method.strip_prefix("get_") {
        (name, false)
    } else if let Some(name) = method.strip_prefix("set_") {
        (name, true)
    } else {
        return Err(unsupported(e));
    };
    let (key, ty) = match property {
        "Pattern" => (PATTERN, "System.String"),
        "Options" => (OPTIONS, OPTIONS_TYPE),
        "Name" => (NAME, "System.String"),
        "Namespace" => (NAMESPACE, "System.String"),
        "IsPublic" => (PUBLIC, "System.Boolean"),
        "MatchTimeout" => (TIMEOUT, "System.TimeSpan"),
        _ => return Err(unsupported(e)),
    };
    if setter {
        if p != [ty] || r != "System.Void" {
            return Err(unsupported(e));
        }
        let value = if key == TIMEOUT {
            Value::I64(timeout(vm, Some(&args[1]))?)
        } else {
            if ty == "System.String" {
                checked_text(vm, &args[1], property)?
            }
            args[1].clone()
        };
        set(vm, receiver, key, value)?;
        Ok(None)
    } else {
        if !p.is_empty() || r != ty {
            return Err(unsupported(e));
        }
        let value = get(vm, receiver, key)?;
        Ok(Some(if key == TIMEOUT {
            vm.time_value("System.TimeSpan", value.as_i64()?, 0, 0)
        } else {
            value
        }))
    }
}
