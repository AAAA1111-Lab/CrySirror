// SPDX-License-Identifier: MPL-2.0
//! KKS Unity 2019.4 Baselib registered UDP networking, inside one domain.
//!
//! As with the UNet transport, sockets exchange datagrams with other
//! sockets of the same managed domain only; no host socket is opened.
//! Buffers register Baselib page allocations; slices address their bytes;
//! an endpoint is a 20-byte Baselib_NetworkAddress written into a slice.
//! Scheduled sends are delivered by `ProcessSend` to the socket bound to
//! the destination port (a datagram without a receiver still completes,
//! as UDP does) and matched with scheduled receives by `ProcessRecv`;
//! completions are dequeued in order. Waiting never blocks: completions
//! exist or they don't. `ErrorState_Explain` writes the player's text
//! (E869C0/E82790): `<name> (0x%08x)`, preceded in detailed form by the
//! source location, which is `<stripped>` here.
use super::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const OWNER: &str = "Unity.Baselib.LowLevel.Binding";
const INVALID_ARGUMENT: i32 = 0x0100_0003;
const INVALID_BUFFER_SIZE: i32 = 0x0100_0004;
const ADDRESS_IN_USE: i32 = 0x0400_0001;
const ADDRESS_SIZE: usize = 20;

struct Pending {
    payload: (usize, u32),
    endpoint: (usize, u32),
    userdata: isize,
}

#[derive(Default)]
struct Socket {
    address: [u8; ADDRESS_SIZE],
    sends: VecDeque<Pending>,
    recvs: VecDeque<Pending>,
    inbox: VecDeque<([u8; ADDRESS_SIZE], Vec<u8>)>,
    sent: VecDeque<(i32, u32, isize)>,
    received: VecDeque<(i32, u32, isize)>,
    recv_capacity: usize,
    send_capacity: usize,
    reuse: bool,
}

#[derive(Default)]
struct Net {
    next: isize,
    next_port: u16,
    sockets: BTreeMap<isize, Socket>,
}

fn port(a: &[u8; ADDRESS_SIZE]) -> u16 {
    u16::from_be_bytes([a[16], a[17]])
}

fn fail(vm: &mut Runtime, state: isize, code: i32) -> R<()> {
    if state == 0 || vm.read_native(state as usize, 4)? != [0; 4] {
        return Ok(());
    }
    let mut bytes = vec![0u8; 40];
    bytes[..4].copy_from_slice(&code.to_ne_bytes());
    vm.write_native(state as usize, &bytes)
}

/// (data pointer, size) of a BufferSlice value.
fn slice(vm: &Runtime, v: &Value) -> R<(usize, u32)> {
    let data = super::super::physics::member(vm, v, "data")?.as_native_int()? as usize;
    let size = super::super::physics::member(vm, v, "size")?.as_i32()? as u32;
    Ok((data, size))
}

/// Raw slice (id, data, size, offset) at `at`.
fn raw_slice(bytes: &[u8], at: usize) -> (usize, u32) {
    let data = u64::from_le_bytes(bytes[at + 8..at + 16].try_into().unwrap()) as usize;
    let size = u32::from_le_bytes(bytes[at + 16..at + 20].try_into().unwrap());
    (data, size)
}

fn socket_handle(vm: &Runtime, v: &Value) -> R<isize> {
    super::super::physics::member(vm, v, "handle")?.as_native_int()
}

fn name(code: i32) -> &'static str {
    match code {
        0 => "Success",
        -1 => "Unexpected error",
        0x0100_0000 => "Out of memory",
        0x0100_0001 => "Out of system resources",
        0x0100_0002 => "Invalid address range",
        0x0100_0003 => "Invalid argument",
        0x0100_0004 => "Invalid buffer size",
        0x0100_0005 => "Invalid state",
        0x0100_0006 => "Not supported",
        0x0100_0007 => "Time out",
        0x0200_0000 => "Unsupported alignment",
        0x0200_0001 => "Invalid page size",
        0x0200_0002 => "Invalid page count",
        0x0200_0003 => "Unsupported page state",
        0x0300_0000 => "Uninitialized thread config",
        0x0300_0001 => "Thread entry point function not set",
        0x0300_0002 => "Thread can not join it self",
        0x0400_0000 => "Network initialization error",
        0x0400_0001 => "Address in use",
        0x0400_0002 => "Address unreachable",
        0x0400_0003 => "Address family not supported",
        _ => "",
    }
}

