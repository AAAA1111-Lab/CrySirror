use super::*;const USERNAME: u32 = 0xfcba_0101;
const PASSWORD: u32 = 0xfcba_0102;
const CACHE: u32 = 0xfcba_0103;

fn defaults(vm: &mut Runtime, target: &Value) -> VmResult<()> {
    let mut values = Vec::new();
    for (id, s) in
        [(SCHEME, "http"), (HOST, "localhost"), (PATH, "/"), (QUERY, ""),
                (FRAGMENT, ""), (USERNAME, ""), (PASSWORD, "")] {
        values.push((id, string(vm, s)?));
    }
    values.extend([(PORT, Value::I32(-1)), (CACHE, Value::Null)]);
    put(vm, target, &values)?;
    Ok(())
}
fn from_parsed(vm: &mut Runtime, target: &Value, value: &Parsed, cache: Value)
    -> VmResult<()> {
    let (user, password) =
        value.user.split_once(':').unwrap_or((&value.user, ""));
    let mut values = Vec::new();
    for (id, s) in
        [(SCHEME, value.scheme.clone()), (HOST, value.host.clone()),
                (PATH, value.absolute_path()), (QUERY, value.query.clone()),
                (FRAGMENT, value.fragment.clone()),
                (USERNAME, user.to_string()),
                (PASSWORD, password.to_string())] {
        values.push((id, string(vm, &s)?));
    }
    values.extend([(PORT, Value::I32(value.port)), (CACHE, cache)]);
    put(vm, target, &values)?;
    Ok(())
}
pub(super) fn display(vm: &mut Runtime, target: &Value) -> VmResult<String> {
    let scheme = text_field(vm, target, SCHEME)?;
    let host = text_field(vm, target, HOST)?;
    let user = text_field(vm, target, USERNAME)?;
    let password = text_field(vm, target, PASSWORD)?;
    let port = get(vm, target, PORT)?.as_i32()?;
    let path = text_field(vm, target, PATH)?;
    let query = text_field(vm, target, QUERY)?;
    let fragment = text_field(vm, target, FRAGMENT)?;
    work(vm,
            scheme.len() + host.len() + user.len() + password.len() +
                        path.len() + query.len() + fragment.len())?;
    let has_authority =
        scheme != "mailto" &&
            (!host.is_empty() ||
                    matches!(scheme.as_str(),"http"|"https"|"ftp"|"file"|"ws"|"wss"|"gopher"|"nntp"|"net.tcp"));
    let mut out = String::new();
    if !scheme.is_empty() {
        out.push_str(&scheme);
        out.push_str(if has_authority { "://" } else { ":" });
    }
    if !user.is_empty() {
        out.push_str(&user);
        if !password.is_empty() {
            out.push(':');
            out.push_str(&codec::escape(&password, 4,
                            true).replace('@', "%40"));
        }
        out.push('@');
    }
    out.push_str(&host);
    if port >= 0 && !host.is_empty() {
        out.push(':');
        out.push_str(&port.to_string());
    }
    if !host.is_empty() && !path.is_empty() && !path.starts_with('/') {
        out.push('/');
    }
    out.push_str(&path);
    out.push_str(&query);
    out.push_str(&fragment);
    Ok(out)
}
pub(super) fn get_uri(vm: &mut Runtime, target: &Value) -> VmResult<Value> {
    let cached = get(vm, target, CACHE)?;
    if !matches!(cached,Value::Null) { return Ok(cached); }
    let text = display(vm, target)?;
    let input = text.encode_utf16().collect::<Vec<_>>();
    let value =
        Parsed::parse(&input, 1, false,
                    false).map_err(|x| parse_error(vm, x))?;
    let uri = make(vm, &value)?;
    from_parsed(vm, target, &value, uri.clone())?;
    Ok(uri)
}
pub(super) fn equals_object(vm: &mut Runtime, target: &Value, other: &Value)
    -> VmResult<bool> {
    if matches!(other,Value::Null) { return Ok(false); }
    let uri = get_uri(vm, target)?;
    vm.transient_roots.push(uri.clone());
    let own = parsed(vm, &uri)?;
    let text =
        if let Some(text) = super::text(vm, other)? {
            text
        } else { vm.intrinsic_text(other, true)? };
    if let Some(other) =
            optional_parse(vm, Parsed::parse(&text, 1, false, false))? {
        equal(vm, &own, &other)
    } else { Ok(false) }
}
fn set_string(vm: &mut Runtime, target: &Value, id: u32, value: &Value)
    -> VmResult<()> {
    let text =
        if matches!(value,Value::Null) {
            String::new()
        } else { String::from_utf16_lossy(&input(vm, value, "value")?) };
    let text =
        match id {
            SCHEME => {
                let scheme =
                    text.split_once(':').map(|(a, _)| a).unwrap_or(&text);
                if !scheme.is_empty() && !codec::scheme(scheme) {
                    return Err(arg(vm, "System.ArgumentException",
                                Some("value")));
                }
                scheme.to_ascii_lowercase()
            }
            HOST =>
                if text.contains(':') && !text.starts_with('[') {
                    format!("[{text}]")
                } else { text },
            PATH =>
                if text.is_empty() {
                    "/".into()
                } else {
                    let normalized = text.replace('\\', "/");
                    let count =
                        codec::escaped_len(&normalized, 2,
                                    true).ok_or_else(||
                                    Error::ResourceLimit("URI builder path length overflow".into()))?;
                    vm.heap.check_string_allocation(count)?;
                    codec::escape(&normalized, 2, true)
                },
            QUERY =>
                if text.is_empty() || text.starts_with('?') {
                    text
                } else { format!("?{text}") },
            FRAGMENT =>
                if text.is_empty() || text.starts_with('#') {
                    text
                } else { format!("#{text}") },
            _ => text,
        };
    let text = string(vm, &text)?;
    put(vm, target, &[(id, text), (CACHE, Value::Null)])?;
    Ok(())
}
fn set_port(vm: &mut Runtime, target: &Value, value: &Value) -> VmResult<()> {
    let n = value.as_i32()?;
    if !(-1..=65535).contains(&n) {
        return Err(arg(vm, "System.ArgumentOutOfRangeException",
                    Some("value")));
    }
    put(vm, target, &[(PORT, Value::I32(n)), (CACHE, Value::Null)])?;
    Ok(())
}
fn set_extra(vm: &mut Runtime, target: &Value, value: &Value)
    -> VmResult<()> {
    if matches!(value,Value::Null) { return Ok(()); }
    let text = String::from_utf16_lossy(&input(vm, value, "extraValue")?);
    if text.is_empty() { return Ok(()); }
    if text.starts_with('#') {
        return set_string(vm, target, FRAGMENT, value);
    }
    if text.starts_with('?') {
        let (q, f) =
            text.split_once('#').map(|(a, b)|
                        (a, format!("#{b}"))).unwrap_or((&text, String::new()));
        let query = string(vm, q)?;
        let fragment = string(vm, &f)?;
        put(vm, target,
                &[(QUERY, query), (FRAGMENT, fragment),
                            (CACHE, Value::Null)])?;
        return Ok(());
    }
    Err(arg(vm, "System.ArgumentException", Some("extraValue")))
}
pub(super) fn call(vm: &mut Runtime, e: &ExternalMethod, args: &[Value],
    p: &[&str], r: &str) -> VmResult<Option<Value>> {
    if !e.signature.has_this { return Err(unsupported(e)); }
    let target = &args[0];
    if e.name == ".ctor" && r == VOID {
        if p.is_empty() { defaults(vm, target)?; return Ok(None); }
        if p == [URI] {
            if matches!(args[1],Value::Null) {
                return Err(arg(vm, "System.ArgumentNullException",
                            Some("uri")));
            }
            let value = parsed(vm, &args[1])?;
            if !value.absolute { return Err(absolute_error()); }
            from_parsed(vm, target, &value, Value::Null)?;
            return Ok(None);
        }
        if p == [STRING] {
            let text = input(vm, &args[1], "uriString")?;
            let value =
                Parsed::parse(&text, 0, false,
                            false).map_err(|x| parse_error(vm, x))?;
            let value =
                if value.absolute {
                    value
                } else {
                    Parsed::parse(&format!("http://{}",String::from_utf16_lossy(&text)).encode_utf16().collect::<Vec<_>>(),
                                1, false, false).map_err(|x| parse_error(vm, x))?
                };
            let uri = make(vm, &value)?;
            from_parsed(vm, target, &value, uri)?;
            return Ok(None);
        }
        if matches!(p,[STRING,STRING]|[STRING,STRING,INT]|[STRING,STRING,INT,STRING]|[STRING,STRING,INT,STRING,STRING])
            {
            defaults(vm, target)?;
            set_string(vm, target, SCHEME, &args[1])?;
            set_string(vm, target, HOST, &args[2])?;
            if p.len() >= 3 { set_port(vm, target, &args[3])?; }
            if p.len() >= 4 { set_string(vm, target, PATH, &args[4])?; }
            if p.len() == 5 { set_extra(vm, target, &args[5])?; }
            return Ok(None);
        }
        return Err(unsupported(e));
    }
    if family(vm, target).as_deref() != Some(BUILDER) {
        return Err(invalid("exact UriBuilder receiver required").into());
    }
    let id =
        match e.name.as_str() {
            "get_Scheme" | "set_Scheme" => Some(SCHEME),
            "get_Host" | "set_Host" => Some(HOST),
            "get_Path" | "set_Path" => Some(PATH),
            "get_Query" | "set_Query" => Some(QUERY),
            "get_Fragment" | "set_Fragment" => Some(FRAGMENT),
            "get_UserName" | "set_UserName" => Some(USERNAME),
            "get_Password" | "set_Password" => Some(PASSWORD),
            _ => None,
        };
    if let Some(id) = id {
        if e.name.starts_with("get_") && p.is_empty() && r == STRING {
            return Ok(Some(get(vm, target, id)?));
        }
        if e.name.starts_with("set_") && p == [STRING] && r == VOID {
            set_string(vm, target, id, &args[1])?;
            return Ok(None);
        }
        return Err(unsupported(e));
    }
    match (e.name.as_str(), p, r) {
        ("get_Port", [], INT) => Ok(Some(get(vm, target, PORT)?)),
        ("set_Port", [INT], VOID) => {
            set_port(vm, target, &args[1])?;
            Ok(None)
        }
        ("get_Uri", [], URI) => Ok(Some(get_uri(vm, target)?)),
        ("ToString", [], STRING) => {
            let text = display(vm, target)?;
            Ok(Some(string(vm, &text)?))
        }
        ("GetHashCode", [], INT) => {
            let uri = get_uri(vm, target)?;
            let value = parsed(vm, &uri)?;
            Ok(Some(Value::I32(parsed_hash(vm, &value)?)))
        }
        ("Equals", [OBJECT], BOOL) => {
            let equal = equals_object(vm, target, &args[1])?;
            Ok(Some(Value::I32(i32::from(equal))))
        }
        _ => Err(unsupported(e)),
    }
}
