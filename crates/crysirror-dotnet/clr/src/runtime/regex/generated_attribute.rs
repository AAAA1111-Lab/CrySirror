//! Source-generation metadata is a managed descriptor even when JIT is absent.
use super::*;
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[&str],
    r: &str,
) -> VmResult<Option<Value>> {
    if !e.signature.has_this || !e.owner.generic_args.is_empty() {
        return Err(unsupported(e));
    }
    if e.name == ".ctor"
        && r == "System.Void"
        && (p == ["System.String"]
            || p == ["System.String", OPTIONS_TYPE]
            || p == ["System.String", OPTIONS_TYPE, "System.Int32"]
            || p == ["System.String", OPTIONS_TYPE, "System.String"]
            || p == [
                "System.String",
                OPTIONS_TYPE,
                "System.Int32",
                "System.String",
            ])
    {
        let options = args.get(2).cloned().unwrap_or(Value::I32(0));
        let timeout = if p.get(2) == Some(&"System.Int32") {
            args[3].clone()
        } else {
            Value::I32(-1)
        };
        let culture = if p.last() == Some(&"System.String") && p.len() > 1 {
            args[p.len()].clone()
        } else {
            text_str(vm, "")?
        };
        for (key, value) in [
            (PATTERN, args[1].clone()),
            (OPTIONS, options),
            (TIMEOUT, timeout),
            (CULTURE, culture),
        ] {
            set(vm, &args[0], key, value)?;
        }
        return Ok(None);
    }
    let key = match (e.name.as_str(), r) {
        ("get_Pattern", "System.String") => PATTERN,
        ("get_Options", OPTIONS_TYPE) => OPTIONS,
        ("get_MatchTimeoutMilliseconds", "System.Int32") => TIMEOUT,
        ("get_CultureName", "System.String") => CULTURE,
        _ => return Err(unsupported(e)),
    };
    if !p.is_empty() {
        return Err(unsupported(e));
    }
    Ok(Some(get(vm, &args[0], key)?))
}
