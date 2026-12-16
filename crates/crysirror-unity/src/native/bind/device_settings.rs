// SPDX-License-Identifier: MPL-2.0
//! Graphics-device settings cells of the 2019.4 player, the release-build
//! native diagnostics hooks and the built-in realtime reflection update.
//!
//! - `GfxDevice` fields +0x2768/+0x276C hold the graphics-jobs and
//!   wait-for-present sync points. The base constructor (KKS 887D80)
//!   zeroes them; only the native graphics-jobs device (48D6B0) starts the
//!   jobs point at 1. The player here has no graphics jobs, so both start
//!   at 0 and are kept as set.
//! - `GraphicsDeviceDebug.settings` is the two-float block at +0x2770,
//!   zeroed by the same constructor.
//! - The framebuffer depth memoryless mode is a plain field (94D3B0).
//! - Paper white has no getter in 2019.4 and only affects HDR output,
//!   which the host does not present; the value is retained.
//! - `Diagnostics.Utils`: the release player compiles `NativeAssert` out
//!   (9551C0 only converts the message). Error and warning go to the
//!   player log. `ForceCrash` terminates the session visibly instead of
//!   faulting the host process.
use super::{auto, extras::put_fields, on, physics::member, probes};
use crate::native::{
    Shared, host,
    math::{boolean, deref, f32_arg},
    text,
};
use crysirror_dotnet::clr::{Runtime, Value};

#[derive(Default)]
pub(crate) struct DeviceSettings {
    jobs_sync: i32,
    present_sync: i32,
    debug: [f32; 2],
    depth_memoryless: i32,
    paper_white: f32,
    /// Live ray-tracing acceleration structure handles (`ray_tracing.rs`).
    pub(super) acceleration_structures: std::collections::BTreeSet<isize>,
    pub(super) next_structure: isize,
}

const VERSION: &str = "2019.4.9f1";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != VERSION {
        return;
    }
    const GDS: &str = "UnityEngine.Experimental.Rendering.GraphicsDeviceSettings";
    on(vm, e, GDS, &["get_graphicsJobsSyncPoint"], 0, true, |e, _, _| {
        Ok(Some(Value::I32(e.device_settings()?.jobs_sync)))
    });
    on(vm, e, GDS, &["set_graphicsJobsSyncPoint"], 1, true, |e, _, a| {
        e.device_settings()?.jobs_sync = a[0].as_i32()?;
        Ok(None)
    });
    on(vm, e, GDS, &["get_waitForPresentSyncPoint"], 0, true, |e, _, _| {
        Ok(Some(Value::I32(e.device_settings()?.present_sync)))
    });
    on(vm, e, GDS, &["set_waitForPresentSyncPoint"], 1, true, |e, _, a| {
        e.device_settings()?.present_sync = a[0].as_i32()?;
        Ok(None)
    });

    const DEBUG: &str = "UnityEngineInternal.GraphicsDeviceDebug";
    on(vm, e, DEBUG, &["get_settings_Injected"], 1, true, |e, vm, a| {
        let [start, upload] = e.device_settings()?.debug;
        put_fields(
            vm,
            &a[0],
            &[
                ("sleepAtStartOfGraphicsJobs", Value::F32(start)),
                ("sleepBeforeTextureUpload", Value::F32(upload)),
            ],
        )?;
        Ok(None)
    });
    on(vm, e, DEBUG, &["set_settings_Injected"], 1, true, |e, vm, a| {
        let value = deref(vm, &a[0])?;
        let start = f32_arg(&member(vm, &value, "sleepAtStartOfGraphicsJobs")?)?;
        let upload = f32_arg(&member(vm, &value, "sleepBeforeTextureUpload")?)?;
        e.device_settings()?.debug = [start, upload];
        Ok(None)
    });

    const MEMORYLESS: &str = "UnityEngineInternal.MemorylessManager";
    on(
        vm,
        e,
        MEMORYLESS,
        &["GetFramebufferDepthMemorylessMode"],
        0,
        true,
        |e, _, _| Ok(Some(Value::I32(e.device_settings()?.depth_memoryless))),
    );
    on(
        vm,
        e,
        MEMORYLESS,
        &["SetFramebufferDepthMemorylessMode"],
        1,
        true,
        |e, _, a| {
            e.device_settings()?.depth_memoryless = a[0].as_i32()?;
            Ok(None)
        },
    );

    on(
        vm,
        e,
        "UnityEngine.HDROutputSettings",
        &["SetPaperWhiteInNits"],
        1,
        true,
        |e, _, a| {
            e.device_settings()?.paper_white = f32_arg(&a[0])?;
            Ok(None)
        },
    );

    // GraphicsSettings +284 is the serialized upgrade flag.
    const GS: &str = "UnityEngine.Rendering.GraphicsSettings";
    on(
        vm,
        e,
        GS,
        &["AllowEnlightenSupportForUpgradedProject"],
        0,
        true,
        |e, _, _| {
            let (fields, _) = auto::static_fields(e, GS)?;
            Ok(boolean(
                fields
                    .bool("m_AllowEnlightenSupportForUpgradedProject")
                    .unwrap_or(false),
            ))
        },
    );

    // 18090D7C0: refresh every realtime, every-frame probe of the built-in
    // reflection system, then its pending render queue.
    on(
        vm,
        e,
        "UnityEngine.Experimental.Rendering.BuiltinRuntimeReflectionSystem",
        &["BuiltinUpdate"],
        0,
        true,
        |e, _, _| Ok(boolean(probes::update_realtime(e)?)),
    );

    const UTILS: &str = "UnityEngine.Diagnostics.Utils";
    on(vm, e, UTILS, &["NativeAssert"], 1, true, |_, vm, a| {
        if !a[0].is_null() {
            text(vm, &a[0])?;
        }
        Ok(None)
    });
    for (name, kind) in [("NativeError", "Error"), ("NativeWarning", "Warning")] {
        on(vm, e, UTILS, &[name], 1, true, move |e, vm, a| {
            let message = if a[0].is_null() {
                String::new()
            } else {
                text(vm, &a[0])?
            };
            e.warn(format!("Debug.{kind}: {message}"));
            Ok(None)
        });
    }
    on(vm, e, UTILS, &["ForceCrash"], 1, true, |_, _, a| {
        let category = match a[0].as_i32()? {
            0 => "AccessViolation",
            1 => "FatalError",
            2 => "Abort",
            3 => "PureVirtualFunction",
            n => return Err(host(format!("forced crash category {n}"))),
        };
        Err(host(format!(
            "player terminated by Diagnostics.Utils.ForceCrash({category})"
        )))
    });
}

