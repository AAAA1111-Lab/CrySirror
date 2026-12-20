// SPDX-License-Identifier: MPL-2.0
use crate::native::{Shared, bind, session};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::{Runtime, Value};
use std::{fs, path::Path};

const GUI: &str = "UnityEngine.GUI";
const UTIL: &str = "UnityEngine.GUIUtility";

struct Profile {
    vm: Runtime,
    engine: Shared,
    module: usize,
}
impl Profile {
    fn new(data: &Path, version: &str) -> Result<Self> {
        let md = data.join("Managed");
        let mut vm = Runtime::with_game_config(Default::default());
        vm.load_assembly(&fs::read(md.join("mscorlib.dll"))?)?;
        let module = vm.load_assembly(&fs::read(md.join("UnityEngine.dll"))?)?;
        let engine = session::empty_engine_for_target(version, [320, 180], Some(19));
        bind::install(&mut vm, &engine);
        Ok(Self { vm, engine, module })
    }

    fn call(&mut self, ty: &str, method: &str, args: &[Value]) -> Result<Option<Value>> {
        Ok(self.vm.invoke_static(self.module, ty, method, args)?)
    }

    fn read_int(&mut self, ty: &str, method: &str) -> Result<i32> {
        Ok(self
            .call(ty, method, &[])?
            .context(method.to_string())?
            .as_i32()?)
    }

    fn color(&mut self, method: &str) -> Result<f32> {
        let value = self.call(GUI, method, &[])?.context(method.to_string())?;
        Ok(self.engine.layouts.color(&mut self.vm, &value)?[0])
    }

    fn state(&mut self) -> Result<String> {
        fn b(x: i32) -> &'static str {
            if x != 0 { "True" } else { "False" }
        }
        Ok(format!(
            "depth={};hot={};keyboard={};r={};changed={};enabled={};paintDepth={};bg.r={};content.r={}",
            self.read_int(UTIL, "Internal_GetGUIDepth")?,
            self.read_int(UTIL, "get_hotControl")?,
            self.read_int(UTIL, "get_keyboardControl")?,
            self.color("get_color")?,
            b(self.read_int(GUI, "get_changed")?),
            b(self.read_int(GUI, "get_enabled")?),
            self.read_int(GUI, "get_depth")?,
            self.color("get_backgroundColor")?,
            self.color("get_contentColor")?,
        ))
    }

    fn begin(&mut self, owner: i32) -> Result<()> {
        self.call(UTIL, "Internal_BeginContainer", &[Value::I32(owner)])?;
        Ok(())
    }

    fn end(&mut self) -> Result<()> {
        self.call(UTIL, "Internal_EndContainer", &[])?;
        Ok(())
    }

    fn set(&mut self, depth: i32, hot: i32, key: i32, channel: f32) -> Result<()> {
        self.call(GUI, "set_depth", &[Value::I32(depth)])?;
        self.call(GUI, "set_enabled", &[Value::I32(0)])?;
        self.call(UTIL, "set_hotControl", &[Value::I32(hot)])?;
        self.call(UTIL, "set_keyboardControl", &[Value::I32(key)])?;
        let color = self
            .engine
            .layouts
            .new_color(&mut self.vm, [channel, 0., 0., channel])?;
        self.call(GUI, "set_color", std::slice::from_ref(&color))?;
        self.call(GUI, "set_backgroundColor", std::slice::from_ref(&color))?;
        self.call(GUI, "set_contentColor", &[color])?;
        self.call(GUI, "set_changed", &[Value::I32(1)])?;
        Ok(())
    }

    fn ids(&mut self) -> Result<String> {
        // Use the original public (int, FocusType) method, not a Rust call to
        // the new data structure. Passive input ought not consume focus.
        let utility = self.vm.find_type(self.module, UTIL)?;
        let focus = self.vm.find_type(self.module, "UnityEngine.FocusType")?;
        let int = crysirror_dotnet::clr::TypeHandle::builtin(8);
        let get = self
            .vm
            .find_method_by_signature(&utility, "GetControlID", &[int, focus])?;
        let mut s = Vec::new();
        for hint in [112, 112, 113] {
            let id = self
                .vm
                .invoke(get.clone(), &[Value::I32(hint), Value::I32(2)])?
                .context("control id")?
                .as_i32()?;
            s.push(id.to_string());
        }
        Ok(s.join(","))
    }
}

#[test]
#[ignore = "set UNITY_LEGACY_DATA to the original Unity 5.6.2f1 Windows Mono data"]
fn unity_562_win64_imgui_containers_match_original() -> Result<()> {
    matches_original("5.6.2f1")
}

#[test]
#[ignore = "set UNITY_LEGACY_DATA to the original Unity 5.6.7f1 Windows Mono data"]
fn unity_567_win64_imgui_containers_match_original() -> Result<()> {
    matches_original("5.6.7f1")
}

fn matches_original(version: &str) -> Result<()> {
    let source = std::env::var_os("UNITY_LEGACY_DATA").context("Unity 5.6 files")?;
    let mut p = Profile::new(Path::new(&source), version)?;
    let mut found = Vec::new();
    let mut step = |n: &str, s: String| found.push(format!("CRYSGUI56:{n}={s}"));
    step("outside", p.state()?);
    p.begin(71)?;
    step("beginA", p.state()?);
    step("idsA", p.ids()?);
    p.set(8, 26, 27, 0.5)?;
    step("setA", p.state()?);
    p.begin(72)?;
    step("beginB", p.state()?);
    step("idsB", p.ids()?);
    p.set(9, 28, 29, 0.75)?;
    step("setB", p.state()?);
    p.end()?;
    step("returnA", p.state()?);
    step("idsReturnA", p.ids()?);
    p.end()?;
    step("afterA", p.state()?);
    p.begin(71)?;
    step("repeatA", p.state()?);
    step("idsRepeatA", p.ids()?);
    p.end()?;
    p.begin(72)?;
    step("repeatB", p.state()?);
    step("idsRepeatB", p.ids()?);
    p.end()?;
    step("result", "done".into());
    for line in &found {
        println!("{line}");
    }
    assert_eq!(
        found.join("\n"),
        include_str!("original-markers.txt").trim_end()
    );

    assert!(p.end().unwrap_err().to_string().contains("without Begin"));
    // Independent Mono player/session: no hot control, depths or cached IDs
    // may leak from the previous engine, even if it is still alive.
    let mut fresh = Profile::new(Path::new(&source), version)?;
    assert_eq!(fresh.read_int(UTIL, "get_hotControl")?, 0);
    assert_eq!(fresh.read_int(UTIL, "Internal_GetGUIDepth")?, 0);
    fresh.begin(72)?;
    assert_eq!(fresh.ids()?, "1,2,3");
    fresh.end()?;
    assert_eq!(p.read_int(UTIL, "get_hotControl")?, 28);
    Ok(())
}
