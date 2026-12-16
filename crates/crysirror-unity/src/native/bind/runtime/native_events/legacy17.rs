// SPDX-License-Identifier: MPL-2.0
//! Retail 2017.4 InputModule plus its opaque UnityEventQueueSystem identity.
//! The three i32s and f64 in the packet header are not the 2018 ABI.
use super::{super::*, HEADER, MAX_BYTES};
use crate::native::math::{boolean, put};
use crysirror_dotnet::clr::value::StructValue;
use std::collections::BTreeMap;

const TY: &str = "UnityEngineInternal.Input.NativeInputSystem";
const DEVICE: &str = "UnityEngineInternal.Input.NativeInputDeviceInfo";

#[derive(Default, Clone, Debug)]
pub(super) struct Events {
    activated: bool,
    updating: bool,
    draining: bool,
    discover: bool,
    next_id: i32,
    devices: BTreeMap<i32, (String, Option<String>)>,
    discoveries: Vec<(i32, String)>,
    samples: BTreeMap<i32, [f32; 28]>,
    hz: f32,
    next_poll: f64,
    packet_count: i32,
    packets: Vec<u8>,
    global: Option<usize>,
}

pub(super) fn enabled(e: &Engine) -> bool {
    e.unity_version == "2017.4.24f1"
}

impl Events {
    fn add_device(&mut self, descriptor: String, host_name: Option<String>) -> R<i32> {
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| host("native device IDs exhausted"))?;
        self.devices.insert(self.next_id, (descriptor, host_name));
        Ok(self.next_id)
    }

    fn append(&mut self, data: &[u8]) -> R<()> {
        if data.len() > MAX_BYTES - self.packets.len() {
            return Err(host("legacy input event queue capacity exceeded"));
        }
        // 910FC0 at 911062 copies exactly sizeInBytes, with no alignment and
        // no writes to the producer's type, device ID or timestamp.
        self.packets.extend_from_slice(data);
        self.packet_count += 1;
        Ok(())
    }

    fn append_guest(&mut self, vm: &mut Runtime, ptr: usize) -> R<()> {
        let prefix = vm.read_native(ptr, 8)?;
        let size = i32::from_le_bytes(prefix[4..8].try_into().unwrap());
        // Original 910FC0 uses an unsigned check on (size - 8) <= 248.
        if !(8..=256).contains(&size) {
            return Ok(());
        }
        self.append(&vm.read_native(ptr, size as usize)?)
    }

    fn event(&mut self, ty: u32, id: i32, now: f64, tail: &[u8]) -> R<()> {
        let mut data = Vec::with_capacity(HEADER + tail.len());
        data.extend_from_slice(&ty.to_le_bytes());
        data.extend_from_slice(&((HEADER + tail.len()) as i32).to_le_bytes());
        data.extend_from_slice(&id.to_le_bytes());
        data.extend_from_slice(&now.to_le_bytes());
        data.extend_from_slice(tail);
        self.append(&data)
    }
}

fn notify_update(e: &Engine, vm: &mut Runtime, mode: i32) -> R<()> {
    {
        let mut input = e.input()?;
        let state = &mut input.events.legacy17;
        if state.updating {
            return Err(host("recursive legacy input update"));
        }
        state.updating = true;
    }
    let result = e.managed_type(vm, TY).and_then(|ty| {
        vm.invoke_static(ty.assembly, TY, "NotifyUpdate", &[Value::I32(mode)])?;
        Ok(())
    });
    e.input()?.events.legacy17.updating = false;
    result
}

fn notify_events(e: &Engine, vm: &mut Runtime) -> R<()> {
    {
        let mut input = e.input()?;
        let state = &mut input.events.legacy17;
        if state.draining {
            return Err(host("recursive legacy event drain"));
        }
        state.draining = true;
    }
    let result = deliver(e, vm);
    e.input()?.events.legacy17.draining = false;
    result
}