pub(super) fn explanation(code: i32, detailed: bool) -> String {
    let mut s = String::new();
    if detailed && code != 0 {
        s.push_str("<stripped>: ");
    }
    s.push_str(name(code));
    s.push_str(&format!(" (0x{:08x})", code as u32));
    s
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != "2019.4.9f1" {
        return;
    }
    on(vm, e, OWNER, &["Baselib_ErrorState_Explain"], 4, true, |_, vm, a| {
        let state = a[0].as_native_int()?;
        let (buffer, len) = (a[1].as_native_int()? as usize, a[2].as_i32()? as u32 as usize);
        let code = if state == 0 { 0 } else { i32::from_ne_bytes(vm.read_native(state as usize, 4)?.try_into().unwrap()) };
        let text = explanation(code, a[3].as_i32()? == 1);
        if buffer != 0 && len > 0 {
            let n = text.len().min(len - 1);
            let mut bytes = text.as_bytes()[..n].to_vec();
            bytes.push(0);
            vm.write_native(buffer, &bytes)?;
        }
        Ok(Some(Value::I32(text.len() as i32 + 1)))
    });
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Buffer_Register_Injected"], 3, true, |e, vm, a| {
        let alloc = crate::native::math::deref(vm, &a[0])?;
        let ptr = super::super::physics::member(vm, &alloc, "ptr")?.as_native_int()?;
        let err = a[1].as_native_int()?;
        let id = if ptr == 0 {
            fail(vm, err, INVALID_ARGUMENT)?;
            0
        } else {
            ptr
        };
        let fields = [("id", Value::NativeInt(id)), ("allocation", alloc)];
        let value = super::super::physics::named(e, vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_Buffer", &fields)?;
        put(vm, &a[2], value)?;
        Ok(None)
    });
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Buffer_Deregister_Injected"], 1, true, |_, _, _| Ok(None));
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_BufferSlice_Create_Injected"], 4, true, |e, vm, a| {
        let buffer = crate::native::math::deref(vm, &a[0])?;
        let id = super::super::physics::member(vm, &buffer, "id")?.as_native_int()?;
        let alloc = super::super::physics::member(vm, &buffer, "allocation")?;
        let size_of = |n: &str| -> R<u64> {
            Ok(match super::super::physics::member(vm, &alloc, n)? { Value::I64(v) => v as u64, v => v.as_i32()? as u64 })
        };
        let total = size_of("pageSize")? * size_of("pageCount")?;
        let (offset, size) = (a[1].as_i32()? as u32, a[2].as_i32()? as u32);
        let valid = id != 0 && u64::from(offset) + u64::from(size) <= total;
        let fields = if valid {
            [("id", Value::NativeInt(id)), ("data", Value::NativeInt(id + offset as isize)), ("size", Value::I32(size as i32)), ("offset", Value::I32(offset as i32))]
        } else {
            [("id", Value::NativeInt(0)), ("data", Value::NativeInt(0)), ("size", Value::I32(0)), ("offset", Value::I32(0))]
        };
        let value = super::super::physics::named(e, vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_BufferSlice", &fields)?;
        put(vm, &a[3], value)?;
        Ok(None)
    });
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_BufferSlice_Empty_Injected"], 1, true, |e, vm, a| {
        let ty = e.managed_type(vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_BufferSlice")?;
        let value = vm.default_value(&ty)?;
        put(vm, &a[0], value)?;
        Ok(None)
    });
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Endpoint_Empty_Injected"], 1, true, |e, vm, a| {
        let ty = e.managed_type(vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_Endpoint")?;
        let value = vm.default_value(&ty)?;
        put(vm, &a[0], value)?;
        Ok(None)
    });
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Endpoint_Create_Injected"], 4, true, |e, vm, a| {
        let src = a[0].as_native_int()? as usize;
        let dst = crate::native::math::deref(vm, &a[1])?;
        let (data, size) = slice(vm, &dst)?;
        let err = a[2].as_native_int()?;
        let ty = e.managed_type(vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_Endpoint")?;
        let value = if src == 0 || data == 0 {
            fail(vm, err, INVALID_ARGUMENT)?;
            vm.default_value(&ty)?
        } else if (size as usize) < ADDRESS_SIZE {
            fail(vm, err, INVALID_BUFFER_SIZE)?;
            vm.default_value(&ty)?
        } else {
            let address = vm.read_native(src, ADDRESS_SIZE)?;
            vm.write_native(data, &address)?;
            super::super::physics::named(e, vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_Endpoint", &[("slice", dst)])?
        };
        put(vm, &a[3], value)?;
        Ok(None)
    });
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Endpoint_GetNetworkAddress_Injected"], 3, true, |_, vm, a| {
        let endpoint = crate::native::math::deref(vm, &a[0])?;
        let s = super::super::physics::member(vm, &endpoint, "slice")?;
        let (data, size) = slice(vm, &s)?;
        let (dst, err) = (a[1].as_native_int()? as usize, a[2].as_native_int()?);
        if dst == 0 || data == 0 || (size as usize) < ADDRESS_SIZE {
            return fail(vm, err, INVALID_ARGUMENT).map(|_| None);
        }
        let address = vm.read_native(data, ADDRESS_SIZE)?;
        vm.write_native(dst, &address)?;
        Ok(None)
    });

    let net = Arc::new(Mutex::new(Net { next_port: 49152, ..Net::default() }));
    let n = net.clone();
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Socket_UDP_Create_Injected"], 6, true, move |e, vm, a| {
        let bind = a[0].as_native_int()? as usize;
        let err = a[4].as_native_int()?;
        let mut handle = 0;
        if bind == 0 {
            fail(vm, err, INVALID_ARGUMENT)?;
        } else {
            let mut address: [u8; ADDRESS_SIZE] = vm.read_native(bind, ADDRESS_SIZE)?.try_into().unwrap();
            let reuse = a[1].as_i32()? == 1;
            let mut s = crate::native::lock(&n, "Baselib sockets")?;
            if port(&address) == 0 {
                let p = s.next_port;
                s.next_port = if p == u16::MAX { 49152 } else { p + 1 };
                address[16..18].copy_from_slice(&p.to_be_bytes());
            }
            let taken = s.sockets.values().any(|o| port(&o.address) == port(&address) && !(reuse && o.reuse));
            if taken {
                drop(s);
                fail(vm, err, ADDRESS_IN_USE)?;
            } else {
                s.next += 1;
                handle = s.next;
                let (send, recv) = (a[2].as_i32()? as u32 as usize, a[3].as_i32()? as u32 as usize);
                s.sockets.insert(handle, Socket { address, send_capacity: send, recv_capacity: recv, reuse, ..Socket::default() });
            }
        }
        let value = super::super::physics::named(e, vm, "Unity.Baselib.LowLevel.Binding+Baselib_RegisteredNetwork_Socket_UDP", &[("handle", Value::NativeInt(handle))])?;
        put(vm, &a[5], value)?;
        Ok(None)
    });
    for (name, recv) in [("Baselib_RegisteredNetwork_Socket_UDP_ScheduleRecv_Injected", true), ("Baselib_RegisteredNetwork_Socket_UDP_ScheduleSend_Injected", false)] {
        let n = net.clone();
        on(vm, e, OWNER, &[name], 4, true, move |_, vm, a| {
            let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
            let (requests, count, err) = (a[1].as_native_int()? as usize, a[2].as_i32()? as u32 as usize, a[3].as_native_int()?);
            // Request: payload slice (24), endpoint slice (24), userdata (8).
            let bytes = if count == 0 { Vec::new() } else { vm.read_native(requests, count * 56)? };
            let mut s = crate::native::lock(&n, "Baselib sockets")?;
            let Some(sock) = s.sockets.get_mut(&h) else {
                drop(s);
                return fail(vm, err, INVALID_ARGUMENT).map(|_| Some(Value::I32(0)));
            };
            let (queue, capacity) = if recv { (&mut sock.recvs, sock.recv_capacity) } else { (&mut sock.sends, sock.send_capacity) };
            let mut accepted = 0;
            for r in bytes.chunks_exact(56) {
                if queue.len() >= capacity {
                    break;
                }
                let userdata = i64::from_le_bytes(r[48..56].try_into().unwrap()) as isize;
                queue.push_back(Pending { payload: raw_slice(r, 0), endpoint: raw_slice(r, 24), userdata });
                accepted += 1;
            }
            Ok(Some(Value::I32(accepted)))
        });
    }
    let n = net.clone();
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Socket_UDP_ProcessSend_Injected"], 2, true, move |_, vm, a| {
        let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
        let pending = {
            let mut s = crate::native::lock(&n, "Baselib sockets")?;
            let Some(sock) = s.sockets.get_mut(&h) else { return Ok(Some(Value::I32(0))) };
            (sock.address, std::mem::take(&mut sock.sends))
        };
        let (source, sends) = pending;
        for p in sends {
            let payload = vm.read_native(p.payload.0, p.payload.1 as usize)?;
            let ok = p.endpoint.1 as usize >= ADDRESS_SIZE && p.endpoint.0 != 0;
            let dest: Option<[u8; ADDRESS_SIZE]> = if ok { vm.read_native(p.endpoint.0, ADDRESS_SIZE)?.try_into().ok() } else { None };
            let mut s = crate::native::lock(&n, "Baselib sockets")?;
            if let Some(dest) = dest
                && let Some(target) = s.sockets.values_mut().find(|o| port(&o.address) == port(&dest))
            {
                target.inbox.push_back((source, payload.clone()));
            }
            if let Some(sock) = s.sockets.get_mut(&h) {
                sock.sent.push_back((i32::from(dest.is_some()), if dest.is_some() { payload.len() as u32 } else { 0 }, p.userdata));
            }
        }
        Ok(Some(Value::I32(0)))
    });
    let n = net.clone();
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Socket_UDP_ProcessRecv_Injected"], 2, true, move |_, vm, a| {
        let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
        loop {
            let next = {
                let mut s = crate::native::lock(&n, "Baselib sockets")?;
                let Some(sock) = s.sockets.get_mut(&h) else { return Ok(Some(Value::I32(0))) };
                if sock.recvs.is_empty() || sock.inbox.is_empty() {
                    break;
                }
                (sock.recvs.pop_front().unwrap(), sock.inbox.pop_front().unwrap())
            };
            let (req, (from, data)) = next;
            let n_bytes = data.len().min(req.payload.1 as usize);
            vm.write_native(req.payload.0, &data[..n_bytes])?;
            if req.endpoint.0 != 0 && req.endpoint.1 as usize >= ADDRESS_SIZE {
                vm.write_native(req.endpoint.0, &from)?;
            }
            if let Some(sock) = crate::native::lock(&n, "Baselib sockets")?.sockets.get_mut(&h) {
                sock.received.push_back((1, n_bytes as u32, req.userdata));
            }
        }
        // ProcessStatus.Pending while datagrams wait for a receive request.
        let pending = crate::native::lock(&n, "Baselib sockets")?.sockets.get(&h).is_some_and(|s| !s.inbox.is_empty());
        Ok(Some(Value::I32(i32::from(pending))))
    });
    for (name, recv) in [("Baselib_RegisteredNetwork_Socket_UDP_WaitForCompletedRecv_Injected", true), ("Baselib_RegisteredNetwork_Socket_UDP_WaitForCompletedSend_Injected", false)] {
        let n = net.clone();
        on(vm, e, OWNER, &[name], 3, true, move |_, vm, a| {
            let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
            let s = crate::native::lock(&n, "Baselib sockets")?;
            let any = s.sockets.get(&h).is_some_and(|k| if recv { !k.received.is_empty() } else { !k.sent.is_empty() });
            Ok(Some(Value::I32(i32::from(any))))
        });
    }
    for (name, recv) in [("Baselib_RegisteredNetwork_Socket_UDP_DequeueRecv_Injected", true), ("Baselib_RegisteredNetwork_Socket_UDP_DequeueSend_Injected", false)] {
        let n = net.clone();
        on(vm, e, OWNER, &[name], 4, true, move |_, vm, a| {
            let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
            let (results, count) = (a[1].as_native_int()? as usize, a[2].as_i32()? as u32 as usize);
            let taken: Vec<(i32, u32, isize)> = {
                let mut s = crate::native::lock(&n, "Baselib sockets")?;
                let Some(sock) = s.sockets.get_mut(&h) else { return Ok(Some(Value::I32(0))) };
                let q = if recv { &mut sock.received } else { &mut sock.sent };
                let k = q.len().min(count);
                q.drain(..k).collect()
            };
            let mut bytes = Vec::with_capacity(taken.len() * 16);
            for (status, transferred, userdata) in &taken {
                bytes.extend(status.to_le_bytes());
                bytes.extend(transferred.to_le_bytes());
                bytes.extend((*userdata as i64).to_le_bytes());
            }
            if !bytes.is_empty() {
                vm.write_native(results, &bytes)?;
            }
            Ok(Some(Value::I32(taken.len() as i32)))
        });
    }
    let n = net.clone();
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Socket_UDP_GetNetworkAddress_Injected"], 3, true, move |_, vm, a| {
        let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
        let (dst, err) = (a[1].as_native_int()? as usize, a[2].as_native_int()?);
        let address = crate::native::lock(&n, "Baselib sockets")?.sockets.get(&h).map(|s| s.address);
        match address {
            Some(address) if dst != 0 => vm.write_native(dst, &address)?,
            _ => fail(vm, err, INVALID_ARGUMENT)?,
        }
        Ok(None)
    });
    let n = net;
    on(vm, e, OWNER, &["Baselib_RegisteredNetwork_Socket_UDP_Close_Injected"], 1, true, move |_, vm, a| {
        let h = socket_handle(vm, &crate::native::math::deref(vm, &a[0])?)?;
        crate::native::lock(&n, "Baselib sockets")?.sockets.remove(&h);
        Ok(None)
    });
}

#[test]
fn explanation_matches_player_format() {
    assert_eq!(explanation(0x0200_0001, false), "Invalid page size (0x02000001)");
    assert_eq!(explanation(0x0200_0001, true), "<stripped>: Invalid page size (0x02000001)");
    assert_eq!(explanation(0, true), "Success (0x00000000)");
}
