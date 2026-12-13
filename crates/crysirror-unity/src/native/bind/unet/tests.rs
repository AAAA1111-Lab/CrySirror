// SPDX-License-Identifier: MPL-2.0
use super::*;
thread_local! {
    static METHODS: std::cell::RefCell<std::collections::BTreeSet<String>> = Default::default();
}
pub(super) fn record(kind: Kind, name: &str) {
    METHODS.with(|s| s.borrow_mut().insert(format!("{kind:?}::{name}")));
}

// Load only the vendor's LLAPI module and our harness. No game code, scene,
// storage, Unity startup hooks, player or window is involved.
#[test]
#[ignore = "UNITY_UNET_PROBES contains separate UnityEngine.UNETModule.dll paths and probe assemblies"]
fn unet_managed_wrappers() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("UNITY_UNET_PROBES").unwrap());
    for (ix, (p, version)) in [
        ("ec", "2017.4.24f1"),
        ("ai", "2018.2.21f1"),
        ("kks", "2019.4.9f1"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut vm = Runtime::with_game_config(Default::default());
        let managed = std::path::PathBuf::from(
            std::env::var_os(format!("UNET_{}", p.to_uppercase())).unwrap(),
        );
        let module =
            vm.load_assembly(&std::fs::read(managed.join("UnityEngine.UNETModule.dll"))?)?;
        let id = vm.load_assembly(&std::fs::read(root.join(format!("{p}.dll")))?)?;
        install(&mut vm, version);
        METHODS.with(|s| s.borrow_mut().clear());
        for _ in 0..2 {
            let r = vm.invoke_static(id, "UnetHarness", "Run", &[])?;
            assert_eq!(r, Some(Value::I32(0)), "{version}");
        }
        METHODS.with(|s| eprintln!("{version} public harness reached {}", s.borrow().len()));
        private_entries(&mut vm, module, ix)?;
        let all = abi::CALLS
            .iter()
            .filter(|r| r.0 & (1 << ix) != 0)
            .map(|(_, k, n, _, _)| format!("{k:?}::{n}"))
            .collect::<std::collections::BTreeSet<_>>();
        METHODS.with(|s| {
            let seen = s.borrow();
            assert_eq!(*seen, all, "unexercised binding for {version}");
            eprintln!(
                "UNet {version} reached {}/{}; uncalled {:?}",
                seen.len(),
                all.len(),
                all.difference(&seen).collect::<Vec<_>>()
            );
        });
    }
    Ok(())
}

#[test]
fn unet_profile_does_not_override_managed_wrappers() {
    for (ver, new) in [
        ("2017.4.24f1", false),
        ("2018.2.21f1", false),
        ("2019.4.9f1", true),
    ] {
        let mut vm = Runtime::new();
        install(&mut vm, ver);
        let ty = "UnityEngine.Networking.NetworkTransport";
        assert_eq!(vm.has_named_binding(ty, "Shutdown", 0, true), !new);
        assert_eq!(vm.has_named_binding(ty, "Cleanup", 0, true), new);
        assert!(!vm.has_named_binding(ty, "Init", 1, true));
        assert!(!vm.has_named_binding(ty, "LoadEncryptionLibraryInternal", 1, true));
    }
}