fn deliver(e: &Engine, vm: &mut Runtime) -> R<()> {
    let module = e.managed_type(vm, TY)?.assembly;
    // SendEvents calls discovery first. The callback receives a value type,
    // including the descriptor as a managed string, not two separate args.
    let discoveries = {
        let mut input = e.input()?;
        let state = &mut input.events.legacy17;
        if state.discover {
            std::mem::take(&mut state.discoveries)
        } else {
            Vec::new()
        }
    };
    if !discoveries.is_empty() {
        let ty = vm.find_type(module, DEVICE)?;
        let fields = vm.instance_fields(&ty)?;
        for (id, desc) in discoveries {
            let mut info = StructValue::new(ty.clone());
            let descriptor = e.string(vm, &desc)?.unwrap_or(Value::Null);
            for field in &fields {
                match vm
                    .assembly(field.assembly)?
                    .field(field.token)?
                    .name
                    .as_str()
                {
                    "deviceId" => info.fields.insert(field.clone(), Value::I32(id)),
                    "deviceDescriptor" => info.fields.insert(field.clone(), descriptor.clone()),
                    _ => return Err(host("unexpected legacy input descriptor field")),
                };
            }
            vm.invoke_static(
                module,
                TY,
                "NotifyDeviceDiscovered",
                &[Value::Struct(Box::new(info))],
            )?;
        }
    }
    let (count, data) = {
        let now = e.clock()?.realtime;
        let mut input = e.input()?;
        let InputState {
            events, tracking, ..
        } = &mut *input;
        let state = &mut events.legacy17;
        if state.hz.is_finite() && state.hz > 0.0 && now >= state.next_poll {
            state.next_poll = now + 1.0 / f64::from(state.hz);
            for (id, (_, name)) in state.devices.clone() {
                let Some(name) = name else { continue };
                let Some(i) = tracking.names().iter().position(|n| n == &name) else {
                    continue;
                };
                let axes = std::array::from_fn(|axis| tracking.axis(i as i64 + 1, axis as i64));
                let previous = state.samples.insert(id, axes);
                for (axis, value) in axes.into_iter().enumerate() {
                    if previous.is_some_and(|before| before[axis] == value) {
                        continue;
                    }
                    // NativeGenericEvent: i32 index/raw at +20/+24, f64 at +28.
                    let mut tail = [0u8; 16];
                    tail[..4].copy_from_slice(&(axis as i32).to_le_bytes());
                    tail[4..8].copy_from_slice(&((value * 32767.0).round() as i32).to_le_bytes());
                    tail[8..].copy_from_slice(&f64::from(value).to_le_bytes());
                    state.event(0x47454e52, id, now, &tail)?;
                }
            }
        }
        (
            std::mem::take(&mut state.packet_count),
            std::mem::take(&mut state.packets),
        )
    };
    let ptr = if data.is_empty() {
        0
    } else {
        vm.allocate_domain_storage(data.len(), 8)?
    };
    let result = (|| {
        if ptr != 0 {
            vm.write_native(ptr, &data)?;
        }
        vm.invoke_static(
            module,
            TY,
            "NotifyEvents",
            &[Value::I32(count), Value::NativeInt(ptr as isize)],
        )?;
        Ok(())
    })();
    if ptr != 0 {
        vm.release_domain_storage(ptr)?;
    }
    result
}

pub(super) fn controller(e: &Engine, name: &str) -> R<()> {
    let now = e.clock()?.realtime;
    let mut input = e.input()?;
    let state = &mut input.events.legacy17;
    if !state.discover {
        return Ok(());
    }
    let desc =
        serde_json::json!({"interface":"VRTestMock","type":"Joystick","product":name}).to_string();
    let id = state.add_device(desc.clone(), Some(name.to_owned()))?;
    state.discoveries.push((id, desc));
    state.event(0x44434f4e, id, now, &[])
}

