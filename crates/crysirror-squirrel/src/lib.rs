// SPDX-License-Identifier: MIT
//! Bounded, single-owner Squirrel source sessions with an explicit host callback.
/// A script chunk, named function, or session-local compiled closure.
pub enum Callable<'a> {
    Source(&'a str),
    Global(&'a str),
    Closure(u32),
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::Interpreter;

/// The browser toolchain has no C++ runtime for this backend yet. Preserve
/// build compatibility and reject the unavailable native interpreter explicitly.
#[cfg(target_arch = "wasm32")]
pub struct Interpreter;
#[cfg(target_arch = "wasm32")]
impl Interpreter {
    pub fn new(
        _: impl FnMut(Vec<serde_json::Value>) -> anyhow::Result<serde_json::Value> + 'static,
    ) -> anyhow::Result<Self> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn compile(&mut self, _: &str) -> anyhow::Result<u32> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn invoke(
        &mut self,
        _: Callable<'_>,
        _: &[serde_json::Value],
        _: u64,
    ) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn eval(&mut self, _: &str, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn call(&mut self, _: &str, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
    pub fn callback(&mut self, _: u32, _: u64) -> anyhow::Result<()> {
        anyhow::bail!("Squirrel browser backend is not connected")
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    #[test]
    fn closures_arguments_and_return_values_are_session_local() {
        let mut vm = Interpreter::new(|_| Ok(Value::Null)).unwrap();
        let id = vm.compile("return vargv[0].x + vargv[1];").unwrap();
        assert!(vm.invoke(Callable::Closure(id), &[], 10000).is_err());
        assert_eq!(
            vm.invoke(Callable::Closure(id), &[json!({"x":42}), json!(3)], 10000)
                .unwrap(),
            json!(45)
        );
        vm.eval("function data(x) {return [x, null, true];}", 10000)
            .unwrap();
        assert_eq!(
            vm.invoke(Callable::Global("data"), &[json!("abc")], 10000)
                .unwrap(),
            json!(["abc", null, true])
        );
    }
}