// Old wrappers expose several operations only as private internal calls.
// Exercise those MethodDefs separately from the public C# path.
fn private_entries(vm: &mut Runtime, module: usize, ix: usize) -> anyhow::Result<()> {
    let mut connection = Value::Null;
    let mut roots = Vec::new();
    for kind in [
        ConnectionConfigInternal,
        HostTopologyInternal,
        GlobalConfigInternal,
        if ix == 2 {
            ConnectionSimulatorConfigInternal
        } else {
            ConnectionSimulatorConfig
        },
    ] {
        let owner = format!("UnityEngine.Networking.{kind:?}");
        let ty = vm.find_type(module, &owner)?;
        let o = vm.new_object(&ty)?;
        roots.push(vm.root(o)?);
        let v = Value::Object(o);
        let dispatch = |vm: &mut Runtime, name: &str, args: &[Value]| {
            let m = vm.find_method(module, &owner, name, args.len())?;
            let mut argv = vec![v.clone()];
            argv.extend_from_slice(args);
            vm.invoke(m, &argv)
        };
        let sim = matches!(
            kind,
            ConnectionSimulatorConfig | ConnectionSimulatorConfigInternal
        );
        let params = if sim {
            vec![Value::I32(1); 4]
                .into_iter()
                .chain([Value::F32(0.)])
                .collect::<Vec<_>>()
        } else if kind == HostTopologyInternal {
            vec![connection.clone(), Value::I32(2)]
        } else {
            vec![]
        };
        if ix == 2 {
            let ptr = vm
                .invoke_static(module, &owner, "InternalCreate", &params)?
                .unwrap();
            vm.set_field(o, "m_Ptr", ptr)?;
        } else {
            dispatch(vm, if sim { ".ctor" } else { "InitWrapper" }, &params)?;
        }
        if kind == ConnectionConfigInternal {
            // Terminating the transport does not dispose independently
            // allocated configs, including those held across reinitialization.
            vm.invoke_static(
                module,
                "UnityEngine.Networking.NetworkTransport",
                "Shutdown",
                &[],
            )?;
            connection = v.clone();
            assert_eq!(
                dispatch(vm, "AddChannel", &[Value::I32(3)])?,
                Some(Value::I32(0))
            );
            if ix < 2 {
                assert_eq!(dispatch(vm, "get_ChannelSize", &[])?, Some(Value::I32(1)));
                assert_eq!(
                    dispatch(vm, "GetChannel", &[Value::I32(0)])?,
                    Some(Value::I32(3))
                );
            }
        }
    }
    for (kind, o) in [
        ConnectionConfigInternal,
        HostTopologyInternal,
        GlobalConfigInternal,
        if ix == 2 {
            ConnectionSimulatorConfigInternal
        } else {
            ConnectionSimulatorConfig
        },
    ]
    .into_iter()
    .zip(&roots)
    {
        let owner = format!("UnityEngine.Networking.{kind:?}");
        let ptr = vm.get_field(o.object(), "m_Ptr")?;
        assert_ne!(ptr, Value::NativeInt(0));
        if ix == 2 {
            vm.invoke_static(module, &owner, "InternalDestroy", &[ptr])?;
        } else {
            let m = vm.find_method(module, &owner, "Dispose", 0)?;
            vm.invoke(m, &[Value::Object(o.object())])?;
            assert_eq!(vm.get_field(o.object(), "m_Ptr")?, Value::NativeInt(0));
        }
        if kind == ConnectionConfigInternal {
            let add = vm.find_method(module, &owner, "AddChannel", 1)?;
            assert!(
                vm.invoke(add, &[Value::Object(o.object()), Value::I32(0)])
                    .is_err()
            );
        }
    }
    if ix == 1 {
        let owner = "UnityEngine.Networking.NetworkTransport";
        let array = vm.new_byte_array(vec![0])?;
        let err = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
        let addr = Value::Object(vm.string("localhost")?);
        let id = Value::I32(-1);
        let ptr = vm.allocate_domain_storage(16, 8)?;
        vm.write_native(ptr, &[2, 0, 1, 187, 127, 0, 0, 1])?;
        for (name, args) in [
            (
                "ConnectAsNetworkHost",
                vec![
                    id.clone(),
                    addr.clone(),
                    Value::I32(5555),
                    Value::I64(1),
                    Value::I64(2),
                    Value::I32(1),
                ],
            ),
            (
                "ConnectToNetworkPeer",
                vec![
                    id.clone(),
                    addr,
                    Value::I32(5555),
                    Value::I32(0),
                    Value::I32(0),
                    Value::I64(1),
                    Value::I64(2),
                    Value::I32(2),
                    Value::I32(1024),
                    Value::F32(1.),
                ],
            ),
            ("DisconnectNetworkHost", vec![id.clone()]),
            ("ReceiveRelayEventFromHost", vec![id.clone()]),
            (
                "Internal_ConnectEndPoint",
                vec![
                    id,
                    Value::NativeInt(ptr as isize),
                    Value::I32(16),
                    Value::I32(0),
                ],
            ),
        ] {
            vm.write_byref(
                &ManagedByRef::ArrayElement { array, index: 0 },
                Value::I32(0),
            )?;
            let mut all = args;
            all.push(err.clone());
            vm.invoke_static(module, owner, name, &all)?;
            assert_eq!(vm.byte_array(array)?, [1], "{name} invalid host");
        }
        vm.release_domain_storage(ptr)?;
        vm.invoke_static(
            module,
            owner,
            "SetPacketStat",
            &[Value::I32(1), Value::I32(9), Value::I32(3), Value::I32(120)],
        )?;
    }
    if ix == 0 {
        let array = vm.new_byte_array(vec![0])?;
        let error = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
        let r = vm.invoke_static(
            module,
            "UnityEngine.Networking.NetworkTransport",
            "NotifyConnectionSendable",
            &[Value::I32(-1), Value::I32(0), error],
        )?;
        assert_eq!(r, Some(Value::I32(0)));
        assert_eq!(vm.byte_array(array)?, [1]);
    }
    Ok(())
}
