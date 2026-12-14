// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Address(pub IpAddr, pub u32);

fn number(s: &str) -> Option<u32> {
    let (base, s) = if let Some(t) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        (16, t)
    } else if s.starts_with('0') {
        (8, s)
    } else {
        (10, s)
    };
    if s.starts_with('+') {
        return None;
    }
    u32::from_str_radix(s, base).ok()
}
// The legacy IPv4 parser gives the final component all remaining bits.
fn ipv4(s: &str) -> Option<Ipv4Addr> {
    let mut parts = s.split('.').peekable();
    let mut bits = 32;
    let mut result = 0;
    while let Some(v) = parts.next() {
        let n = number(v)?;
        if parts.peek().is_none() {
            if bits != 32 && n >= 1 << bits {
                return None;
            }
            return Some(Ipv4Addr::from(result | n));
        }
        if bits == 8 || n > 255 {
            return None;
        }
        bits -= 8;
        result |= n << bits;
    }
    None
}
pub(super) fn parse(s: &str, endpoint: bool) -> Option<(Address, u16)> {
    let mut port = 0;
    let (host, suffix) = if let Some(s) = s.strip_prefix('[') {
        let (h, t) = s.split_once(']')?;
        if !h.contains(':') {
            return None;
        }
        (h, t)
    } else if endpoint && s.matches(':').count() == 1 {
        s.split_at(s.find(':')?)
    } else {
        (s, "")
    };
    if !suffix.is_empty() {
        let p = suffix.strip_prefix(':')?;
        if endpoint {
            if !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            port = p.parse().ok()?;
        } else if !p.bytes().all(|b| b.is_ascii_digit())
            && !p
                .strip_prefix("0x")
                .is_some_and(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return None;
        }
    }
    let ip = if host.contains(':') {
        let (raw, scope) = host
            .split_once('%')
            .map_or((host, 0), |(ip, n)| (ip, n.parse().unwrap_or(0)));
        Address(IpAddr::V6(raw.parse().ok()?), scope)
    } else {
        Address(IpAddr::V4(ipv4(host)?), 0)
    };
    Some((ip, port))
}
impl Address {
    pub(super) fn display(self) -> String {
        match self.0 {
            IpAddr::V4(v) => v.to_string(),
            IpAddr::V6(v) => {
                let [a, b, c, d, e, f, g, _] = v.segments();
                let mut s = if (a, b, c, d) == (0, 0, 0, 0)
                    && g != 0
                    && matches!((e, f), (0, 0) | (0, 65535) | (65535, 0))
                {
                    let prefix = match (e, f) {
                        (0, 0) => "::",
                        (0, 65535) => "::ffff:",
                        _ => "::ffff:0:",
                    };
                    format!(
                        "{prefix}{}",
                        v.to_ipv4()
                            .unwrap_or_else(|| Ipv4Addr::from(u128::from(v) as u32))
                    )
                } else if v.to_ipv4_mapped().is_some() {
                    let last = v.segments()[7];
                    if last == 0 {
                        "::ffff:0:0".into()
                    } else {
                        format!("::ffff:0:{last:x}")
                    }
                } else {
                    v.to_string()
                };
                if self.1 != 0 {
                    s.push_str(&format!("%{}", self.1))
                }
                s
            }
        }
    }
    pub(super) fn bytes(self) -> Vec<u8> {
        match self.0 {
            IpAddr::V4(v) => v.octets().to_vec(),
            IpAddr::V6(v) => v.octets().to_vec(),
        }
    }
    pub(super) fn family(self) -> i32 {
        if self.0.is_ipv4() { 2 } else { 23 }
    }
    pub(super) fn from_bytes(bytes: &[u8], scope: u32) -> Option<Self> {
        match bytes.len() {
            4 => Some(Self(
                IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?)),
                0,
            )),
            16 => Some(Self(
                IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?)),
                scope,
            )),
            _ => None,
        }
    }
    pub(super) fn from_long(vm: &mut Runtime, v: &Value) -> VmResult<Self> {
        let n = u32::try_from(v.as_i64()?).map_err(|_| range(vm, "newAddress"))?;
        Ok(Self(IpAddr::V4(Ipv4Addr::from(n.to_le_bytes())), 0))
    }
    pub(super) fn store(self, vm: &mut Runtime, v: &Value, immutable: bool) -> Result<()> {
        let n = match self.0 {
            IpAddr::V4(v) => u128::from(u32::from(v)),
            IpAddr::V6(v) => u128::from(v),
        };
        save(
            vm,
            v,
            &[
                Value::I32(self.family()),
                Value::I64((n >> 64) as i64),
                Value::I64(n as i64),
                Value::I64(self.1 as i64),
                Value::I32(immutable as i32),
            ],
        )
    }
    pub(super) fn make(self, vm: &mut Runtime) -> Result<Value> {
        let v = new(vm, IP)?;
        self.store(vm, &v, false)?;
        Ok(v)
    }
}
pub(super) fn load(vm: &Runtime, v: &Value) -> Result<Address> {
    let lo = get(vm, v, 2)?.as_i64()? as u64;
    let ip = if get(vm, v, 0)?.as_i32()? == 2 {
        IpAddr::V4(Ipv4Addr::from(lo as u32))
    } else {
        let hi = get(vm, v, 1)?.as_i64()? as u64;
        IpAddr::V6(Ipv6Addr::from((hi as u128) << 64 | lo as u128))
    };
    Ok(Address(ip, get(vm, v, 3)?.as_i64()? as u32))
}
pub(super) fn static_ip(name: &str) -> Option<(u32, Address)> {
    let (id, ip) = match name {
        "Any" => (0, IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        "Loopback" => (1, IpAddr::V4(Ipv4Addr::LOCALHOST)),
        "Broadcast" | "None" => (2, IpAddr::V4(Ipv4Addr::BROADCAST)),
        "IPv6Loopback" => (3, IpAddr::V6(Ipv6Addr::LOCALHOST)),
        "IPv6Any" | "IPv6None" => (4, IpAddr::V6(Ipv6Addr::UNSPECIFIED)),
        _ => return None,
    };
    Some((id, Address(ip, 0)))
}
pub(super) fn call(vm: &mut Runtime, name: &str, p: &[&str], a: &[Value]) -> Reply {
    if name == ".ctor" {
        let ip = if p == [I64] {
            Address::from_long(vm, &a[1])?
        } else {
            if a[1].is_null() {
                return Err(null(vm, "address"));
            }
            let bytes = if p[0] == BYTES {
                vm.byte_array(a[1].as_object()?)?
            } else {
                vm.span_elements(&a[1])?
                    .1
                    .iter()
                    .map(|v| Ok(v.as_i32()? as u8))
                    .collect::<Result<Vec<u8>>>()?
            };
            if p.len() == 2 && bytes.len() != 16 {
                return Err(argument(vm, "address"));
            }
            let scope = if p.len() == 2 {
                u32::try_from(a[2].as_i64()?).map_err(|_| range(vm, "scopeid"))?
            } else {
                0
            };
            Address::from_bytes(&bytes, scope).ok_or_else(|| argument(vm, "address"))?
        };
        ip.store(vm, &a[0], false)?;
        return Ok(None);
    }
    if matches!(name, "HostToNetworkOrder" | "NetworkToHostOrder") {
        return Ok(Some(match p[0] {
            I64 => Value::I64(a[0].as_i64()?.to_be()),
            I32 => Value::I32(a[0].as_i32()?.to_be()),
            _ => Value::I32((a[0].as_i32()? as i16).to_be() as i32),
        }));
    }
    let v = &a[0];
    if v.is_null() {
        return Err(null(vm, "address"));
    }
    let mut ip = load(vm, v)?;
    let v6 = if let IpAddr::V6(x) = ip.0 {
        Some(x)
    } else {
        None
    };
    let prefix = v6.map_or(0, |x| x.segments()[0]);
    let n = match name {
        "IsLoopback" => {
            ip.0.is_loopback()
                || v6
                    .and_then(|v| v.to_ipv4_mapped())
                    .is_some_and(|v| v.is_loopback())
        }
        "get_IsIPv6Multicast" => v6.is_some_and(|v| v.is_multicast()),
        "get_IsIPv6LinkLocal" => prefix & 0xffc0 == 0xfe80,
        "get_IsIPv6SiteLocal" => prefix & 0xffc0 == 0xfec0,
        "get_IsIPv6UniqueLocal" => prefix & 0xfe00 == 0xfc00,
        "get_IsIPv6Teredo" => prefix == 0x2001 && v6.is_some_and(|v| v.segments()[1] == 0),
        "get_IsIPv4MappedToIPv6" => v6.and_then(|v| v.to_ipv4_mapped()).is_some(),
        "get_AddressFamily" => return int(ip.family()),
        "GetAddressBytes" => return Ok(Some(Value::Object(vm.new_byte_array(ip.bytes())?))),
        "MapToIPv4" | "MapToIPv6" => {
            let mapped = match (name, ip.0) {
                ("MapToIPv6", IpAddr::V4(v)) => IpAddr::V6(v.to_ipv6_mapped()),
                ("MapToIPv4", IpAddr::V6(v)) => IpAddr::V4(Ipv4Addr::from(u128::from(v) as u32)),
                _ => return Ok(Some(v.clone())),
            };
            return Ok(Some(Address(mapped, 0).make(vm)?));
        }
        "get_Address" | "set_Address" | "get_ScopeId" | "set_ScopeId" => {
            if name.ends_with("Address") != ip.0.is_ipv4() {
                return Err(managed(
                    "System.Net.Sockets.SocketException",
                    "Address family not supported",
                )
                .into());
            }
            if name.starts_with("get") {
                return Ok(Some(Value::I64(match ip.0 {
                    IpAddr::V4(v) => u32::from_le_bytes(v.octets()) as i64,
                    _ => ip.1 as i64,
                })));
            }
            if get(vm, v, 4)?.as_i32()? != 0 {
                return Err(
                    managed("System.Net.Sockets.SocketException", "Read-only address").into(),
                );
            }
            if ip.0.is_ipv4() {
                ip = Address::from_long(vm, &a[1])?
            } else {
                ip.1 = u32::try_from(a[1].as_i64()?).map_err(|_| range(vm, "value"))?
            }
            ip.store(vm, v, false)?;
            return Ok(None);
        }
        "TryFormat" | "TryWriteBytes" => {
            let data = if name == "TryWriteBytes" {
                ip.bytes()
            } else {
                ip.display().into_bytes()
            };
            let (_, _, _, len) = vm.span_parts(&a[1])?;
            let fits = len as usize >= data.len();
            if fits {
                let values = data
                    .iter()
                    .map(|&x| Value::I32(x as i32))
                    .collect::<Vec<_>>();
                vm.span_write_values(&a[1], 0, &values)?;
            }
            output(
                vm,
                &a[2],
                Value::I32(if fits { data.len() as i32 } else { 0 }),
            )?;
            fits
        }
        _ => return Err(invalid("unknown IPAddress method").into()),
    };
    int(n as i32)
}