#[test]
#[ignore = "requires installed KKS 2019.4.9f1 CoreModule"]
fn installed_kks_2019_device_settings_diagnostics_and_coverage() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(dir.join("mscorlib.dll"))?)?;
    let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let crash = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CrashReportingModule.dll"))?)?;
    let e = crate::native::session::empty_engine("2019.4.9f1", [640, 480]);
    crate::native::bind::install(&mut vm, &e);

    const GDS: &str = "UnityEngine.Experimental.Rendering.GraphicsDeviceSettings";
    assert_eq!(vm.invoke_static(core, GDS, "get_graphicsJobsSyncPoint", &[])?, Some(Value::I32(0)));
    assert_eq!(vm.invoke_static(core, GDS, "get_waitForPresentSyncPoint", &[])?, Some(Value::I32(0)));
    vm.invoke_static(core, GDS, "set_graphicsJobsSyncPoint", &[Value::I32(2)])?;
    assert_eq!(vm.invoke_static(core, GDS, "get_graphicsJobsSyncPoint", &[])?, Some(Value::I32(2)));

    // The original managed property wrappers marshal through the injected calls.
    const DEBUG: &str = "UnityEngineInternal.GraphicsDeviceDebug";
    let settings = vm.invoke_static(core, DEBUG, "get_settings", &[])?.unwrap();
    assert_eq!(member(&vm, &settings, "sleepBeforeTextureUpload")?, Value::F32(0.));
    let changed = super::physics::named(&e, &mut vm, "UnityEngineInternal.GraphicsDeviceDebugSettings", &[
        ("sleepAtStartOfGraphicsJobs", Value::F32(1.5)),
        ("sleepBeforeTextureUpload", Value::F32(2.25)),
    ])?;
    vm.invoke_static(core, DEBUG, "set_settings", &[changed])?;
    let settings = vm.invoke_static(core, DEBUG, "get_settings", &[])?.unwrap();
    assert_eq!(member(&vm, &settings, "sleepAtStartOfGraphicsJobs")?, Value::F32(1.5));
    assert_eq!(member(&vm, &settings, "sleepBeforeTextureUpload")?, Value::F32(2.25));

    const UTILS: &str = "UnityEngine.Diagnostics.Utils";
    let message = e.string(&mut vm, "native warning")?.unwrap();
    vm.invoke_static(core, UTILS, "NativeWarning", &[message])?;
    let quiet = e.string(&mut vm, "release assert")?.unwrap();
    vm.invoke_static(core, UTILS, "NativeAssert", &[quiet])?;
    {
        let log = e.log.lock().unwrap();
        assert!(log.iter().any(|l| l == "Debug.Warning: native warning"));
        assert!(!log.iter().any(|l| l.contains("release assert")));
    }
    let err = vm.invoke_static(core, UTILS, "ForceCrash", &[Value::I32(2)]).unwrap_err();
    assert!(err.to_string().contains("ForceCrash(Abort)"), "{err}");

    const COV: &str = "UnityEngine.TestTools.Coverage";
    assert_eq!(vm.invoke_static(core, COV, "get_enabled", &[])?, Some(Value::I32(0)));
    let err = vm.invoke_static(core, COV, "ResetAll", &[]).unwrap_err();
    assert!(err.to_string().contains("Coverage is not enabled."), "{err}");

    const FENCE: &str = "UnityEngine.Rendering.GraphicsFence";
    assert_eq!(vm.invoke_static(core, FENCE, "HasFencePassed_Internal", &[Value::NativeInt(0)])?, Some(Value::I32(0)));
    let err = vm.invoke_static(core, FENCE, "GetVersionNumber", &[Value::NativeInt(0)]).unwrap_err();
    assert!(err.to_string().contains("GPUFence internals are null"), "{err}");

    const REPORT: &str = "UnityEngine.CrashReportHandler.CrashReportHandler";
    assert_eq!(vm.invoke_static(crash, REPORT, "get_logBufferSize", &[])?, Some(Value::I32(10)));
    let err = vm.invoke_static(crash, REPORT, "set_logBufferSize", &[Value::I32(51)]).unwrap_err();
    assert!(err.to_string().contains("less than or equal to 50"), "{err}");
    vm.invoke_static(crash, REPORT, "set_logBufferSize", &[Value::I32(50)])?;
    assert_eq!(vm.invoke_static(crash, REPORT, "get_logBufferSize", &[])?, Some(Value::I32(50)));
    Ok(())
}