pub(super) fn phase(e: &Engine, vm: &mut Runtime, phase: i32) -> R<()> {
    if !e.input()?.events.legacy17.activated {
        return Ok(());
    }
    // Player hooks 910DE0/910DF0 notify begin. 910E00/910E50 drain
    // before end. 910E20 brackets the before-render drain with both callbacks.
    match phase {
        2 => notify_update(e, vm, 0),
        1 => notify_update(e, vm, 2),
        8 => {
            notify_events(e, vm)?;
            notify_update(e, vm, 1)
        }
        16 => {
            notify_events(e, vm)?;
            notify_update(e, vm, 3)
        }
        4 => {
            notify_update(e, vm, 4)?;
            notify_events(e, vm)?;
            notify_update(e, vm, 5)
        }
        _ => Ok(()),
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, TY, &["get_zeroEventTime"], 0, true, |_, _, _| {
        // Both the guest event timestamps and the host clock start at zero
        // for this local player session; do not return elapsed time.
        Ok(Some(Value::F64(0.0)))
    });
    on(
        vm,
        e,
        TY,
        &["set_hasDeviceDiscoveredCallback"],
        1,
        true,
        |e, _, a| {
            let mut input = e.input()?;
            let state = &mut input.events.legacy17;
            state.discover = bool_arg(&a[0])?;
            state.activated = true;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        TY,
        &["SetPollingFrequencyInternal"],
        1,
        true,
        |e, _, a| {
            let mut input = e.input()?;
            let state = &mut input.events.legacy17;
            state.hz = f32_arg(&a[0])?;
            state.next_poll = 0.;
            state.activated = true;
            Ok(None)
        },
    );
    // The same owner also declares SendInput<T>(T). Preserve its real IL
    // wrapper while binding only the explicit native-pointer overload.
    let engine = e.clone();
    vm.bind(
        crysirror_dotnet::clr::runtime::MethodKey::new(TY, "SendInput", &["System.IntPtr"], true),
        move |vm, a| {
            let mut input = engine.input()?;
            let state = &mut input.events.legacy17;
            state.activated = true;
            state.append_guest(vm, a[0].as_native_int()? as usize)?;
            Ok(None)
        },
    );
    on(vm, e, TY, &["Update"], 1, true, |e, vm, a| {
        notify_update(e, vm, a[0].as_i32()?)?;
        Ok(None)
    });
    on(vm, e, TY, &["SendEvents"], 0, true, |e, vm, _| {
        notify_events(e, vm)?;
        Ok(None)
    });
    on(vm, e, TY, &["ReportNewInputDevice"], 1, true, |e, vm, a| {
        // B45260→911D80→911460 registers the managed string without an
        // output provider. The native-only discovery queue is separate.
        let descriptor = if a[0] == Value::Null {
            String::new()
        } else {
            text(vm, &a[0])?
        };
        Ok(Some(Value::I32(
            e.input()?.events.legacy17.add_device(descriptor, None)?,
        )))
    });
    for (name, tag) in [
        ("ReportInputDeviceDisconnect", 0x44444953),
        ("ReportInputDeviceReconnect", 0x44434f4e),
    ] {
        on(vm, e, TY, &[name], 1, true, move |e, _, a| {
            let now = e.clock()?.realtime;
            let id = a[0].as_i32()?;
            let mut input = e.input()?;
            let state = &mut input.events.legacy17;
            if state.devices.contains_key(&id) {
                state.event(tag, id, now, &[])?;
            }
            Ok(None)
        });
    }
    on(
        vm,
        e,
        TY,
        &["GetControlConfiguration"],
        2,
        true,
        |e, _, a| {
            // The player's null-result branch is reached when the per-device
            // native provider lookup fails. Neither managed-only registration
            // nor the host's generic gamepad adapter has that provider.
            let _device = e
                .input()?
                .events
                .legacy17
                .devices
                .contains_key(&a[0].as_i32()?);
            let _control = a[1].as_i32()?;
            Ok(Some(Value::Null))
        },
    );
    on(vm, e, TY, &["SendOutput"], 4, true, |e, _, a| {
        // 911B60 dispatches only to the device's registered output handler.
        // This host has no legacy output provider or haptic service, so it
        // follows the original no-handler branch without reading guest data.
        let _device = e
            .input()?
            .events
            .legacy17
            .devices
            .contains_key(&a[0].as_i32()?);
        Ok(boolean(false))
    });
    on(
        vm,
        e,
        "UnityEngine.UnityEventQueueSystem",
        &["INTERNAL_CALL_GetGlobalEventQueue"],
        1,
        true,
        |e, vm, a| {
            // Retail 660910 writes one stable pointer to the byref. It is a
            // different queue, not the transient NotifyEvents packet slab.
            let ptr = {
                let mut input = e.input()?;
                let state = &mut input.events.legacy17;
                if let Some(addr) = state.global {
                    addr
                } else {
                    let addr = vm.allocate_domain_storage(8, 8)?;
                    state.global = Some(addr);
                    addr
                }
            };
            put(vm, &a[0], Value::NativeInt(ptr as isize))?;
            Ok(None)
        },
    );
}

#[test]
fn legacy_events_preserve_declared_byte_lengths() -> anyhow::Result<()> {
    let mut vm = Runtime::with_game_config(Default::default());
    let mut queue = Events::default();
    let ptr = vm.allocate_domain_storage(21, 8)?;
    let mut packet = [0xA5; 21];
    packet[4..8].copy_from_slice(&21i32.to_le_bytes());
    vm.write_native(ptr, &packet)?;
    queue.append_guest(&mut vm, ptr)?;
    queue.append_guest(&mut vm, ptr)?;
    assert_eq!(queue.packet_count, 2);
    assert_eq!(queue.packets, [&packet[..], &packet[..]].concat());
    packet[4..8].copy_from_slice(&257i32.to_le_bytes());
    vm.write_native(ptr, &packet)?;
    queue.append_guest(&mut vm, ptr)?;
    assert_eq!(queue.packet_count, 2);
    assert_eq!(queue.packets.len(), 42);
    vm.release_domain_storage(ptr)?;
    Ok(())
}

#[test]
#[ignore = "requires installed 2017.4.24f1 modules and fixtures/NativeEvents2017.cs"]
fn ec2017_native_events() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use std::{fs, path::PathBuf};
    let dir = PathBuf::from(std::env::var_os("UNITY_MODULES_2017").unwrap());
    let mut vm = Runtime::with_game_config(Default::default());
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let module = vm.load_assembly(&fs::read(dir.join("UnityEngine.InputModule.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(
        std::env::var_os("UNITY_LEGACY_EVENT_PROBE").unwrap(),
    )?)?;
    let e = session::empty_engine("2017.4.24f1", [640, 480]);
    bind::install(&mut vm, &e);
    vm.invoke_static(probe, "NativeEvents2017", "Install", &[])?;
    let read = |vm: &mut Runtime, field: &str| -> anyhow::Result<i32> {
        Ok(vm
            .invoke_static(probe, "NativeEvents2017", field, &[])?
            .unwrap()
            .as_i32()?)
    };
    let descriptor = e.string(&mut vm, "{\"product\":\"Test-only\"}")?.unwrap();
    let id = vm
        .invoke_static(module, TY, "ReportNewInputDevice", &[descriptor])?
        .unwrap()
        .as_i32()?;
    assert!(id > 0);
    assert_eq!(read(&mut vm, "DeviceId")?, -1);
    vm.invoke_static(module, TY, "SendEvents", &[])?;
    assert_eq!(read(&mut vm, "DeviceId")?, -1); // A managed-only device isn't an OS discovery.
    assert_eq!(read(&mut vm, "Count")?, 0);
    assert_eq!(
        vm.invoke_static(module, TY, "get_zeroEventTime", &[])?,
        Some(Value::F64(0.0))
    );

    let ptr = vm.allocate_domain_storage(24, 8)?;
    let mut event = [0u8; 24];
    event[..4].copy_from_slice(&0x54455854u32.to_le_bytes());
    event[4..8].copy_from_slice(&24i32.to_le_bytes());
    event[8..12].copy_from_slice(&id.to_le_bytes());
    event[12..20].copy_from_slice(&17.25f64.to_le_bytes());
    event[20..24].copy_from_slice(&0x3042i32.to_le_bytes());
    vm.write_native(ptr, &event)?;
    vm.invoke_static(
        probe,
        "NativeEvents2017",
        "Inject",
        &[Value::NativeInt(ptr as isize)],
    )?;
    vm.release_domain_storage(ptr)?;
    vm.invoke_static(module, TY, "Update", &[Value::I32(7)])?;
    assert_eq!(read(&mut vm, "LastMode")?, 7);
    assert_eq!(read(&mut vm, "Count")?, 0); // Update ≠ drain.
    vm.invoke_static(module, TY, "SendEvents", &[])?;
    assert_eq!(read(&mut vm, "Count")?, 1);
    assert_eq!(read(&mut vm, "PacketId")?, id);
    assert_eq!(read(&mut vm, "PacketSize")?, 24);
    assert_eq!(read(&mut vm, "Code")?, 0x3042);
    assert_eq!(
        vm.invoke_static(probe, "NativeEvents2017", "Time", &[])?,
        Some(Value::F64(17.25))
    );
    vm.invoke_static(module, TY, "SetPollingFrequency", &[Value::F32(50.0)])?;
    assert_eq!(e.input()?.events.legacy17.hz, 50.0);

    for (name, ty) in [
        ("ReportInputDeviceDisconnect", 0x44444953),
        ("ReportInputDeviceReconnect", 0x44434f4e),
    ] {
        vm.invoke_static(module, TY, name, &[Value::I32(id)])?;
        vm.invoke_static(module, TY, "SendEvents", &[])?;
        assert_eq!(read(&mut vm, "Count")?, 1);
        assert_eq!(read(&mut vm, "TypeId")?, ty);
        assert_eq!(read(&mut vm, "PacketId")?, id);
        assert_eq!(read(&mut vm, "PacketSize")?, 20);
    }
    vm.invoke_static(
        module,
        TY,
        "ReportInputDeviceDisconnect",
        &[Value::I32(id + 1000)],
    )?;
    vm.invoke_static(module, TY, "SendEvents", &[])?;
    assert_eq!(read(&mut vm, "Count")?, 0);
    assert_eq!(
        vm.invoke_static(
            module,
            TY,
            "GetControlConfiguration",
            &[Value::I32(id), Value::I32(0)]
        )?,
        Some(Value::Null)
    );
    assert_eq!(
        vm.invoke_static(
            module,
            TY,
            "SendOutput",
            &[
                Value::I32(id),
                Value::I32(12),
                Value::I32(999),
                Value::NativeInt(0)
            ]
        )?,
        Some(Value::I32(0))
    );

    controller(&e, "QA Legacy Pad")?;
    assert_eq!(read(&mut vm, "DeviceId")?, -1);
    phase(&e, &mut vm, 4)?;
    assert_eq!(read(&mut vm, "LastMode")?, 5);
    assert!(read(&mut vm, "DeviceId")? > id);
    let desc = vm
        .invoke_static(probe, "NativeEvents2017", "Descriptor", &[])?
        .unwrap();
    assert!(text(&vm, &desc)?.contains("QA Legacy Pad"));

    let queue = "UnityEngine.UnityEventQueueSystem";
    let global = vm
        .invoke_static(core, queue, "GetGlobalEventQueue", &[])?
        .unwrap()
        .as_native_int()?;
    assert_ne!(global, 0);
    assert_eq!(
        vm.invoke_static(core, queue, "GetGlobalEventQueue", &[])?,
        Some(Value::NativeInt(global))
    );
    Ok(())
}
