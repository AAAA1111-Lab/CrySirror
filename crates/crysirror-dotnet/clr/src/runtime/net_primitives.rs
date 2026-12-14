// SPDX-License-Identifier: MPL-2.0
//! Managed address values only. No host DNS, interface enumeration or sockets.
mod address;
mod endpoint;
mod entities;
mod web;
const WEB: &str = "System.Net.WebUtility";

fn work(vm: &mut Runtime, n: usize) -> Result<()> {
    vm.steps = vm
        .steps
        .checked_add(n as u64)
        .ok_or_else(|| Error::ResourceLimit("address operation".into()))?;
    if vm.config.max_steps.is_some_and(|limit| vm.steps > limit) {
        return Err(Error::ResourceLimit("address execution budget".into()));
    }
    Ok(())
}
use super::*;
use address::Address;
const IP: &str = "System.Net.IPAddress";
const EP: &str = "System.Net.IPEndPoint";
const DNS: &str = "System.Net.DnsEndPoint";
const SOCKET: &str = "System.Net.SocketAddress";
const BASE: &str = "System.Net.EndPoint";
const AF: &str = "System.Net.Sockets.AddressFamily";
const I32: &str = "System.Int32";
const I64: &str = "System.Int64";
const BYTES: &str = "System.Byte[]";
const STR: &str = "System.String";
const READ_CHARS: &str = "System.ReadOnlySpan\u{60}1[System.Char]";
const READ_BYTES: &str = "System.ReadOnlySpan\u{60}1[System.Byte]";
const SPAN_BYTES: &str = "System.Span\u{60}1[System.Byte]";
const SPAN_CHARS: &str = "System.Span\u{60}1[System.Char]";
const BOOL: &str = "System.Boolean";
const VOID: &str = "System.Void";
const OBJECT: &str = "System.Object";
const SLOT: u32 = 0xfcbb_0000;
type Reply = VmResult<Option<Value>>;
fn range(vm: &mut Runtime, p: &str) -> Trap {
    vm.reflection_instantiation_error(
        "System.ArgumentOutOfRangeException",
        "Out of range",
        Some(p),
    )
}
fn argument(vm: &mut Runtime, p: &str) -> Trap {
    vm.reflection_instantiation_error("System.ArgumentException", "Invalid address", Some(p))
}
fn null(vm: &mut Runtime, p: &str) -> Trap {
    vm.reflection_instantiation_error(
        "System.ArgumentNullException",
        "Value cannot be null.",
        Some(p),
    )
}
fn int(n: i32) -> Reply {
    Ok(Some(Value::I32(n)))
}
fn output(vm: &mut Runtime, dest: &Value, v: Value) -> Result<()> {
    let Value::ByRef(r) = dest else {
        return Err(invalid("expected output reference"));
    };
    vm.write_byref(r, v)
}
fn field(ty: &TypeHandle, n: u32) -> FieldHandle {
    FieldHandle::new(usize::MAX, SLOT + n, ty.clone())
}
fn new(vm: &mut Runtime, name: &str) -> Result<Value> {
    let ty = vm.builtin_type(name);
    let v = Value::Object(vm.heap.allocate(ObjectData::Instance {
        ty,
        fields: crate::value::FieldMap::new(),
    })?);
    vm.transient_roots.push(v.clone());
    Ok(v)
}
fn get(vm: &Runtime, obj: &Value, n: u32) -> Result<Value> {
    let ObjectData::Instance { ty, fields } = vm.heap.get(obj.as_object()?)? else {
        return Err(invalid("expected address instance"));
    };
    fields
        .get(&field(ty, n))
        .cloned()
        .ok_or_else(|| invalid("uninitialized address"))
}
fn save(vm: &mut Runtime, obj: &Value, values: &[Value]) -> Result<()> {
    let o = obj.as_object()?;
    let mut data = vm.heap.get(o)?.clone();
    let ObjectData::Instance { ty, fields } = &mut data else {
        return Err(invalid("expected address instance"));
    };
    for (n, v) in values.iter().enumerate() {
        fields.insert(field(ty, n as u32), v.clone());
    }
    vm.heap.replace_data(o, data)
}
pub(super) fn intrinsic_field(
    vm: &mut Runtime,
    ty: &TypeHandle,
    name: &str,
) -> Result<Option<(FieldHandle, TypeHandle)>> {
    if !ty.is_builtin() || !ty.generic_args.is_empty() || vm.base_type_name(ty)?.as_str() != IP {
        return Ok(None);
    }
    let Some((id, ip)) = address::static_ip(name) else {
        return Ok(None);
    };
    let handle = field(ty, 32 + id);
    if !vm.statics.contains_key(&handle) {
        let mark = vm.transient_roots.len();
        let obj = new(vm, IP)?;
        let result = ip.store(vm, &obj, true);
        vm.transient_roots.truncate(mark);
        result?;
        vm.statics.insert(handle.clone(), obj);
    }
    Ok(Some((handle, ty.clone())))
}
pub(super) fn candidate(k: &MethodKey) -> bool {
    matches!(k.type_name.as_str(), IP | EP | DNS | SOCKET | BASE | WEB)
        || (!k.is_static
            && k.type_name == OBJECT
            && matches!(k.name.as_str(), "ToString" | "Equals" | "GetHashCode"))
}
fn family(vm: &Runtime, v: &Value) -> Option<&'static str> {
    let Value::Object(o) = v else { return None };
    let ObjectData::Instance { ty, .. } = vm.heap.get(*o).ok()? else {
        return None;
    };
    if !ty.is_builtin() {
        return None;
    }
    match vm.base_type_name(ty).ok()?.as_str() {
        IP => Some(IP),
        EP => Some(EP),
        DNS => Some(DNS),
        SOCKET => Some(SOCKET),
        _ => None,
    }
}
pub(super) fn display(vm: &Runtime, v: &Value) -> Result<Option<String>> {
    Ok(Some(match family(vm, v) {
        Some(IP) => address::load(vm, v)?.display(),
        Some(EP) => {
            let address = address::load(vm, &get(vm, v, 0)?)?;
            let port = get(vm, v, 1)?.as_i32()?;
            let s = address.display();
            if address.family() == 23 {
                format!("[{s}]:{port}")
            } else {
                format!("{s}:{port}")
            }
        }
        Some(DNS) => format!(
            "{}/{}:{}",
            endpoint::af_name(get(vm, v, 2)?.as_i32()?),
            vm.get_string(get(vm, v, 0)?.as_object()?)?,
            get(vm, v, 1)?.as_i32()?
        ),
        Some(SOCKET) => endpoint::socket_text(vm, v)?,
        _ => return Ok(None),
    }))
}
pub(super) fn equal(vm: &Runtime, a: &Value, b: &Value) -> Result<Option<bool>> {
    let Some(t) = family(vm, a) else {
        return Ok(None);
    };
    if family(vm, b) != Some(t) {
        return Ok(Some(false));
    }
    Ok(Some(match t {
        IP => address::load(vm, a)? == address::load(vm, b)?,
        EP => {
            get(vm, a, 1)? == get(vm, b, 1)?
                && address::load(vm, &get(vm, a, 0)?)? == address::load(vm, &get(vm, b, 0)?)?
        }
        DNS => {
            get(vm, a, 1)? == get(vm, b, 1)?
                && get(vm, a, 2)? == get(vm, b, 2)?
                && vm
                    .get_string(get(vm, a, 0)?.as_object()?)?
                    .eq_ignore_ascii_case(&vm.get_string(get(vm, b, 0)?.as_object()?)?)
        }
        SOCKET => {
            vm.byte_array(get(vm, a, 0)?.as_object()?)?
                == vm.byte_array(get(vm, b, 0)?.as_object()?)?
        }
        _ => false,
    }))
}
fn valid(t: &str, n: &str, s: bool, p: &[&str], r: &str) -> bool {
    match (t, n, s, p, r) {
        (WEB, "HtmlEncode" | "HtmlDecode" | "UrlEncode" | "UrlDecode", true, [STR], STR)
        | (WEB, "HtmlEncode" | "HtmlDecode", true, [STR, "System.IO.TextWriter"], VOID)
        | (WEB, "UrlEncodeToBytes" | "UrlDecodeToBytes", true, [BYTES, I32, I32], BYTES) => true,
        (IP | EP, "Parse", true, [STR | READ_CHARS], ret) if ret == t => true,
        (IP, "TryParse", true, [STR | READ_CHARS, "System.Net.IPAddress&"], BOOL)
        | (EP, "TryParse", true, [STR | READ_CHARS, "System.Net.IPEndPoint&"], BOOL)
        | (IP, ".ctor", false, [I64] | [BYTES | READ_BYTES] | [BYTES | READ_BYTES, I64], VOID)
        | (IP, "GetAddressBytes", false, [], BYTES)
        | (IP, "TryWriteBytes", false, [SPAN_BYTES, "System.Int32&"], BOOL)
        | (IP, "TryFormat", false, [SPAN_BYTES | SPAN_CHARS, "System.Int32&"], BOOL)
        | (IP, "IsLoopback", true, [IP], BOOL)
        | (
            IP,
            "get_IsIPv6Multicast"
            | "get_IsIPv6LinkLocal"
            | "get_IsIPv6SiteLocal"
            | "get_IsIPv6UniqueLocal"
            | "get_IsIPv4MappedToIPv6"
            | "get_IsIPv6Teredo",
            false,
            [],
            BOOL,
        )
        | (IP, "MapToIPv4" | "MapToIPv6", false, [], IP)
        | (IP, "get_Address" | "get_ScopeId", false, [], I64)
        | (IP, "set_Address" | "set_ScopeId", false, [I64], VOID)
        | (IP | EP | DNS, "get_AddressFamily", false, [], AF)
        | (EP, ".ctor", false, [IP | I64, I32], VOID)
        | (DNS, ".ctor", false, [STR, I32] | [STR, I32, AF], VOID)
        | (DNS, "get_Host", false, [], STR)
        | (EP, "get_Address", false, [], IP)
        | (EP, "set_Address", false, [IP], VOID)
        | (EP | DNS, "get_Port", false, [], I32)
        | (EP, "set_Port", false, [I32], VOID)
        | (EP, "Serialize", false, [], SOCKET)
        | (EP, "Create", false, [SOCKET], BASE)
        | (SOCKET, ".ctor", false, [AF] | [AF, I32], VOID)
        | (SOCKET, "GetMaximumAddressSize", true, [AF], I32)
        | (SOCKET, "get_Family", false, [], AF)
        | (SOCKET, "get_Size", false, [], I32)
        | (SOCKET, "set_Size", false, [I32], VOID)
        | (SOCKET, "get_Item", false, [I32], "System.Byte")
        | (SOCKET, "set_Item", false, [I32, "System.Byte"], VOID)
        | (SOCKET, "get_Buffer", false, [], "System.Memory\u{60}1[System.Byte]")
        | (SOCKET, "Equals", false, [SOCKET], BOOL)
        | (_, "Equals", false, [OBJECT], BOOL)
        | (_, "ToString", false, [], STR)
        | (_, "GetHashCode", false, [], I32) => true,
        (IP, "HostToNetworkOrder" | "NetworkToHostOrder", true, [x], y) => {
            *x == y && matches!(y, "System.Int16" | I32 | I64)
        }
        _ => false,
    }
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    k: &MethodKey,
    a: &[Value],
) -> Option<Reply> {
    let t = if matches!(k.type_name.as_str(), BASE | OBJECT) {
        family(vm, a.first()?)?
    } else {
        k.type_name.as_str()
    };
    let mark = vm.transient_roots.len();
    vm.transient_roots.extend_from_slice(a);
    let result = (|| {
        vm.validate_intrinsic_modifiers(e)?;
        let p = k
            .parameter_types
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let ret = vm.resolve_sig(
            e.assembly,
            &e.signature.return_type,
            &e.owner.generic_args,
            &e.method_args,
        )?;
        let n = e.name.as_str();
        if e.signature.explicit_this
            || e.signature.generic_arity != 0
            || e.signature.sentinel.is_some()
            || e.signature.calling_convention != 0
            || !valid(t, n, k.is_static, &p, &vm.type_name(&ret)?)
        {
            return Err(Error::Unsupported(format!(
                "network primitive {t}::{n} {p:?} -> {}",
                vm.type_name(&ret)?
            ))
            .into());
        }
        if t == WEB && k.is_static {
            return web::call(vm, n, a);
        }
        if !k.is_static && a[0].is_null() {
            return Err(managed("System.NullReferenceException", "null receiver").into());
        }
        if !k.is_static && family(vm, &a[0]) != Some(t) {
            return Err(invalid("invalid network primitive receiver").into());
        }
        match n {
            "Parse" | "TryParse" => {
                let s = if a[0].is_null() {
                    if n == "Parse" {
                        return Err(null(vm, if t == IP { "ipString" } else { "s" }));
                    }
                    String::new()
                } else if p[0] == STR {
                    vm.get_string(a[0].as_object()?)?
                } else {
                    String::from_utf16_lossy(&vm.span_char_text(&a[0])?)
                };
                work(vm, s.len())?;
                let value = if let Some((address, port)) = address::parse(&s, t == EP) {
                    let value = address.make(vm)?;
                    if t == IP {
                        value
                    } else {
                        endpoint::create(vm, value, port)?
                    }
                } else {
                    Value::Null
                };
                if n == "TryParse" {
                    let ok = !value.is_null();
                    output(vm, &a[1], value)?;
                    int(ok as i32)
                } else if value.is_null() {
                    Err(managed("System.FormatException", "Invalid IP address").into())
                } else {
                    Ok(Some(value))
                }
            }
            "ToString" | "GetHashCode" => {
                let text = display(vm, &a[0])?.ok_or_else(|| invalid("address receiver"))?;
                if n == "ToString" {
                    return Ok(Some(Value::Object(vm.string(&text)?)));
                }
                use std::hash::{Hash, Hasher};
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                text.to_ascii_lowercase().hash(&mut hash);
                int(hash.finish() as i32)
            }
            "Equals" => int(equal(vm, &a[0], &a[1])?.unwrap_or(false) as i32),
            _ if t == IP => address::call(vm, n, &p, a),
            _ => endpoint::call(vm, t, n, &p, a),
        }
    })();
    vm.transient_roots.truncate(mark);
    Some(result)
}
