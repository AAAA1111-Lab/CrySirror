// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::MethodHandle;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "requires the original Unity 5.5.6f1 Win64 Mono managed framework"]
fn original_555_gui_focus_keeps_signed_ids_and_separate_sessions() -> anyhow::Result<()> {
    let managed =
        PathBuf::from(std::env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let core = fs::read(managed.join("mscorlib.dll"))?;
    let unity = fs::read(managed.join("UnityEngine.dll"))?;
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&core)?;
    let asm = vm.load_assembly(&unity)?;
    let e = session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    let other = session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    let wrong = session::empty_engine_for_target("5.5.6f1", [80, 45], Some(5));
    assert!(!verified(&vm, &wrong));
    assert!(verified(&vm, &e));
    bind::install(&mut vm, &e);
    let call =
        |vm: &mut Runtime, token, args: &[Value]| vm.invoke(MethodHandle::new(asm, token), args);
    for id in [0, 37, -17, i32::MIN, i32::MAX] {
        let id = Value::I32(id);
        call(&mut vm, GRAB.0, std::slice::from_ref(&id))?;
        // The public hotControl property still executes the original wrapper.
        assert_eq!(call(&mut vm, 0x060026f2, &[])?, Some(id.clone()));
        assert_eq!(
            call(&mut vm, HAS.0, std::slice::from_ref(&id))?,
            Some(Value::I32(1))
        );
        call(&mut vm, SET_KEY.0, std::slice::from_ref(&id))?;
        assert_eq!(call(&mut vm, GET_KEY.0, &[])?, Some(id));
        let separate = gui(&other)?;
        assert_eq!((separate.hot, separate.keyboard), (0, 0));
    }
    call(&mut vm, RELEASE.0, &[])?;
    assert_eq!(call(&mut vm, 0x060026f2, &[])?, Some(Value::I32(0)));
    assert_eq!(call(&mut vm, GET_KEY.0, &[])?, Some(Value::I32(i32::MAX)));
    Ok(())
}
