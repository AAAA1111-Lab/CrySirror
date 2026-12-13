// SPDX-License-Identifier: MPL-2.0
use super::*;
pub(super) fn create(vm: &mut Runtime, ip: Value, port: u16) -> Result<Value> {
    let value = new(vm, EP)?;
    save(vm, &value, &[ip, Value::I32(port as i32)])?;
    Ok(value)
}
pub(super) fn af_name(af: i32) -> String {
    match af {
        0 => "Unspecified",
        1 => "Unix",
        2 => "InterNetwork",
        23 => "InterNetworkV6",
        _ => return af.to_string(),
    }
    .into()
}
// The standalone .NET profile follows the local platform ABI, and games use
// the Windows player ABI even when the Rust CLR runs on another platform.
fn bsd(vm: &Runtime) -> bool {
    !vm.game_host && cfg!(target_vendor = "apple")
}
fn header(vm: &Runtime, family: i32, size: usize) -> [u8; 2] {
    if bsd(vm) {
        [size as u8, if family == 23 { 30 } else { family as u8 }]
    } else if !vm.game_host && cfg!(target_os = "linux") && family == 23 {
        [10, 0]
    } else {
        (family as u16).to_le_bytes()
    }
}
fn af(vm: &Runtime, bytes: &[u8]) -> i32 {
    if bsd(vm) {
        if bytes[1] == 30 { 23 } else { bytes[1] as i32 }
    } else {
        let f = u16::from_le_bytes([bytes[0], bytes[1]]) as i32;
        if !vm.game_host && cfg!(target_os = "linux") && f == 10 {
            23
        } else {
            f
        }
    }
}
fn max_len(vm: &Runtime, f: i32) -> i32 {
    match f {
        2 => 16,
        23 => 28,
        1 if bsd(vm) => 106,
        1 => 110,
        _ => 128,
    }
}
pub(super) fn socket_bytes(vm: &Runtime, v: &Value) -> Result<Vec<u8>> {
    let mut bytes = vm.byte_array(get(vm, v, 0)?.as_object()?)?;
    bytes.truncate(get(vm, v, 1)?.as_i32()? as usize);
    Ok(bytes)
}
pub(super) fn socket_text(vm: &Runtime, v: &Value) -> Result<String> {
    let bytes = socket_bytes(vm, v)?;
    let name = af_name(af(vm, &vm.byte_array(get(vm, v, 0)?.as_object()?)?));
    let content = bytes
        .get(2..)
        .unwrap_or_default()
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("{name}:{}:{{{content}}}", bytes.len()))
}
fn store_socket(vm: &mut Runtime, v: &Value, bytes: Vec<u8>) -> Result<()> {
    let len = bytes.len();
    let array = Value::Object(vm.new_byte_array(bytes)?);
    save(vm, v, &[array, Value::I32(len as i32)])
}
fn socket(vm: &mut Runtime, n: &str, a: &[Value]) -> Reply {
    let v = &a[0];
    match n {
        "GetMaximumAddressSize" => int(max_len(vm, v.as_i32()?)),
        ".ctor" => {
            let f = a[1].as_i32()?;
            let size = if a.len() == 3 {
                a[2].as_i32()?
            } else {
                max_len(vm, f)
            };
            if size < 2 {
                return Err(range(vm, "size"));
            }
            if size > 16 << 20 {
                return Err(Error::ResourceLimit("SocketAddress buffer".into()).into());
            }
            let mut bytes = vec![0; size as usize];
            bytes[..2].copy_from_slice(&header(vm, f, size as usize));
            store_socket(vm, v, bytes)?;
            Ok(None)
        }
        "get_Size" => Ok(Some(get(vm, v, 1)?)),
        "get_Family" => int(af(vm, &vm.byte_array(get(vm, v, 0)?.as_object()?)?)),
        "get_Buffer" => {
            let mut ty = vm.builtin_type("System.Memory\u{60}1");
            ty.generic_args = vec![TypeHandle::builtin(5)].into();
            let array = get(vm, v, 0)?;
            Ok(Some(vm.memory_from_array(&ty, array, 0, None)?))
        }
        "set_Size" => {
            let bytes = get(vm, v, 0)?;
            let size = a[1].as_i32()?;
            if size < 0 || size as usize > vm.byte_array(bytes.as_object()?)?.len() {
                return Err(range(vm, "value"));
            }
            save(vm, v, &[bytes, a[1].clone()])?;
            Ok(None)
        }
        "get_Item" | "set_Item" => {
            let index = a[1].as_i32()? as usize;
            if index >= get(vm, v, 1)?.as_i32()? as usize {
                return Err(
                    managed("System.IndexOutOfRangeException", "SocketAddress index").into(),
                );
            }
            let slot = ManagedByRef::ArrayElement {
                array: get(vm, v, 0)?.as_object()?,
                index,
            };
            if n == "get_Item" {
                Ok(Some(vm.read_byref(&slot)?))
            } else {
                vm.write_byref(&slot, a[2].clone())?;
                Ok(None)
            }
        }
        _ => Err(invalid("unknown SocketAddress member").into()),
    }
}
fn port(vm: &mut Runtime, v: &Value, param: &str) -> VmResult<u16> {
    u16::try_from(v.as_i32()?).map_err(|_| range(vm, param))
}
pub(super) fn call(vm: &mut Runtime, t: &str, n: &str, p: &[&str], a: &[Value]) -> Reply {
    if t == SOCKET {
        return socket(vm, n, a);
    }
    let this = &a[0];
    match n {
        ".ctor" => {
            let port = port(vm, &a[2], "port")?;
            if t == DNS {
                if a[1].is_null() {
                    return Err(null(vm, "host"));
                }
                if vm.string_value(&a[1])?.is_empty() {
                    return Err(argument(vm, "host"));
                }
                let family = if a.len() == 4 { a[3].as_i32()? } else { 0 };
                if !matches!(family, 0 | 2 | 23) {
                    return Err(argument(vm, "addressFamily"));
                }
                save(
                    vm,
                    this,
                    &[a[1].clone(), Value::I32(port.into()), Value::I32(family)],
                )?;
            } else {
                let ip = if p[0] == I64 {
                    Address::from_long(vm, &a[1])?.make(vm)?
                } else {
                    a[1].clone()
                };
                if ip.is_null() {
                    return Err(null(vm, "address"));
                }
                save(vm, this, &[ip, Value::I32(port.into())])?;
            }
            Ok(None)
        }
        "get_Port" => Ok(Some(get(vm, this, 1)?)),
        "get_Address" | "get_Host" => Ok(Some(get(vm, this, 0)?)),
        "set_Address" => {
            if a[1].is_null() {
                return Err(null(vm, "value"));
            }
            save(vm, this, &[a[1].clone()])?;
            Ok(None)
        }
        "set_Port" => {
            let port = port(vm, &a[1], "value")?;
            save(vm, this, &[get(vm, this, 0)?, Value::I32(port as i32)])?;
            Ok(None)
        }
        "get_AddressFamily" => {
            if t == DNS {
                Ok(Some(get(vm, this, 2)?))
            } else {
                int(address::load(vm, &get(vm, this, 0)?)?.family())
            }
        }
        "Serialize" => {
            let addr = address::load(vm, &get(vm, this, 0)?)?;
            let port = get(vm, this, 1)?.as_i32()? as u16;
            let family = addr.family();
            let size = max_len(vm, family) as usize;
            let mut data = vec![0; size];
            data[..2].copy_from_slice(&header(vm, family, size));
            data[2..4].copy_from_slice(&port.to_be_bytes());
            if family == 2 {
                data[4..8].copy_from_slice(&addr.bytes())
            } else {
                data[8..24].copy_from_slice(&addr.bytes());
                data[24..28].copy_from_slice(&addr.1.to_le_bytes())
            }
            let result = new(vm, SOCKET)?;
            store_socket(vm, &result, data)?;
            Ok(Some(result))
        }
        "Create" => {
            if a[1].is_null() {
                return Err(null(vm, "socketAddress"));
            }
            let data = socket_bytes(vm, &a[1])?;
            if data.len() < 2 {
                return Err(argument(vm, "socketAddress"));
            }
            let family = af(vm, &data);
            let receiver = address::load(vm, &get(vm, this, 0)?)?;
            if family != receiver.family() || data.len() < (if family == 2 { 8 } else { 28 }) {
                return Err(argument(vm, "socketAddress"));
            }
            let port = u16::from_be_bytes([data[2], data[3]]);
            let addr = if family == 2 {
                Address::from_bytes(&data[4..8], 0)
            } else {
                Address::from_bytes(
                    &data[8..24],
                    u32::from_le_bytes(data[24..28].try_into().unwrap()),
                )
            };
            let ip = addr
                .ok_or_else(|| invalid("socket address length"))?
                .make(vm)?;
            Ok(Some(create(vm, ip, port)?))
        }
        _ => Err(invalid("unknown endpoint member").into()),
    }
}
